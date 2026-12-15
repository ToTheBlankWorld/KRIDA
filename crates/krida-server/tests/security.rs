//! Static security checks that run with the test suite.
//!
//! A CI workflow cannot be pushed from this environment (the token lacks the
//! `workflow` scope), so the checks that *belong* in CI live here instead: they
//! run wherever `cargo test` runs, which the documented gate command does. Three
//! properties are asserted over the repository itself rather than over a
//! running server:
//!
//! 1. every `.route(…)` declaration has an entry in the route catalogue, so an
//!    endpoint cannot exist without a stated access policy and a matrix test;
//! 2. no credential-shaped string is committed;
//! 3. no log line interpolates a credential field.
//!
//! These are source checks, not runtime checks. They are cheap, they run on
//! every change, and they fail for the reason a reviewer would have caught.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use krida_server::routes::catalogue::ROUTES;

/// The repository root, derived from this crate's manifest location.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("the repository root must exist")
}

/// Every source file under `crates/krida-server/src`, recursively.
fn server_sources() -> Vec<PathBuf> {
    fn walk(directory: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

/// Reads `.route("…", get(…)…)` declarations out of the route modules.
///
/// The scan is textual because `axum::Router` does not expose its route table.
/// It is written to fail loudly rather than silently miss a route: every
/// declaration must be on one line and must name at least one method. Both are
/// true of every route in this codebase, and a future multi-line declaration
/// breaks the test with a message telling the author what to do.
fn declared_routes() -> BTreeSet<(String, String)> {
    const METHODS: [(&str, &str); 5] = [
        ("get", "GET"),
        ("post", "POST"),
        ("put", "PUT"),
        ("patch", "PATCH"),
        ("delete", "DELETE"),
    ];

    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes");
    let mut declared = BTreeSet::new();
    for entry in std::fs::read_dir(&directory).expect("routes directory") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("rs") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .expect("file name")
            .to_owned();
        if name == "catalogue.rs" {
            continue;
        }
        let content = std::fs::read_to_string(&path).expect("route source");
        for (line_number, line) in content.lines().enumerate() {
            let Some(marker) = line.find(".route(\"") else {
                continue;
            };
            let rest = &line[marker + ".route(\"".len()..];
            let close = rest.find('"').unwrap_or_else(|| {
                panic!("{name}:{} has an unterminated route path", line_number + 1)
            });
            let route_path = &rest[..close];
            let tail = &rest[close + 1..];
            // `mod.rs` declares the top-level liveness probe; every other file
            // holds a module nested under `/api/v1`.
            let full = if name == "mod.rs" {
                route_path.to_owned()
            } else {
                format!("/api/v1{route_path}")
            };
            let mut methods = 0;
            for (function, method) in METHODS {
                // `get(handler)` and `get(list).post(create)` both match.
                if tail.contains(&format!("{function}(")) {
                    declared.insert((method.to_owned(), full.clone()));
                    methods += 1;
                }
            }
            assert!(
                methods > 0,
                "{name}:{} registers {full} but the scan found no method. Put the declaration on one line \
                 (`get(…).post(…)`) so the catalogue check can see it.",
                line_number + 1
            );
        }
    }
    declared
}

#[test]
fn the_catalogue_and_the_router_declare_the_same_routes() {
    let declared = declared_routes();
    let catalogued: BTreeSet<(String, String)> = ROUTES
        .iter()
        .map(|route| (route.method.as_str().to_owned(), route.path.to_owned()))
        .collect();

    let undeclared_in_catalogue: Vec<_> = declared.difference(&catalogued).collect();
    let catalogued_but_absent: Vec<_> = catalogued.difference(&declared).collect();

    assert!(
        undeclared_in_catalogue.is_empty(),
        "routes exist with no catalogue entry (add them to src/routes/catalogue.rs with an Access): \
         {undeclared_in_catalogue:?}"
    );
    assert!(
        catalogued_but_absent.is_empty(),
        "the catalogue names routes the router does not declare: {catalogued_but_absent:?}"
    );
}

/// Files reported by `git ls-files`, so build output and untracked scratch are
/// never scanned.
fn tracked_files() -> Vec<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root())
        .args(["ls-files", "-z"])
        .output()
        .expect("git must be available to run the committed-secret scan");
    assert!(
        output.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .map(|entry| repo_root().join(entry))
        .collect()
}

