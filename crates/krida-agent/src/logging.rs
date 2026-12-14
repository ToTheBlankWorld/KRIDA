//! Structured, rotating, redacted logs.
//!
//! Two rules shape this module.
//!
//! 1. **The agent never logs a secret.** That is a code-level rule: fields are
//!    chosen as an allow-list (device keys, counts, paths, error text), never
//!    by dumping a request, a configuration value or an environment variable.
//!    A log line that interpolates a whole struct is a defect.
//! 2. **A second barrier exists anyway.** [`redact`] scans every completed line
//!    before it reaches a file or the console and masks the value that follows
//!    a credential-shaped key, plus bearer tokens. It is a net, not a licence:
//!    it catches the mistake that gets past review, and its tests pin the
//!    behaviour so a future edit cannot quietly widen what is written.
//!
//! Rotation is daily because the agent is long-lived and the whole point of a
//! local log is that it survives until someone reads it. Retirement is by file
//! count so a misconfigured machine cannot fill its system disk with history.
//! Writes are synchronous: a burst of a few lines per minute does not justify a
//! background thread, and a background thread would need a guard that a future
//! edit could drop, silently discarding log output.

use std::io::{self, Write};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::reload;
use tracing_subscriber::util::SubscriberInitExt;

use crate::config::{LogLevel, LoggingConfig, ResolvedPaths};
use crate::error::AgentError;

/// Keys whose values are masked. Matched case-insensitively at a word
/// boundary and followed by `=`, `: ` or `:"`.
const SENSITIVE_KEYS: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "token",
    "credential",
    "credentials",
    "authorization",
    "apikey",
    "api_key",
    "private_key",
    "enrollment_token",
    "agent_secret",
    "session",
    "cookie",
];

/// Placeholder written instead of a masked value.
pub const REDACTED: &str = "[redacted]";

/// Masks credential-shaped values in one log line.
///
/// The scan is deliberately simple and conservative: it looks for a known key
/// followed by a separator, and masks the run of characters after it up to the
/// next whitespace, comma, semicolon or closing quote. That covers
/// `password=hunter2`, `"token": "abc"` and `Authorization: Bearer abc`, which
/// is what a mistake in a `tracing` field actually produces.
#[must_use]
pub fn redact(line: &str) -> String {
    let mut output = String::with_capacity(line.len());
    let mut rest = line;

    while let Some((index, key_len)) = find_sensitive_key(rest) {
        let (head, tail) = rest.split_at(index);
        output.push_str(head);
        let separator = &tail[key_len..];
        // Keep the key and the separator, mask the value.
        let (separator, value) = split_separator(separator);
        output.push_str(&tail[..key_len]);
        output.push_str(separator);
        let (masked, consumed) = masked_value(value);
        output.push_str(&masked);
        rest = &value[consumed..];
    }

    output.push_str(rest);
    output
}

/// Finds the next sensitive key at a word boundary.
fn find_sensitive_key(text: &str) -> Option<(usize, usize)> {
    let lowercase = text.to_ascii_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for key in SENSITIVE_KEYS {
        let mut from = 0;
        while let Some(found) = lowercase[from..].find(key) {
            let index = from + found;
            let before_ok = index == 0
                || !lowercase[..index]
                    .chars()
                    .next_back()
                    .is_some_and(|character| character.is_alphanumeric() || character == '_');
            let after = index + key.len();
            let separator = text[after..].trim_start_matches([' ', '\t']);
            let after_ok = separator.starts_with('=')
                || separator.starts_with(':')
                || separator.starts_with("\":")
                || separator.starts_with("\"=");
            if before_ok && after_ok && best.is_none_or(|(current, _)| index < current) {
                best = Some((index, key.len()));
                break;
            }
            from = index + key.len();
        }
    }
    best
}

/// Splits a separator (`=`, `: `, `": "` …) from the value after it.
///
/// The separator keeps whatever spaces followed it, so redaction changes the
/// value and nothing else about the line.
fn split_separator(text: &str) -> (&str, &str) {
    // A quote that belongs to the key may sit between the key and the colon.
    if text.starts_with("\":") || text.starts_with("\"=") {
        return split_after(text, 2);
    }
    if text.starts_with('=') || text.starts_with(':') {
        return split_after(text, 1);
    }
    ("", text)
}

fn split_after(text: &str, separator_len: usize) -> (&str, &str) {
    let rest = &text[separator_len..];
    let trimmed = rest.trim_start_matches(' ');
    let length = text.len() - trimmed.len();
    (&text[..length], trimmed)
}

