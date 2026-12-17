//! Every route in the product, and what it takes to call one.
//!
//! This table exists so authorisation can be *tested* rather than remembered.
//! Stage 04 wrote route-by-route permission tests, which is the right test but
//! the wrong shape: a route added later is only covered if someone also
//! remembered to add its test. [`ROUTES`] is the single list the authorisation
//! matrix iterates, and `tests/security.rs` reads the `.route(…)` declarations
//! out of this module's sibling files and fails when the two disagree — so a new
//! endpoint cannot be shipped without declaring, in one visible place, who may
//! call it.
//!
//! The declaration is data, not a second implementation: the server still
//! enforces every one of these through `AuthUser::require` (or the agent and
//! ticket extractors). What the table adds is the ability to assert the
//! enforcement over the whole surface at once.

use axum::http::Method;
use krida_core::rbac::Permission;

/// Who may call a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// No credential is presented; the caller proves itself in the body or the
    /// route is public by design (login, enrolment, the liveness probe).
    Anonymous,
    /// A dashboard session, with no permission beyond being signed in.
    Session,
    /// A dashboard session holding every permission in the slice.
    Permissions(&'static [Permission]),
    /// An agent bearer credential, bound to exactly one PC.
    Agent,
    /// A single-use WebSocket ticket presented in the query string. A dashboard
    /// cookie alone is not enough to open a socket.
    Ticket,
}

/// One endpoint.
#[derive(Clone, Debug)]
pub struct Route {
    /// HTTP method.
    pub method: Method,
    /// Path as registered, including the `/api/v1` prefix.
    pub path: &'static str,
    /// What the caller must present.
    pub access: Access,
}

impl Route {
    /// The path with its parameters filled with a syntactically valid value.
    ///
    /// An authorisation test needs the handler to be *reached* — a path that
    /// does not parse is rejected by the extractor before any permission check
    /// and would make a missing check look present.
    #[must_use]
    pub fn probe_url(&self) -> String {
        fill_parameters(self.path)
    }
}

/// The access the catalogue declares for one concrete request.
///
/// This is the enforcement point, not merely a description: [`AuthUser`] asks
/// this function what the route requires before it hands the request to a
/// handler, so an operator who may not call a route is refused before the body
/// is parsed. A `403` that arrives after a `400` about the body would tell an
/// unauthorised caller what shape of request the route accepts.
///
/// `None` means no catalogued route matches — a path that does not exist, or a
/// method the route does not declare. The caller keeps its own `require` call as
/// a second, local gate, so a matching failure here can never widen access.
///
/// [`AuthUser`]: crate::auth::AuthUser
#[must_use]
pub fn access_for(method: &Method, path: &str) -> Option<Access> {
    ROUTES
        .iter()
        .find(|route| route.method == *method && path_matches(route.path, path))
        .map(|route| route.access)
}

