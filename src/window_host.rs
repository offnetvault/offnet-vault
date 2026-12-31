//! Private pipe shared with the desktop process. No HTTP control routes.
//! EOF (including loss of the parent) asks the normal shutdown path to pause
//! work, stop the managed model and flush records before closing the database.
use crate::runtime::Shared;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{self, BufRead, Write},
    sync::atomic::Ordering::SeqCst,
};

/// The launcher supplies a new random value through the private input pipe.
/// Read a fixed length before opening a profile. Never log input or reflect
/// this value in the readiness line, JavaScript, cookies or URLs.
///
/// WebView2 on Windows adds the key to every request of its page. WebKitGTK on
/// Linux cannot do that, but it can answer a sign-in question. So Linux also
/// accepts the key as a password. WebKit keeps it in memory for this address.
#[derive(Clone)]
pub struct WindowKey {
    header: HeaderValue,
    password: Option<HeaderValue>,
}
impl WindowKey {
    pub fn read(mut pipe: impl io::Read) -> io::Result<Self> {
        let mut frame = [0u8; 72];
        pipe.read_exact(&mut frame)?;
        let key = &frame[7..71];
        if !frame.starts_with(b"WINDOW ")
            || frame[71] != b'\n'
            || !key.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid desktop handshake",
            ));
        }
        let mut header = HeaderValue::from_bytes(key).expect("ASCII hexadecimal");
        header.set_sensitive(true);
        let encoded = STANDARD.encode([b"vault:", key].concat());
        let mut password =
            HeaderValue::from_str(&format!("Basic {encoded}")).expect("ASCII password");
        password.set_sensitive(true);
        Ok(Self {
            header,
            password: cfg!(not(windows)).then_some(password),
        })
    }

    /// Exactly one key, and the right one.
    fn matches(&self, headers: &header::HeaderMap) -> bool {
        let mut values = headers.get_all(NAME).iter();
        match (values.next(), values.next(), &self.password) {
            (Some(value), None, _) => value == self.header,
            (None, None, Some(password)) => {
                let mut values = headers.get_all(header::AUTHORIZATION).iter();
                values.next() == Some(password) && values.next().is_none()
            }
            _ => false,
        }
    }

    pub fn protect(self, app: Router) -> Router {
        app.layer(middleware::from_fn_with_state(self, authorize))
    }
}

const NAME: &str = "x-vault-window";

async fn authorize(State(key): State<WindowKey>, mut request: Request, next: Next) -> Response {
    // The desktop opens this fixed, plain-text guide in a separate browser.
    // Only the exact GET is public. The inner Host/Origin guard, CSP and
    // separate POST token still apply to the regular router.
    let guide = request.method() == Method::GET
        && request.uri().path() == "/guide"
        && request.uri().query().is_none();
    let headers = request.headers();
    if !guide && !key.matches(headers) {
        // Ask only a caller that has not tried yet. A wrong key gets no hint.
        if key.password.is_some()
            && !headers.contains_key(NAME)
            && !headers.contains_key(header::AUTHORIZATION)
        {
            const QUESTION: HeaderValue = HeaderValue::from_static("Basic realm=\"OffNet Vault\"");
            let mut reply = StatusCode::UNAUTHORIZED.into_response();
            let headers = reply.headers_mut();
            headers.insert(header::WWW_AUTHENTICATE, QUESTION);
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            return reply;
        }
        return StatusCode::FORBIDDEN.into_response();
    }
    request.headers_mut().remove(NAME);
    request.headers_mut().remove(header::AUTHORIZATION);
    next.run(request).await
}

fn reply(message: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{message}")?;
    out.flush()
}

static CONNECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn connected() -> bool {
    CONNECTED.load(SeqCst)
}
// Desktop Library guide requests use the same pending-save and busy checks
// as the title bar. Only the host can send CLOSE over its private pipe.
pub fn request_close() -> io::Result<()> {
    reply("VAULT_REQUEST_CLOSE")
}