/// Produces the replacement for one value and reports how many bytes of
/// `value` it consumed.
///
/// Three shapes are handled, because those are the three a log line actually
/// takes:
///
/// - `"quoted"` (a JSON or debug-formatted field) is replaced *including* its
///   quotes, so the line stays syntactically valid;
/// - `Bearer token` keeps the scheme and masks the token, so the reader can
///   still tell what kind of credential leaked;
/// - a bare token is masked up to the next delimiter.
fn masked_value(value: &str) -> (String, usize) {
    if value.len() >= 7 && value[..7].eq_ignore_ascii_case("bearer ") {
        let token = &value[7..];
        let length = token
            .char_indices()
            .find(|(_, character)| is_value_delimiter(*character))
            .map_or(token.len(), |(offset, _)| offset);
        if length == 0 {
            return (REDACTED.to_owned(), 7);
        }
        return (format!("Bearer {REDACTED}"), 7 + length);
    }

    if let Some(quoted) = value.strip_prefix('"') {
        let length = quoted.find('"').map_or(quoted.len(), |offset| offset + 1);
        return (format!("\"{REDACTED}\""), length + 1);
    }

    let length = value
        .char_indices()
        .find(|(_, character)| is_value_delimiter(*character))
        .map_or(value.len(), |(offset, _)| offset);
    if length == 0 {
        return (String::new(), 0);
    }
    (REDACTED.to_owned(), length)
}

/// Where a bare credential value stops.
fn is_value_delimiter(character: char) -> bool {
    character.is_whitespace() || matches!(character, ',' | ';' | '}' | ']' | '"' | '\'')
}

/// A writer that redacts each completed line.
///
/// Partial lines are buffered until their newline arrives, because redaction
/// has to see the whole line to know where a value ends. The buffer is bounded
/// by the writer's caller: `tracing` formats one event at a time and always
/// terminates it, so a partial line only exists between two `write` calls for
/// the same event.
#[derive(Debug)]
pub struct RedactingWriter<W: Write> {
    inner: W,
    pending: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    /// Wraps a writer.
    pub const fn new(inner: W) -> Self {
        Self {
            inner,
            pending: Vec::new(),
        }
    }

    /// Flushes whatever is buffered, redacted.
    ///
    /// # Errors
    ///
    /// Propagates write failures from the inner writer.
    pub fn flush_pending(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return self.inner.flush();
        }
        let text = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending.clear();
        self.inner.write_all(redact(&text).as_bytes())?;
        self.inner.flush()
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut written = 0;
        for chunk in bytes.split_inclusive(|byte| *byte == b'\n') {
            written += chunk.len();
            self.pending.extend_from_slice(chunk);
            if chunk.ends_with(b"\n") {
                let text = String::from_utf8_lossy(&self.pending).into_owned();
                self.pending.clear();
                self.inner.write_all(redact(&text).as_bytes())?;
            }
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_pending()
    }
}

/// Makes a redacting writer for each event.
#[derive(Debug, Clone)]
pub struct RedactingMakeWriter<W> {
    inner: W,
}

impl<W> RedactingMakeWriter<W> {
    /// Wraps a [`MakeWriter`].
    pub const fn new(inner: W) -> Self {
        Self { inner }
    }
}

impl<'a, W> MakeWriter<'a> for RedactingMakeWriter<W>
where
    W: MakeWriter<'a>,
{
    type Writer = RedactingWriter<W::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter::new(self.inner.make_writer())
    }
}

/// Handle to the installed subscriber.
///
/// Two things are true about this value:
///
/// - dropping it does not stop logging, because the writers are synchronous;
/// - it is the only way to change verbosity without restarting.
#[derive(Debug)]
pub struct LogHandle {
    filter: reload::Handle<EnvFilter, tracing_subscriber::Registry>,
    level: LogLevel,
}

impl LogHandle {
    /// Applies a new verbosity.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Logging`] when the subscriber has been shut down or
    /// the directive is rejected.
    pub fn set_level(&mut self, level: LogLevel) -> Result<(), AgentError> {
        if level == self.level {
            return Ok(());
        }
        let filter = EnvFilter::try_new(level.as_str())
            .map_err(|error| AgentError::Logging(format!("invalid log level: {error}")))?;
        self.filter
            .reload(filter)
            .map_err(|error| AgentError::Logging(format!("cannot change log level: {error}")))?;
        self.level = level;
        Ok(())
    }

    /// The level currently in force.
    #[must_use]
    pub const fn level(&self) -> LogLevel {
        self.level
    }
}