/// Token-shaped strings that never belong in a repository.
///
/// The needles are assembled at run time. A scanner that spells a key header out
/// in full is a file the scanner has to exempt, and an exemption is where a real
/// credential would hide.
fn credential_shapes(line: &str) -> Vec<&'static str> {
    let mut found = Vec::new();

    let key_begin = concat!("-----", "BEGIN");
    let key_label = concat!("PRIVATE KEY", "-----");
    if line.contains(key_begin) && line.contains(key_label) {
        found.push("a private key block");
    }
    for (prefix, minimum, description) in [
        ("AKIA", 16, "an AWS access key id"),
        ("ghp_", 36, "a GitHub personal access token"),
        ("gho_", 36, "a GitHub OAuth token"),
        ("github_pat_", 20, "a GitHub fine-grained token"),
        ("xoxb-", 20, "a Slack bot token"),
        ("xoxp-", 20, "a Slack user token"),
        ("AIza", 35, "a Google API key"),
        ("npm_", 30, "an npm token"),
        ("sk-ant-", 20, "an Anthropic API key"),
        ("sk_live_", 10, "a Stripe live key"),
        ("rk_live_", 10, "a Stripe restricted live key"),
    ] {
        if contains_run(line, prefix, minimum) {
            found.push(description);
        }
    }

    if looks_like_a_jwt(line) {
        found.push("a JSON Web Token");
    }
    if postgres_url_has_a_real_password(line) {
        found.push("a database URL with a password");
    }

    found
}

/// Whether `line` contains `prefix` followed by at least `minimum` token
/// characters.
fn contains_run(line: &str, prefix: &str, minimum: usize) -> bool {
    let mut from = 0;
    while let Some(offset) = line[from..].find(prefix) {
        let start = from + offset + prefix.len();
        let run = line[start..]
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '_' | '-')
            })
            .count();
        if run >= minimum {
            return true;
        }
        from = start;
    }
    false
}

fn looks_like_a_jwt(line: &str) -> bool {
    let mut from = 0;
    while let Some(offset) = line[from..].find("eyJ") {
        let start = from + offset;
        let candidate = &line[start..];
        let parts: Vec<&str> = candidate.split('.').take(3).collect();
        if parts.len() == 3 {
            let enough = parts[0].len() >= 13
                && parts[1].chars().take(10).count() >= 10
                && parts[2]
                    .chars()
                    .take_while(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '-' | '_')
                    })
                    .count()
                    >= 10;
            if enough {
                return true;
            }
        }
        from = start + 3;
    }
    false
}

/// The development database password is a documented loopback convenience
/// (`docker-compose.yml`, `DEVELOPMENT.md`), not a credential: it is published
/// on purpose and must never be reused outside a throwaway container. Everything
/// else in the userinfo of a connection URL is treated as a secret.
fn postgres_url_has_a_real_password(line: &str) -> bool {
    const PREFIX: &str = "postgres://";
    let mut from = 0;
    while let Some(offset) = line[from..].find(PREFIX) {
        let start = from + offset + PREFIX.len();
        let authority = line[start..]
            .split(|character: char| character.is_whitespace() || matches!(character, '"' | '\''))
            .next()
            .unwrap_or_default();
        if let Some((userinfo, _host)) = authority.split_once('@')
            && let Some((user, password)) = userinfo.split_once(':')
        {
            let is_dev = user == "krida" && password == "krida_dev_only";
            let is_placeholder = user == "krida" && password == "krida";
            if !password.is_empty() && !is_dev && !is_placeholder {
                return true;
            }
        }
        from = start;
    }
    false
}

