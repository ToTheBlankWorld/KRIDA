//! Concurrent load generator for performance measurement.
//!
//! A sequential loop measures the client, not the server: each HTTP round trip
//! through a scripting host costs tens of milliseconds before the server is ever
//! contacted. This tool issues requests from many concurrent tasks so the
//! numbers describe KRIDA rather than PowerShell.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use anyhow::{Context, Result};
use reqwest::Client;
use serde_json::json;

#[derive(Debug)]
struct Args {
    base: String,
    scenario: String,
    requests: u64,
    concurrency: usize,
    credential: Option<String>,
    cookie: Option<String>,
    pc_id: Option<String>,
    batch: usize,
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        base: "http://127.0.0.1:8080".to_owned(),
        scenario: "healthz".to_owned(),
        requests: 1000,
        concurrency: 16,
        credential: None,
        cookie: None,
        pc_id: None,
        batch: 50,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next().with_context(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--base" => args.base = value,
            "--scenario" => args.scenario = value,
            "--requests" => args.requests = value.parse()?,
            "--concurrency" => args.concurrency = value.parse::<usize>()?.max(1),
            "--credential" => args.credential = Some(value),
            "--cookie" => args.cookie = Some(value),
            "--pc" => args.pc_id = Some(value),
            "--batch" => args.batch = value.parse::<usize>()?.max(1),
            other => anyhow::bail!("unknown flag {other}"),
        }
    }
    Ok(args)
}

fn event_batch(pc_id: &str, request_no: u64, batch: usize) -> String {
    let events: Vec<String> = (0..batch)
        .map(|k| {
            let id = request_no * 1_000_000 + k as u64;
            format!(
                r#"{{"event_id":"01920002-0000-7000-8000-{id:012}","pc_id":"{pc_id}","occurred_at":"2026-12-08T18:30:00Z","kind":"agent_resync"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"protocol_version":1,"events":[{}]}}"#,
        events.join(",")
    )
}

/// Total latency of successful requests, in microseconds.
static LATENCY_TOTAL: AtomicU64 = AtomicU64::new(0);
/// Slowest successful request, in microseconds.
static LATENCY_MAX: AtomicU64 = AtomicU64::new(0);

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse_args()?;
    let client = Client::builder()
        .pool_max_idle_per_host(args.concurrency)
        .build()?;

    let done = Arc::new(AtomicU64::new(0));
    let _ = (&LATENCY_TOTAL, &LATENCY_MAX);
    let failures = Arc::new(AtomicU64::new(0));
    let args = Arc::new(args);
    let started = Instant::now();

    let mut tasks = Vec::new();
    for worker in 0..args.concurrency {
        let client = client.clone();
        let done = Arc::clone(&done);
        let failures = Arc::clone(&failures);
        let args = Arc::clone(&args);
        tasks.push(tokio::spawn(async move {
            let per_worker = args.requests / args.concurrency as u64;
            for n in 0..per_worker {
                let request_no = worker as u64 * per_worker + n + 1;
                let started = Instant::now();
                let url = format!("{}{}", args.base, match args.scenario.as_str() {
                    "healthz" => "/healthz".to_owned(),
                    "heartbeat" => "/api/v1/agent/heartbeat".to_owned(),
                    "pcs" => "/api/v1/pcs".to_owned(),
                    "overview" => "/api/v1/overview".to_owned(),
                    "alerts" => "/api/v1/alerts".to_owned(),
                    "events" => "/api/v1/agent/events".to_owned(),
                    other => return Err(anyhow::anyhow!("unknown scenario {other}")),
                });

                let mut request = match args.scenario.as_str() {
                    "healthz" => client.get(&url),
                    "pcs" | "overview" | "alerts" => client.get(&url),
                    _ => client.post(&url),
                };

                if let Some(credential) = &args.credential {
                    request = request.header(
                        reqwest::header::AUTHORIZATION,
                        format!("Bearer {credential}"),
                    );
                }
                if let Some(cookie) = &args.cookie {
                    request = request.header(reqwest::header::COOKIE, cookie.clone());
                }

                request = match args.scenario.as_str() {
                    "heartbeat" => request.header(
                        reqwest::header::CONTENT_TYPE,
                        "application/json",
                    ).body(
                        json!({
                            "protocol_version": 1,
                            "agent_version": "0.1.0",
                            "uptime_secs": 1,
                            "device_count": 1,
                            "outbox_depth": 0
                        })
                        .to_string(),
                    ),
                    "events" => {
                        let pc = args.pc_id.as_deref().context("--pc is required")?;
                        request
                            .header(reqwest::header::CONTENT_TYPE, "application/json")
                            .body(event_batch(pc, request_no, args.batch))
                    }
                    _ => request,
                };

                match request.send().await {
                    Ok(response) if response.status().is_success() => {
                        let micros = started.elapsed().as_micros();
                        LATENCY_TOTAL.fetch_add(micros as u64, Ordering::Relaxed);
                        LATENCY_MAX.fetch_max(micros as u64, Ordering::Relaxed);
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(response) => {
                        eprintln!("unexpected status {}", response.status());
                        failures.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(error) => {
                        eprintln!("request failed: {error}");
                        failures.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            Ok::<(), anyhow::Error>(())
        }));
    }

    for task in tasks {
        task.await??;
    }
    let elapsed = started.elapsed();
    let ok = done.load(Ordering::Relaxed);
    let failed = failures.load(Ordering::Relaxed);

    let unit = if args.scenario == "events" {
        ok * args.batch as u64
    } else {
        ok
    };
    let mean_micros = LATENCY_TOTAL.load(Ordering::Relaxed) as f64 / ok.max(1) as f64;
    println!(
        "scenario={} concurrency={} requests_ok={} requests_failed={} elapsed_ms={} req_per_s={:.1} units_per_s={:.1} mean_latency_ms={:.2} max_latency_ms={:.1}",
        args.scenario,
        args.concurrency,
        ok,
        failed,
        elapsed.as_millis(),
        ok as f64 / elapsed.as_secs_f64(),
        unit as f64 / elapsed.as_secs_f64(),
        mean_micros / 1000.0,
        LATENCY_MAX.load(Ordering::Relaxed) as f64 / 1000.0
    );
    Ok(())
}