/// Installs the process-wide subscriber.
///
/// The caller keeps the returned handle for as long as the process runs; a
/// dropped handle is fine for logging but makes a live level change impossible.
///
/// # Errors
///
/// Returns [`AgentError::Logging`] when the log directory cannot be created, the
/// rolling appender cannot be opened, or a subscriber is already installed.
pub fn init(
    logging: &LoggingConfig,
    paths: &ResolvedPaths,
    console: bool,
) -> Result<LogHandle, AgentError> {
    std::fs::create_dir_all(&paths.log_dir)?;

    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("krida-agent")
        .filename_suffix("log")
        .max_log_files(logging.max_files.max(1))
        .build(&paths.log_dir)
        .map_err(|error| {
            AgentError::Logging(format!(
                "cannot open log directory {}: {error}",
                paths.log_dir.display()
            ))
        })?;

    let (filter, filter_handle) = reload::Layer::new(filter_for(logging.level)?);

    // The file layer is the durable record and is always installed. The console
    // layer exists only in console mode so a service does not write to a handle
    // nobody owns.
    if console {
        tracing_subscriber::registry()
            .with(filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(RedactingMakeWriter::new(appender)),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(RedactingMakeWriter::new(io::stdout)),
            )
            .try_init()
            .map_err(|error| AgentError::Logging(format!("cannot install logging: {error}")))?;
    } else {
        tracing_subscriber::registry()
            .with(filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(RedactingMakeWriter::new(appender)),
            )
            .try_init()
            .map_err(|error| AgentError::Logging(format!("cannot install logging: {error}")))?;
    }

    Ok(LogHandle {
        filter: filter_handle,
        level: logging.level,
    })
}

fn filter_for(level: LogLevel) -> Result<EnvFilter, AgentError> {
    EnvFilter::try_new(level.as_str())
        .map_err(|error| AgentError::Logging(format!("invalid log level: {error}")))
}

/// Formats the level as a fixed-width label, used by tests and diagnostics.
#[must_use]
pub fn level_label(level: LogLevel) -> &'static str {
    level.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_field_is_masked() {
        assert_eq!(
            redact("login failed password=hunter2 for user bob"),
            "login failed password=[redacted] for user bob"
        );
    }

    #[test]
    fn a_json_shaped_token_is_masked() {
        assert_eq!(
            redact(r#"request {"token": "abc123", "other": 1}"#),
            r#"request {"token": "[redacted]", "other": 1}"#
        );
    }

    #[test]
    fn a_bearer_token_is_masked_but_keeps_its_scheme() {
        let line = "outbound Authorization: Bearer eyJhbGciOi.eyJzdWIi.sig";
        let redacted = redact(line);
        assert!(!redacted.contains("eyJhbGciOi"), "{redacted}");
        assert!(redacted.contains("Bearer [redacted]"), "{redacted}");
    }

    #[test]
    fn ordinary_fields_survive_untouched() {
        let line = "event=device_connected key=serial:ABC device_count=4";
        assert_eq!(redact(line), line);
    }

    #[test]
    fn the_word_token_inside_an_identifier_is_not_a_key() {
        let line = "module=tokenizer status=ready";
        assert_eq!(redact(line), line);
    }

    #[test]
    fn a_key_without_a_value_is_left_alone() {
        let line = "waiting for token";
        assert_eq!(redact(line), line);
    }

    #[test]
    fn the_writer_redacts_complete_lines_and_buffers_partial_ones() {
        let mut buffer = Vec::new();
        {
            let mut writer = RedactingWriter::new(&mut buffer);
            writer
                .write_all(b"first line secret=one\nsecond ")
                .expect("write");
            writer.write_all(b"line secret=two\n").expect("write");
            writer.flush().expect("flush");
        }
        let text = String::from_utf8(buffer).expect("utf-8");
        assert_eq!(
            text,
            "first line secret=[redacted]\nsecond line secret=[redacted]\n"
        );
    }

    #[test]
    fn flushing_a_partial_line_still_redacts_it() {
        let mut buffer = Vec::new();
        {
            let mut writer = RedactingWriter::new(&mut buffer);
            writer.write_all(b"trailing secret=abc").expect("write");
            writer.flush().expect("flush");
        }
        assert_eq!(
            String::from_utf8(buffer).expect("utf-8"),
            "trailing secret=[redacted]"
        );
    }

    #[test]
    fn the_level_label_matches_the_configuration_language() {
        assert_eq!(level_label(LogLevel::Trace), "trace");
        assert_eq!(level_label(LogLevel::Warn), "warn");
    }
}
