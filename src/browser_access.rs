//! Browser fallback only. A native HTTP challenge covers API calls, reader
//! frames, artwork and static assets without putting a key in a URL or cookie.
//! The desktop's separate private pipe and legacy exporter never use this layer.
use anyhow::Result;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::io::{self, Write};

const ALPHABET: &[u8; 32] = b"23456789abcdefghijkmnpqrstuvwxyz";
const WINDOW: &str = if cfg!(windows) {
    "command window"
} else {
    "terminal"
};
const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "Linux" };

/// Refuse a regular file as the password destination. Isolated tests use
/// dedicated child output pipes. Never include the code in diagnostics.
pub fn check_output() -> Result<()> {
    #[cfg(windows)]
    {
        use std::{io::IsTerminal, os::windows::io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};
        let out = io::stdout();
        // SAFETY: stdout owns the borrowed handle for the duration of the call.
        anyhow::ensure!(
            out.is_terminal() || unsafe { GetFileType(out.as_raw_handle()) } == FILE_TYPE_PIPE,
            "Open Vault from its command window without redirecting output to a file."
        );
    }
    #[cfg(not(windows))]
    {
        use rustix::fs::{FileType, fstat};
        use std::io::IsTerminal;
        let out = io::stdout();
        anyhow::ensure!(
            out.is_terminal() || FileType::from_raw_mode(fstat(&out)?.st_mode).is_fifo(),
            "Open Vault from a terminal without redirecting output to a file."
        );
    }
    Ok(())
}

#[derive(Clone)]
struct Access {
    origin: String,
    digest: [u8; 32],
    challenge: HeaderValue,
}

impl Access {
    fn new(origin: &str, code: &str) -> Self {
        let encoded = STANDARD.encode(format!("vault:{code}"));
        let realm = hex::encode(rand::random::<[u8; 8]>());
        Self {
            origin: origin.to_owned(),
            digest: Sha256::digest(format!("Basic {encoded}")).into(),
            challenge: HeaderValue::from_str(&format!(
                "Basic realm=\"OffNet Vault {realm} - user vault - password in {WINDOW}\""
            ))
            .expect("ASCII realm"),
        }
    }

    fn wrap(self, app: Router) -> Router {
        app.layer(middleware::from_fn_with_state(self, authorize))
    }
}

pub fn wrap(app: Router, origin: &str) -> Result<Router> {
    // 16 symbols from a 32-character alphabet, regenerated on every launch.
    let code: String = rand::random::<[u8; 16]>()
        .into_iter()
        .map(|b| ALPHABET[usize::from(b & 31)] as char)
        .collect();
    let access = Access::new(origin, &code);
    let mut out = io::stdout().lock();
    writeln!(out, "OffNet Vault - browser edition - {origin}")?;
    writeln!(
        out,
        "Closing a browser tab leaves Vault running. Use Stop server when finished."
    )?;
    writeln!(
        out,
        "Only enter these details in the browser prompt for the exact address above."
    )?;
    writeln!(
        out,
        "Do not save or share this password. It changes every time the server starts."
    )?;
    writeln!(out, "Username: vault")?;
    writeln!(out, "Browser password: {code}")?;
    out.flush()?;
    Ok(access.wrap(app))
}

async fn authorize(State(access): State<Access>, mut request: Request, next: Next) -> Response {
    let h = request.headers();
    let host = access.origin.strip_prefix("http://").expect("local HTTP");
    if h.get(header::HOST).is_none_or(|v| v != host)
        || h.get_all(header::HOST).iter().count() != 1
        || h.get_all(header::ORIGIN)
            .iter()
            .any(|v| v != access.origin.as_str())
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    let path = request.uri().path();
    let get = request.method() == Method::GET;
    let guide = get && path == "/guide" && request.uri().query().is_none();
    let mut credentials = h.get_all(header::AUTHORIZATION).iter();
    let approved = credentials.next().is_some_and(|v| {
        let digest: [u8; 32] = Sha256::digest(v.as_bytes()).into();
        digest == access.digest
    }) && credentials.next().is_none();

    if !guide && !approved {
        // Only challenge a user opening Vault or a bookmarked article. A stale
        // background poll must never cause a new prompt or load private data.
        let prompt = get
            && (path == "/" || path.starts_with("/book/"))
            && h.get("sec-fetch-dest").is_none_or(|v| v == "document")
            && h.get("sec-fetch-site")
                .is_none_or(|v| v == "none" || v == "same-origin");
        let mut response = if prompt {
            let mut reply = (StatusCode::UNAUTHORIZED,
                format!("OffNet Vault is locked. Reload this page. Enter username vault and the temporary password from the matching Vault {WINDOW}. Do not enter your {SYSTEM} password.")).into_response();
            reply
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, access.challenge);
            reply
        } else {
            StatusCode::FORBIDDEN.into_response()
        };
        let headers = response.headers_mut();
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
        );
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        return response;
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, routing::any};
    use tower::ServiceExt;

    const ORIGIN: &str = "http://127.0.0.1:8747";
    fn fixture() -> Router {
        Access::new(ORIGIN, "fictional").wrap(Router::new().fallback(any(
            |req: Request| async move {
                assert!(!req.headers().contains_key(header::AUTHORIZATION));
                StatusCode::OK
            },
        )))
    }

    #[tokio::test]
    async fn only_direct_navigation_prompts_and_only_the_exact_guide_is_public() {
        for (method, path, dest, status) in [
            ("GET", "/", "document", 401),
            ("GET", "/book/wiki/A/sample", "document", 401),
            ("GET", "/book/wiki/A/sample", "iframe", 403),
            ("GET", "/", "iframe", 403),
            ("GET", "/guide", "document", 200),
            ("GET", "/guide?extra", "document", 403),
            ("HEAD", "/api/catalog", "empty", 403),
            ("POST", "/guide", "empty", 403),
            ("GET", "/api/covers/test", "image", 403),
            ("GET", "/api/setup", "empty", 403),
        ] {
            let request = axum::http::Request::builder()
                .method(method)
                .uri(path)
                .header("Host", "127.0.0.1:8747")
                .header("sec-fetch-dest", dest)
                .body(Body::empty())
                .unwrap();
            let response = fixture().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status);
            assert_eq!(
                response.headers().contains_key(header::WWW_AUTHENTICATE),
                status == 401
            );
        }
    }

    #[tokio::test]
    async fn requires_one_credential_for_the_correct_origin() {
        let auth = format!("Basic {}", STANDARD.encode("vault:fictional"));
        for (host, origin, count, expected) in [
            ("127.0.0.1:8747", ORIGIN, 1, 200),
            ("127.0.0.1:8747", ORIGIN, 2, 403),
            ("127.0.0.1:8748", ORIGIN, 1, 403),
            ("127.0.0.1:8747", "http://127.0.0.1:8748", 1, 403),
        ] {
            let mut req = axum::http::Request::builder()
                .uri("/api/setup")
                .header("Host", host)
                .header("Origin", origin);
            for _ in 0..count {
                req = req.header(header::AUTHORIZATION, &auth);
            }
            let reply = fixture()
                .oneshot(req.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(reply.status(), expected);
        }
    }
}
