use axum::http::{HeaderName, Method, Uri, header};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::env::ENV;

pub fn cors_layer() -> CorsLayer {
    let app_url = ENV.app_url.clone();
    let root_domain = ENV.root_domain.clone();

    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(
            move |origin: &axum::http::HeaderValue, _parts: &axum::http::request::Parts| {
                origin
                    .to_str()
                    .map(|value| origin_allowed(value, &app_url, &root_domain))
                    .unwrap_or(false)
            },
        ))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
        .expose_headers([HeaderName::from_static("x-request-id")])
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedOrigin {
    scheme: String,
    host: String,
    port: Option<u16>,
}

fn parse_origin(value: &str) -> Option<ParsedOrigin> {
    let uri: Uri = value.parse().ok()?;
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let host = uri.host()?.trim_end_matches('.').to_ascii_lowercase();
    let port = match uri.port_u16() {
        Some(443) if scheme == "https" => None,
        Some(80) if scheme == "http" => None,
        port => port,
    };
    Some(ParsedOrigin { scheme, host, port })
}

fn origin_allowed(origin: &str, app_url: &str, root_domain: &str) -> bool {
    let Some(app) = parse_origin(app_url) else {
        return false;
    };
    let Some(candidate) = parse_origin(origin) else {
        return false;
    };
    if candidate.scheme != app.scheme || candidate.port != app.port {
        return false;
    }
    if candidate.host == app.host {
        return true;
    }

    let root_domain = root_domain.trim_end_matches('.').to_ascii_lowercase();
    if root_domain.is_empty() {
        return false;
    }
    candidate.host == root_domain || candidate.host.ends_with(&format!(".{root_domain}"))
}

#[cfg(test)]
mod tests {
    use super::origin_allowed;

    #[test]
    fn allows_app_origin_and_tenant_origins() {
        assert!(origin_allowed(
            "http://localhost:3000",
            "http://localhost:3000",
            "localhost"
        ));
        assert!(origin_allowed(
            "http://acme.localhost:3000",
            "http://localhost:3000",
            "localhost"
        ));
        assert!(origin_allowed(
            "https://myretreatnest.com",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(origin_allowed(
            "https://acme.myretreatnest.com",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
    }

    #[test]
    fn rejects_foreign_origins() {
        assert!(!origin_allowed(
            "https://evil.example",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(!origin_allowed(
            "https://myretreatnest.com.evil.example",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(!origin_allowed(
            "https://notmyretreatnest.com",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
    }

    #[test]
    fn rejects_wrong_scheme_and_port() {
        assert!(!origin_allowed(
            "http://acme.myretreatnest.com",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(!origin_allowed(
            "https://acme.myretreatnest.com:8443",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(!origin_allowed(
            "http://localhost:4000",
            "http://localhost:3000",
            "localhost"
        ));
    }

    #[test]
    fn treats_default_ports_as_equivalent() {
        assert!(origin_allowed(
            "https://myretreatnest.com:443",
            "https://myretreatnest.com",
            "myretreatnest.com"
        ));
        assert!(origin_allowed(
            "https://acme.myretreatnest.com",
            "https://myretreatnest.com:443",
            "myretreatnest.com"
        ));
    }
}