#[test]
fn the_scan_recognises_a_credential_and_ignores_ordinary_text() {
    // Built at run time so this test file does not itself contain the shapes.
    let aws = format!("aws_key = AKIA{}", "A".repeat(16));
    assert!(credential_shapes(&aws).contains(&"an AWS access key id"));
    let github = format!("token: ghp_{}", "a".repeat(36));
    assert!(credential_shapes(&github).contains(&"a GitHub personal access token"));
    let jwt = format!(
        "Authorization: Bearer eyJ{}.eyJ{}.{}",
        "a".repeat(12),
        "b".repeat(12),
        "c".repeat(12)
    );
    assert!(credential_shapes(&jwt).contains(&"a JSON Web Token"));
    // Assembled for the same reason as the needles above: the fixture must not be
    // a credential-shaped line in the working tree.
    let scheme = concat!("postgres", "://");
    let url = format!("DATABASE_URL={scheme}krida:not-a-dev-password@db.example/krida");
    assert!(credential_shapes(&url).contains(&"a database URL with a password"));

    for innocent in [
        "the token budget is 600 requests",
        "password: <redacted>",
        "postgres://krida:krida_dev_only@127.0.0.1:5432/krida",
        "postgres://krida:krida@127.0.0.1/krida",
        "identifier = ghp-not-a-token",
        "let key = \"AKIA\";",
    ] {
        assert!(
            credential_shapes(innocent).is_empty(),
            "{innocent:?} was reported as a credential"
        );
    }
}

#[test]
fn no_credential_shaped_string_is_committed() {
    let mut findings = Vec::new();
    for path in tracked_files() {
        // Build output and binaries are either ignored by git or unreadable as
        // UTF-8; `read_to_string` failing is the check for the latter.
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            for shape in credential_shapes(line) {
                findings.push(format!("{}:{}: {shape}", path.display(), index + 1));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "credential-shaped strings are committed:\n{}",
        findings.join("\n")
    );
}

/// Fields whose value must never reach a log line.
const SENSITIVE_FIELDS: [&str; 8] = [
    "password",
    "credential",
    "token",
    "secret",
    "digest",
    "ticket",
    "authorization",
    "cookie",
];

/// The tracing macros whose arguments are scanned.
const TRACING_MACROS: [&str; 5] = ["trace!", "debug!", "info!", "warn!", "error!"];

/// Everything between a tracing macro's `(` and its message literal.
///
/// `window` is the text that follows the macro name. The event's fields come
/// before the message string; stopping at the first quote or statement end is
/// what keeps a message that mentions a credential (for example
/// `"credential rotation refused"`) from being a finding.
fn fields_before_message(window: &str) -> &str {
    let bounded = &window[..window.len().min(500)];
    let end = bounded.find(['"', ';']).unwrap_or(bounded.len());
    &bounded[..end]
}

#[test]
fn the_log_scan_understands_a_tracing_call() {
    assert_eq!(
        fields_before_message("%pc_id, customer = %label, \"session started\")"),
        "%pc_id, customer = %label, "
    );
    assert!(fields_before_message("password = %body.password, \"login\")").contains("password"));
    // The word in the message must not be mistaken for a field.
    assert!(
        !fields_before_message("%pc_id, \"credential rotation refused\")").contains("credential")
    );
}

#[test]
fn no_log_line_interpolates_a_credential() {
    let mut findings = Vec::new();
    for path in server_sources() {
        let content = std::fs::read_to_string(&path).expect("source");
        for macro_name in TRACING_MACROS {
            let needle = format!("{macro_name}(");
            let mut from = 0;
            while let Some(offset) = content[from..].find(&needle) {
                let start = from + offset;
                let fields = fields_before_message(&content[start + needle.len()..]);
                for field in SENSITIVE_FIELDS {
                    if fields.contains(field) {
                        let line = content[..start].matches('\n').count() + 1;
                        findings.push(format!(
                            "{}:{line}: a log field mentions {field:?}",
                            path.display()
                        ));
                    }
                }
                from = start + needle.len();
            }
        }
    }
    assert!(
        findings.is_empty(),
        "a credential field reaches a log line:\n{}",
        findings.join("\n")
    );
}
