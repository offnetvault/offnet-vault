//! Hash an explicitly selected file in a bounded stream from the local UI.
//! No filesystem path, persistence, import, model parsing or network client.
use anyhow::{Context, Result, ensure};
use axum::{extract::Request, http::header};
use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::sync::Semaphore;

// One reader per service. Never buffer an entire multi-gigabyte model.
static READER: Semaphore = Semaphore::const_new(1);
const MAX_BYTES: u64 = 512 * 1024 * 1024 * 1024;

pub(crate) async fn check(req: Request) -> super::Reply {
    super::result(hash(req).await)
}

async fn hash(req: Request) -> Result<Value> {
    let headers = req.headers();
    ensure!(
        headers
            .get("x-vault-file-check")
            .and_then(|v| v.to_str().ok())
            == Some("sha256")
            && headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                == Some("application/octet-stream")
            && !headers.contains_key(header::CONTENT_ENCODING)
            && req.uri().query().is_none(),
        "Confirm a local file check in AI Hub."
    );
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .context("Choose a file with a known size.")?;
    ensure!(
        (1..=MAX_BYTES).contains(&length),
        "Choose a nonempty file up to 512 GiB."
    );
    let _permit = READER
        .try_acquire()
        .context("Another local file check is active.")?;
    let mut stream = req.into_body().into_data_stream();
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    while let Some(frame) = tokio::time::timeout(Duration::from_secs(120), stream.next())
        .await
        .context("The file stopped responding.")?
    {
        let bytes = frame.context("File read interrupted.")?;
        received += bytes.len() as u64;
        ensure!(received <= length, "File size changed during the check.");
        hasher.update(&bytes);
    }
    ensure!(received == length, "File read was incomplete.");
    Ok(json!({"size":received,"sha256":hex::encode(hasher.finalize())}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    fn request(bytes: &'static str, len: u64) -> Request {
        Request::builder()
            .uri("/api/model-hash")
            .header(header::CONTENT_LENGTH, len)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header("x-vault-file-check", "sha256")
            .body(Body::from(bytes))
            .unwrap()
    }
    #[tokio::test]
    async fn file_stream_requires_exact_length_and_consent() {
        let valid = hash(request("abc", 3)).await.unwrap();
        assert_eq!(valid["size"], 3);
        assert_eq!(valid["sha256"], hex::encode(Sha256::digest(b"abc")));
        for n in [0, 2, 4, MAX_BYTES + 1] {
            assert!(hash(request("abc", n)).await.is_err());
        }
        let mut req = request("abc", 3);
        req.headers_mut().remove("x-vault-file-check");
        assert!(hash(req).await.is_err());
        let _lock = READER.try_acquire().unwrap();
        assert!(hash(request("abc", 3)).await.is_err());
    }
}
