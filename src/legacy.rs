//! Explicit browser-only handoff on the old library's origin.
use anyhow::{Context, Result};
use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{net::Ipv4Addr, time::Duration};

async fn protect(req: Request, next: Next) -> Response {
    if req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        != Some("127.0.0.1:8746")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    let h = response.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self'; style-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'".parse().unwrap());
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    response
}
pub async fn export() -> Result<()> {
    let listener=tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST,8746)).await
        .context("Cannot use port 8746. If the old library is running, wait for downloads to finish and close it before exporting.")?;
    let app = Router::new()
        .route(
            "/export",
            get(|| async {
                super::content(
                    include_str!("../frontend/export.html"),
                    "text/html; charset=utf-8",
                )
            }),
        )
        .route(
            "/export.js",
            get(|| async {
                super::content(
                    include_str!("../frontend/export.js"),
                    "text/javascript; charset=utf-8",
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async { super::content(include_str!("../frontend/style.css"), "text/css") }),
        )
        .layer(middleware::from_fn(protect));
    let url = "http://127.0.0.1:8746/export";
    println!(
        "Open {url} using your old browser profile within five minutes. Ctrl+C closes the exporter."
    );
    if let Ok(mut explorer) = crate::explorer() {
        let _ = explorer.arg(url).spawn();
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(tokio::time::sleep(Duration::from_secs(300)))
        .await?;
    Ok(())
}