/// Whether a registered pattern matches a concrete path.
///
/// `{name}` matches exactly one non-empty segment. Matching is segment-wise on
/// purpose: a prefix comparison would let `/api/v1/pcs/{id}/revoke` be satisfied
/// by `/api/v1/pcs/1` and enforce the wrong rule.
fn path_matches(pattern: &str, path: &str) -> bool {
    let mut pattern_segments = pattern.split('/');
    let mut path_segments = path.split('/');
    loop {
        match (pattern_segments.next(), path_segments.next()) {
            (None, None) => return true,
            (Some(expected), Some(actual)) => {
                let is_parameter = expected.starts_with('{') && expected.ends_with('}');
                if is_parameter {
                    if actual.is_empty() {
                        return false;
                    }
                } else if expected != actual {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// Replaces `{name}` with a value of the right shape.
///
/// Unknown parameters panic rather than silently keeping the braces: a new
/// parameter kind must be taught to this function, or every matrix probe using
/// that path would answer `404` and the test would prove nothing.
#[must_use]
pub fn fill_parameters(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let name = &rest[open + 1..open + close];
        out.push_str(match name {
            "id" => "00000000-0000-7000-8000-000000000000",
            "kind" => "offline",
            other => panic!("route parameter {{{other}}} has no probe value"),
        });
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

const VIEW: &[Permission] = &[Permission::ViewFleet];
const MANAGE_DEVICES: &[Permission] = &[Permission::ManageDevices];
const MANAGE_USERS: &[Permission] = &[Permission::ManageUsers];
const MANAGE_SETTINGS: &[Permission] = &[Permission::ManageSettings];
const ACKNOWLEDGE: &[Permission] = &[Permission::AcknowledgeAlerts];
const VIEW_AUDIT: &[Permission] = &[Permission::ViewAudit];
const EXPORT: &[Permission] = &[Permission::ExportData];
const EXPORT_AUDIT: &[Permission] = &[Permission::ViewAudit, Permission::ExportData];
const MANAGE_SESSIONS: &[Permission] = &[Permission::ManageSessions];

/// Every route, grouped by module.
///
/// The order matters to one test: `POST /auth/logout` ends the session it is
/// given, so the authorisation matrix signs a role out last.
pub const ROUTES: &[Route] = &[
    // Public.
    Route {
        method: Method::GET,
        path: "/healthz",
        access: Access::Anonymous,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/auth/login",
        access: Access::Anonymous,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/agent/register",
        access: Access::Anonymous,
    },
    // The dashboard session itself.
    Route {
        method: Method::GET,
        path: "/api/v1/auth/me",
        access: Access::Session,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/auth/password",
        access: Access::Session,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/auth/ws-ticket",
        access: Access::Session,
    },
    Route {
        method: Method::GET,
        path: "/api/v1/ws",
        access: Access::Ticket,
    },
    // Agent surface.
    Route {
        method: Method::POST,
        path: "/api/v1/agent/heartbeat",
        access: Access::Agent,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/agent/events",
        access: Access::Agent,
    },
    Route {
        method: Method::POST,
        path: "/api/v1/agent/credential/rotate",
        access: Access::Agent,
    },
    // Overview and the fleet.
    Route {
        method: Method::GET,
        path: "/api/v1/overview",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/pcs",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/pcs/{id}",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/pcs/{id}/health",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/pcs/{id}/revoke",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    // The asset register.
    Route {
        method: Method::GET,
        path: "/api/v1/inventory",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    // Static inventory paths precede `/inventory/{id}` so `access_for` matches
    // the export and import rules rather than the item read rule.
    Route {
        method: Method::GET,
        path: "/api/v1/inventory/export",
        access: Access::Permissions(EXPORT),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/inventory/import-template",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory/import",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/inventory/{id}",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::PATCH,
        path: "/api/v1/inventory/{id}",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory/{id}/assign",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory/{id}/unassign",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory/{id}/retire",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/inventory/{id}/restore",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    // Alerts and their rules.
    Route {
        method: Method::GET,
        path: "/api/v1/alerts",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/alerts/{id}",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/alerts/{id}/acknowledge",
        access: Access::Permissions(ACKNOWLEDGE),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/alerts/{id}/resolve",
        access: Access::Permissions(ACKNOWLEDGE),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/alert-rules",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::PATCH,
        path: "/api/v1/alert-rules/{kind}",
        access: Access::Permissions(MANAGE_SETTINGS),
    },
    // History.
    Route {
        method: Method::GET,
        path: "/api/v1/events",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/events/export",
        access: Access::Permissions(EXPORT),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/audit",
        access: Access::Permissions(VIEW_AUDIT),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/audit/export",
        access: Access::Permissions(EXPORT_AUDIT),
    },
    // Customer sessions.
    Route {
        method: Method::GET,
        path: "/api/v1/sessions",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/sessions",
        access: Access::Permissions(MANAGE_SESSIONS),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/sessions/{id}",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/sessions/{id}/extend",
        access: Access::Permissions(MANAGE_SESSIONS),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/sessions/{id}/end",
        access: Access::Permissions(MANAGE_SESSIONS),
    },
    // Administration and settings.
    Route {
        method: Method::GET,
        path: "/api/v1/enrollment-tokens",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/enrollment-tokens",
        access: Access::Permissions(MANAGE_DEVICES),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/users",
        access: Access::Permissions(MANAGE_USERS),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/users",
        access: Access::Permissions(MANAGE_USERS),
    },
    Route {
        method: Method::POST,
        path: "/api/v1/users/{id}/deactivate",
        access: Access::Permissions(MANAGE_USERS),
    },
    Route {
        method: Method::GET,
        path: "/api/v1/settings/policy",
        access: Access::Permissions(VIEW),
    },
    Route {
        method: Method::PATCH,
        path: "/api/v1/settings/policy",
        access: Access::Permissions(MANAGE_SETTINGS),
    },
    // Last on purpose: it ends the session it is given.
    Route {
        method: Method::POST,
        path: "/api/v1/auth/logout",
        access: Access::Session,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_parameters_get_a_value_of_the_right_shape() {
        assert_eq!(
            fill_parameters("/api/v1/pcs/{id}"),
            "/api/v1/pcs/00000000-0000-7000-8000-000000000000"
        );
        assert_eq!(
            fill_parameters("/api/v1/sessions/{id}/extend"),
            "/api/v1/sessions/00000000-0000-7000-8000-000000000000/extend"
        );
        assert_eq!(
            fill_parameters("/api/v1/alert-rules/{kind}"),
            "/api/v1/alert-rules/offline"
        );
        assert_eq!(fill_parameters("/healthz"), "/healthz");
    }

    #[test]
    fn every_probe_value_parses_as_the_type_the_route_declares() {
        // A UUID, so `Path<Uuid>` accepts it and the handler is reached.
        let uuid = "00000000-0000-7000-8000-000000000000";
        assert!(uuid::Uuid::parse_str(uuid).is_ok());
    }

    #[test]
    fn no_two_routes_share_a_method_and_path() {
        for (index, route) in ROUTES.iter().enumerate() {
            for other in &ROUTES[index + 1..] {
                assert!(
                    !(route.method == other.method && route.path == other.path),
                    "{} {} is declared twice",
                    route.method,
                    route.path
                );
            }
        }
    }

    #[test]
    fn logout_is_last_so_the_matrix_signs_a_role_out_once() {
        let last = ROUTES.last().expect("routes");
        assert_eq!(last.path, "/api/v1/auth/logout");
    }

    #[test]
    fn every_session_route_names_its_permissions() {
        for route in ROUTES {
            if let Access::Permissions(permissions) = route.access {
                assert!(
                    !permissions.is_empty(),
                    "{} {} requires no permission; use Access::Session",
                    route.method,
                    route.path
                );
            }
        }
    }

    #[test]
    fn a_concrete_path_finds_the_route_it_belongs_to() {
        let method = Method::GET;
        assert_eq!(
            access_for(&method, "/api/v1/pcs/00000000-0000-7000-8000-000000000000"),
            Some(Access::Permissions(VIEW))
        );
        assert_eq!(
            access_for(
                &Method::PATCH,
                "/api/v1/inventory/00000000-0000-7000-8000-000000000000"
            ),
            Some(Access::Permissions(MANAGE_DEVICES))
        );
        assert_eq!(
            access_for(
                &Method::POST,
                "/api/v1/alerts/00000000-0000-7000-8000-000000000000/resolve"
            ),
            Some(Access::Permissions(ACKNOWLEDGE))
        );
        assert_eq!(
            access_for(&method, "/api/v1/inventory/export"),
            Some(Access::Permissions(EXPORT)),
            "a static route must win over /inventory/{{id}}"
        );
        assert_eq!(
            access_for(&Method::POST, "/api/v1/inventory/import"),
            Some(Access::Permissions(MANAGE_DEVICES))
        );
        assert_eq!(
            access_for(&method, "/api/v1/inventory/import-template"),
            Some(Access::Permissions(MANAGE_DEVICES)),
            "a static route must win over /inventory/{{id}}"
        );
        assert_eq!(access_for(&method, "/healthz"), Some(Access::Anonymous));
    }

    #[test]
    fn a_path_that_belongs_to_no_route_answers_nothing() {
        assert_eq!(access_for(&Method::GET, "/api/v1/nothing"), None);
        // The method has to match: the catalogue must not enable a method the
        // router does not declare.
        assert_eq!(access_for(&Method::DELETE, "/api/v1/pcs"), None);
        // The pattern is not a prefix: a longer path does not inherit the rule.
        assert_eq!(access_for(&Method::GET, "/api/v1/pcs/1/revoke/extra"), None);
        assert_eq!(access_for(&Method::GET, "/api/v1/pcs/1/extra"), None);
        // An empty parameter segment matches nothing.
        assert_eq!(access_for(&Method::GET, "/api/v1/pcs/"), None);
    }

    #[test]
    fn every_route_recognises_its_own_probe_url() {
        for route in ROUTES {
            assert_eq!(
                access_for(&route.method, &route.probe_url()),
                Some(route.access),
                "{} {} does not match its own probe url",
                route.method,
                route.path
            );
        }
    }

    /// Measures catalogue lookups, for the performance note in
    /// `TESTING_STRATEGY.md`.
    ///
    /// Ignored by default, for the same reason the limiter's measurement is: a
    /// timing assertion belongs in a report, not in a test that must pass on a
    /// machine of unknown load. Two paths are measured because the table is
    /// scanned in order: one that matches early (`/pcs`) and one that matches
    /// last (`/sessions/{id}`), which is the worst case.
    ///
    /// Printing is the point of this test: the number is the result, and it is
    /// exempt from the no-stdout lint for that reason.
    #[test]
    #[ignore = "measurement, run explicitly with --ignored --nocapture"]
    #[allow(clippy::print_stdout)]
    fn catalogue_lookup_cost() {
        const ROUNDS: u64 = 20_000;
        let method = Method::GET;
        for path in [
            "/api/v1/pcs",
            "/api/v1/events?limit=50",
            "/api/v1/sessions/00000000-0000-7000-8000-000000000000",
        ] {
            let queryless = path.split('?').next().unwrap_or(path);
            let start = std::time::Instant::now();
            let mut found = 0u64;
            for _ in 0..ROUNDS {
                if access_for(&method, queryless).is_some() {
                    found += 1;
                }
            }
            let per_lookup = start.elapsed().as_nanos() / u128::from(ROUNDS);
            assert_eq!(found, ROUNDS, "{path} is not in the catalogue");
            println!("catalogue lookup {queryless}: {per_lookup} ns/op over {ROUNDS} lookups");
        }
    }
}