pub fn finished(s: &Shared, seq: i64, verify: bool, error: bool) {
    if connected()
        && let Some(line) = crate::notifications::signal(s, seq, verify, error)
    {
        let _ = reply(&line);
    }
}
fn run(session: &crate::setup::Session) -> io::Result<()> {
    CONNECTED.store(true, SeqCst);
    reply(&format!(
        "VAULT_READY {} {}",
        env!("CARGO_PKG_VERSION"),
        session.origin
    ))?;
    for input in io::stdin().lock().lines() {
        match input?.as_str() {
            "CLOSE" => {
                let mut closing = session.closing.lock().unwrap();
                let Some((s, _)) = session.active.get() else {
                    *closing = true;
                    reply("VAULT_CLOSING")?;
                    return Ok(());
                };
                let _guard = s.gate.lock().unwrap();
                if s.job.lock().unwrap().active
                    || s.diagnosing.load(SeqCst)
                    || s.launcher.snapshot()["active"] == true
                {
                    reply("VAULT_BUSY")?;
                } else {
                    *closing = true;
                    s.online.store(0, SeqCst);
                    s.pause.store(true, SeqCst);
                    reply("VAULT_CLOSING")?;
                    return Ok(());
                }
            }
            _ => reply("VAULT_UNKNOWN")?,
        }
    }
    Ok(())
}

pub fn watch(s: std::sync::Arc<crate::setup::Session>) -> io::Result<()> {
    std::thread::Builder::new()
        .name("desktop-connection".into())
        .spawn(move || {
            let _ = run(&s);
            CONNECTED.store(false, SeqCst);
            s.exit.notify_one();
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::any;
    use tower::ServiceExt;

    #[test]
    fn requires_complete_window_message() {
        let frame = format!("WINDOW {}\n", "0a".repeat(32));
        assert!(WindowKey::read(frame.as_bytes()).is_ok());
        assert!(WindowKey::read(&frame.as_bytes()[..71]).is_err());
        for bad in [
            frame.replace("WINDOW", "SECRET"),
            frame.replace('0', "z"),
            frame.replace('\n', " "),
        ] {
            assert!(WindowKey::read(bad.as_bytes()).is_err());
        }
    }

    #[tokio::test]
    async fn authenticates_before_routing_and_removes_header() {
        let secret = "ba".repeat(32);
        let key = WindowKey::read(format!("WINDOW {secret}\n").as_bytes()).unwrap();
        let app = key.protect(Router::new().fallback(any(|req: Request| async move {
            assert!(!req.headers().contains_key(NAME));
            assert!(!req.headers().contains_key(header::AUTHORIZATION));
            StatusCode::OK
        })));
        // Without any key, Linux asks its window for the password.
        let missing = if cfg!(windows) { 403 } else { 401 };
        for (method, route, copies, expected) in [
            ("GET", "/", 0, missing),
            ("GET", "/api/setup", 1, 200),
            ("GET", "/book/abc", 2, 403),
            ("POST", "/api/action", 1, 200),
            ("GET", "/guide", 0, 200),
            ("GET", "/guide?x", 0, missing),
            ("POST", "/guide", 0, missing),
            ("HEAD", "/api/catalog", 0, missing),
        ] {
            let mut builder = axum::http::Request::builder().method(method).uri(route);
            for _ in 0..copies {
                builder = builder.header(NAME, &secret);
            }
            let response = app
                .clone()
                .oneshot(builder.body(axum::body::Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            assert_eq!(
                response.headers().contains_key(header::WWW_AUTHENTICATE),
                expected == 401
            );
        }
    }

    #[tokio::test]
    async fn password_works_only_on_linux_and_only_alone() {
        let secret = "ba".repeat(32);
        let key = WindowKey::read(format!("WINDOW {secret}\n").as_bytes()).unwrap();
        let app = key.protect(Router::new().fallback(any(|| async { StatusCode::OK })));
        let password = |user: &str, key: &str| {
            let encoded = STANDARD.encode(format!("{user}:{key}"));
            (header::AUTHORIZATION, format!("Basic {encoded}"))
        };
        let right = password("vault", &secret);
        let own = (header::HeaderName::from_static(NAME), secret.clone());
        let works = if cfg!(windows) { 403 } else { 200 };
        for (keys, expected) in [
            (vec![right.clone()], works),
            (vec![right.clone(), right.clone()], 403),
            (vec![password("vault", &"ab".repeat(32))], 403),
            (vec![password("other", &secret)], 403),
            (vec![(header::AUTHORIZATION, secret.clone())], 403),
            // The page can never replace the key of the Windows window.
            (vec![own.clone(), password("other", "x")], 200),
            (vec![(own.0, "ab".repeat(32)), right], 403),
        ] {
            let mut builder = axum::http::Request::builder().uri("/api/catalog");
            for (name, value) in keys {
                builder = builder.header(name, value);
            }
            let request = builder.body(axum::body::Body::empty()).unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), expected);
            assert!(!response.headers().contains_key(header::WWW_AUTHENTICATE));
        }
    }
}
