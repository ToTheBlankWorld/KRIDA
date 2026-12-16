//! Real-socket proof that a dropped TCP connection is retried.
//!
//! The server in this test is a tiny loopback HTTP listener rather than the
//! full KRIDA server. That is deliberate: the property under test is the
//! agent's real `reqwest` transport and `Link` scheduler recovering from a
//! connection that closes after a complete request and before any response,
//! while the listener itself stays up. A server that committed a batch and
//! then lost the acknowledgement is covered by the scheduler's lost-ack test;
//! the dashboard's live-socket drop is covered by the server HTTP suite.

use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use krida_agent::config::ServerConfig;
use krida_agent::credential::Credential;
use krida_agent::link::{Link, LinkState};
use krida_agent::outbox::{Outbox, OutboxLimits, QueuedEvent};
use krida_agent::transport::Transport;
use krida_core::event::EventKind;
use krida_core::ids::PcId;

const SECRET: &str = "test-agent-secret";

struct Scratch {
    directory: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let directory = std::env::temp_dir().join(format!(
            "krida-agent-dropped-tcp-{name}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("create scratch directory");
        Self { directory }
    }

    fn ca_cert(&self) -> PathBuf {
        let path = self.directory.join("venue-ca.pem");
        let key = rcgen::KeyPair::generate().expect("generate test CA key");
        let params = rcgen::CertificateParams::default();
        let cert = params.self_signed(&key).expect("self-sign test CA");
        fs::write(&path, cert.pem()).expect("write test CA certificate");
        path
    }

    fn outbox(&self) -> Outbox {
        Outbox::open(&self.directory.join("outbox.redb"), OutboxLimits::default())
            .expect("open outbox")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("set read timeout");
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];

    let header_end = loop {
        let read = stream.read(&mut buffer).expect("read request headers");
        assert!(
            read > 0,
            "connection ended before the headers were complete"
        );
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(position) = find(&bytes, b"\r\n\r\n") {
            break position + 4;
        }
    };

    let headers = String::from_utf8_lossy(&bytes[..header_end]).to_ascii_lowercase();
    let content_length = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .map_or(0, |value| {
            value.trim().parse::<usize>().expect("valid Content-Length")
        });

    while bytes.len() < header_end + content_length {
        let read = stream.read(&mut buffer).expect("read request body");
        assert!(read > 0, "connection ended before the body was complete");
        bytes.extend_from_slice(&buffer[..read]);
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[test]
fn a_dropped_tcp_connection_is_retried_and_queued_events_are_delivered_once() {
    let scratch = Scratch::new("retry");
    let ca_cert = scratch.ca_cert();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let addr: SocketAddr = listener.local_addr().expect("listener address");
    let handled = Arc::new(AtomicUsize::new(0));
    let server_handled = Arc::clone(&handled);

    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let request = read_request(&mut stream);
            let number = server_handled.fetch_add(1, Ordering::SeqCst) + 1;

            assert!(
                request.starts_with("POST /api/v1/agent/events HTTP/1.1"),
                "expected an event batch, got: {request}"
            );
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains(&format!("authorization: bearer {SECRET}")),
                "the batch must carry the agent credential: {request}"
            );

            if number == 1 {
                // The complete request arrived, the listener is healthy, and
                // then the connection disappears before a single response
                // byte. The agent must classify this as retryable.
                let _ = stream.shutdown(Shutdown::Both);
            } else {
                let body = r#"{"accepted":2,"duplicates":0,"rejected":0}"#;
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .expect("write response");
                stream.flush().expect("flush response");
            }
        }
    });

    let config = ServerConfig {
        url: format!("http://127.0.0.1:{}", addr.port()),
        ca_cert: Some(ca_cert),
        retry_base_secs: 1,
        retry_max_secs: 2,
        request_timeout_secs: 5,
        ..ServerConfig::default()
    };
    let transport = Transport::new(&config, Some(SECRET.to_owned())).expect("build real transport");
    let credential = Credential::new(PcId::new(), SECRET.to_owned());
    let mut link = Link::with_api(
        transport,
        config,
        Some(credential),
        scratch.directory.join("credential.bin"),
    );
    let outbox = scratch.outbox();
    let at = Utc::now();
    outbox
        .enqueue(&QueuedEvent::now(EventKind::AgentStarted, None, at))
        .expect("enqueue started event");
    outbox
        .enqueue(&QueuedEvent::now(EventKind::AgentStopped, None, at))
        .expect("enqueue stopped event");

    let report = link.poll(at, &outbox, 1, 0, None);
    assert!(
        report.failed,
        "the dropped connection must fail: {report:?}"
    );
    assert!(!report.batch_delivered, "{report:?}");
    assert_eq!(report.state, LinkState::Online);
    assert_eq!(outbox.len().expect("outbox length"), 2);
    assert_eq!(link.counters().failures, 1);
    assert_eq!(handled.load(Ordering::SeqCst), 1);

    // Inside the backoff window the scheduler must not hammer a new socket.
    let early = link.poll(
        at + chrono::Duration::milliseconds(100),
        &outbox,
        1,
        0,
        None,
    );
    assert!(!early.failed && !early.batch_delivered, "{early:?}");
    assert_eq!(handled.load(Ordering::SeqCst), 1);

    // Once the backoff passes, a fresh connection delivers the same batch and
    // the outbox settles.
    let retry_at = at + chrono::Duration::seconds(10);
    let report = link.poll(retry_at, &outbox, 1, 0, None);
    assert!(report.batch_delivered, "{report:?}");
    assert!(!report.failed, "{report:?}");
    assert_eq!(report.events_delivered, 2);
    assert_eq!(report.duplicates, 0);
    assert_eq!(outbox.len().expect("outbox length"), 0);
    assert_eq!(link.counters().batches, 1);
    assert_eq!(link.counters().events, 2);
    assert_eq!(link.counters().failures, 1);

    server.join().expect("loopback server thread");
    assert_eq!(handled.load(Ordering::SeqCst), 2);
}
