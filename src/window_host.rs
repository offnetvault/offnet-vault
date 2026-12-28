//! Private pipe shared with the desktop process. No HTTP control routes.
//! EOF (including loss of the parent) asks the normal shutdown path to pause
//! work, stop the managed model and flush records before closing the database.
use crate::runtime::Shared;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use std::{
    io::{self, BufRead, Write},
    sync::atomic::Ordering::SeqCst,
};

/// The launcher supplies a new random value through the private input pipe.
/// Read a fixed length before opening a profile. Never log input or reflect
/// this value in the readiness line, JavaScript, cookies or URLs.
#[derive(Clone)]
pub struct WindowKey(HeaderValue);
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
        Ok(Self(header))
    }

    pub fn protect(self, app: Router) -> Router {
        app.layer(middleware::from_fn_with_state(self, authorize))
    }
}

async fn authorize(State(key): State<WindowKey>, mut request: Request, next: Next) -> Response {
    // The Windows shell opens this fixed, plain-text guide in a separate
    // browser. Only the exact GET is public. The inner Host/Origin guard,
    // CSP and separate POST token still apply to the regular router.
    let guide = request.method() == Method::GET
        && request.uri().path() == "/guide"
        && request.uri().query().is_none();
    let mut values = request.headers().get_all("x-vault-window").iter();
    if !guide && (values.next() != Some(&key.0) || values.next().is_some()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    request.headers_mut().remove("x-vault-window");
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
            assert!(!req.headers().contains_key("x-vault-window"));
            StatusCode::OK
        })));
        for (method, route, copies, ok) in [
            ("GET", "/", 0, false),
            ("GET", "/api/setup", 1, true),
            ("GET", "/book/abc", 2, false),
            ("POST", "/api/action", 1, true),
            ("GET", "/guide", 0, true),
            ("GET", "/guide?x", 0, false),
            ("POST", "/guide", 0, false),
            ("HEAD", "/api/catalog", 0, false),
        ] {
            let mut builder = axum::http::Request::builder().method(method).uri(route);
            for _ in 0..copies {
                builder = builder.header("x-vault-window", &secret);
            }
            let response = app
                .clone()
                .oneshot(builder.body(axum::body::Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                if ok {
                    StatusCode::OK
                } else {
                    StatusCode::FORBIDDEN
                }
            );
        }
    }
}
