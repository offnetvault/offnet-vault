//! Browser fallback only. A public per-run marker keeps an old tab from
//! polling a new library on a reused port. It is not an authentication key.
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};

const MARKER: &str = "x-vault-session";

pub fn wrap(app: Router) -> Router {
    let id = HeaderValue::from_str(&hex::encode(rand::random::<[u8; 16]>())).unwrap();
    app.layer(middleware::from_fn_with_state(id, check))
}

async fn check(State(id): State<HeaderValue>, request: Request, next: Next) -> Response {
    // Normal links, the guide, and reader navigation remain unchanged.
    if !request.uri().path().starts_with("/api/") {
        return next.run(request).await;
    }
    let headers = request.headers();
    // Some browser subresource GETs carry Fetch Metadata but no Origin.
    // A second port on this PC can be same-site without being same-origin.
    if headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|v| v != "same-origin" && v != "none")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if headers.get_all(MARKER).iter().any(|value| value != id) {
        // Do not send any new session data to the old tab.
        let mut response = StatusCode::CONFLICT.into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return response;
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(MARKER, id);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    fn app() -> Router {
        wrap(
            Router::new()
                .route("/api/status", get(|| async { "sample" }))
                .route("/guide", get(|| async { "guide" })),
        )
    }

    #[tokio::test]
    async fn previous_tab_gets_no_new_data() {
        let original = app();
        let request = || axum::http::Request::builder().uri("/api/status");
        let first = original
            .clone()
            .oneshot(request().body(Body::empty()).unwrap())
            .await
            .unwrap();
        let id = first.headers()[MARKER].clone();
        let follow = || request().header(MARKER, &id).body(Body::empty()).unwrap();
        let same = original.oneshot(follow()).await.unwrap();
        assert_eq!(same.status(), StatusCode::OK);
        assert_eq!(same.headers()[MARKER], id);
        let other = app().oneshot(follow()).await.unwrap();
        assert_eq!(other.status(), StatusCode::CONFLICT);
        assert!(!other.headers().contains_key(MARKER));
        assert!(
            axum::body::to_bytes(other.into_body(), 16)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn browser_metadata_is_checked_only_on_api_requests() {
        for (path, site, expected) in [
            ("/api/status", "same-origin", 200),
            ("/api/status", "none", 200),
            ("/api/status", "same-site", 403),
            ("/api/status", "cross-site", 403),
            ("/guide", "cross-site", 200),
        ] {
            let request = axum::http::Request::builder()
                .uri(path)
                .header("sec-fetch-site", site)
                .body(Body::empty())
                .unwrap();
            assert_eq!(app().oneshot(request).await.unwrap().status(), expected);
        }
    }
}
