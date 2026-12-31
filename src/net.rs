use crate::{
    catalog::{Asset, PIECE, PIECES, Pieces},
    runtime::Shared,
};
use anyhow::{Context, Result, bail, ensure};
use rayon::prelude::*;
use reqwest::{Client, ClientBuilder, Response, Url, header, redirect::Policy};
use sha1::{Digest, Sha1};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};

// Keep an HTTP response separate from local I/O, validation and policy errors.
// A source error must never make a disk failure look safe to skip.
#[derive(Debug)]
struct ResponseError {
    host: String,
    status: reqwest::StatusCode,
}
impl std::fmt::Display for ResponseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} responded with {}", self.host, self.status)
    }
}
impl std::error::Error for ResponseError {}
pub fn source_code(e: &anyhow::Error) -> Option<u16> {
    e.downcast_ref::<ResponseError>().map(|x| x.status.as_u16())
}
// Only a typed transport timeout may move past a file after retries.
// Local disk timeouts, TLS, policy failures and integrity errors stay fatal.
pub fn network_timeout(e: &anyhow::Error) -> bool {
    e.is::<tokio::time::error::Elapsed>()
        || e.downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_timeout)
        || matches!(source_code(e), Some(408 | 504))
}
pub fn isolated_source(e: &anyhow::Error) -> bool {
    matches!(
        source_code(e),
        Some(401 | 403 | 404 | 410 | 451 | 500..=599)
    )
}
pub fn terminal_response(e: &anyhow::Error) -> bool {
    matches!(source_code(e), Some(401 | 403 | 404 | 410 | 429 | 451))
}
fn permitted(u: &Url) -> bool {
    let Some(host) = u.host_str() else {
        return false;
    };
    u.scheme() == "https"
        && u.port_or_known_default() == Some(443)
        && u.username().is_empty()
        && u.password().is_none()
        && (matches!(
            host,
            "huggingface.co"
                | "github.com"
                | "www.python.org"
                | "download.kiwix.org"
                | "cdn-lfs.hf.co"
                | "api.github.com"
                | "wi.mirror.driftle.ss"
                | "ny.mirror.driftle.ss"
                | "ftp.nluug.nl"
                | "mirror.download.kiwix.org"
                | "mirror-sites-in.mblibrary.info"
                | "dumps.wikimedia.org"
                | "ftpmirror.your.org"
        ) || host.ends_with(".huggingface.co")
            || host.ends_with(".hf.co")
            || host.ends_with(".githubusercontent.com"))
}
fn settings() -> ClientBuilder {
    Client::builder()
        .https_only(true)
        .user_agent("OffNetVault/2.0")
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .pool_idle_timeout(Duration::from_secs(25))
}
pub fn client() -> Result<Client> {
    Ok(settings().build()?)
}
pub async fn controlled<T>(
    s: &Shared,
    epoch: u64,
    discovery: bool,
    work: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    tokio::pin!(work);
    loop {
        ensure!(
            s.online.load(SeqCst) >= (if discovery { 2 } else { 1 })
                && s.epochs.load(SeqCst) == epoch
                && (discovery || !s.pause.load(SeqCst)),
            "Network operation stopped"
        );
        if !discovery {
            crate::downloads::check_item(&s.job.lock().unwrap())?;
            s.check_window()?;
        }
        tokio::select! {out=&mut work=>return out,_=sleep(Duration::from_millis(150))=>{}}
    }
}
pub async fn get(s: &Shared, src: &str, range: Option<(u64, u64)>) -> Result<Response> {
    get_checked(s, src, range, true).await
}
pub(crate) async fn github_metadata(s: &Shared, src: &str) -> Result<Response> {
    ensure!(
        src.starts_with("https://api.github.com/repos/"),
        "Expected GitHub metadata."
    );
    get_checked(s, src, None, false).await
}
async fn get_checked(
    s: &Shared,
    src: &str,
    range: Option<(u64, u64)>,
    follow: bool,
) -> Result<Response> {
    ensure!(
        !s.at_limit()?,
        "Daily response limit reached. Wait for local midnight or change Network settings."
    );
    let mut url = Url::parse(src)?;
    for _ in 0..7 {
        ensure!(
            permitted(&url),
            "Download redirected to an unapproved destination"
        );
        let target = url.clone();
        #[cfg(test)]
        let target = if let Some(port) = s.fixture_port {
            ensure!(
                url.path().starts_with("/fixture/")
                    || url.path().starts_with("/repos/fixture/")
                    || (!follow
                        && url.host_str() == Some("api.github.com")
                        && (url.path() == "/repos/LostRuins/koboldcpp"
                            || url.path().starts_with("/repos/LostRuins/koboldcpp/")))
                    || url.path().starts_with("/api/models/fixture/")
            );
            let mut local = Url::parse(&format!("http://127.0.0.1:{port}{}", url.path()))?;
            local.set_query(url.query());
            local
        } else {
            target
        };
        let mut req = s
            .client
            .get(target)
            .header(header::ACCEPT_ENCODING, "identity");
        if let Some((a, b)) = range {
            req = req.header(header::RANGE, format!("bytes={a}-{}", b - 1));
        }
        let r = timeout(Duration::from_secs(25), req.send())
            .await?
            .map_err(|e| e.without_url())?;
        if r.status().is_redirection() {
            ensure!(
                follow,
                "The provider redirected this request. The original was kept."
            );
            url = url.join(
                r.headers()
                    .get(header::LOCATION)
                    .context("Redirect missing destination")?
                    .to_str()?,
            )?;
            continue;
        }
        if !r.status().is_success() {
            return Err(ResponseError {
                host: url.host_str().unwrap_or_default().into(),
                status: r.status(),
            }
            .into());
        }
        ensure!(
            r.headers()
                .get(header::CONTENT_ENCODING)
                .is_none_or(|h| h == "identity"),
            "Unexpected encoding"
        );
        return Ok(r);
    }
    bail!("Redirect limit reached")
}
pub async fn budget(s: &Shared, n: usize) -> Result<()> {
    s.account(n)?;
    let cap = s.cap.load(SeqCst);
    if cap > 0 {
        let until = {
            let mut next = s.throttle.lock().unwrap();
            *next = (*next).max(Instant::now()) + Duration::from_secs_f64(n as f64 / cap as f64);
            *next
        };
        tokio::time::sleep_until(until.into()).await
    }
    Ok(())
}
pub fn validate(
    status: u16,
    cr: Option<&str>,
    len: Option<u64>,
    a: u64,
    b: u64,
    size: u64,
) -> Result<()> {
    ensure!(a < b && b <= size);
    if status == 206 {
        ensure!(
            cr == Some(format!("bytes {a}-{}/{size}", b - 1).as_str()),
            "Wrong byte range. Saved bytes preserved."
        );
    } else {
        ensure!(
            status == 200 && a == 0 && b == size,
            "Source ignored resume request. Saved bytes preserved."
        );
    }
    ensure!(len.is_none_or(|n| n == b - a), "Unexpected response length");
    Ok(())
}
pub fn check(r: &Response, a: u64, b: u64, size: u64) -> Result<()> {
    validate(
        r.status().as_u16(),
        r.headers()
            .get(header::CONTENT_RANGE)
            .and_then(|h| h.to_str().ok()),
        r.content_length(),
        a,
        b,
        size,
    )
}
pub async fn bytes(s: &Shared, mut r: Response, max: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    while let Some(b) = timeout(Duration::from_secs(35), r.chunk())
        .await?
        .map_err(|e| e.without_url())?
    {
        ensure!(buf.len() + b.len() <= max, "Oversized response");
        budget(s, b.len()).await?;
        buf.extend_from_slice(&b)
    }
    Ok(buf)
}
pub fn blocks(m: &Pieces, start: u64, data: &[u8]) -> Result<()> {
    ensure!(start.is_multiple_of(PIECE));
    let table = PIECES;
    #[cfg(test)]
    let table = m.fixture.as_deref().unwrap_or(table);
    data.par_chunks(PIECE as usize)
        .enumerate()
        .try_for_each(|(i, b)| {
            let piece = start / PIECE + i as u64;
            let off = m.offset + 20 * piece as usize;
            ensure!(
                off + 20 <= m.offset + m.length && Sha1::digest(b)[..] == table[off..off + 20],
                "Kiwix block mismatch at byte {}",
                piece * PIECE
            );
            Ok(())
        })
}
pub async fn segment(
    s: &Shared,
    f: &Asset,
    m: &Pieces,
    url: &str,
    a: u64,
    b: u64,
    tail: &[u8],
) -> Result<Vec<u8>> {
    let r = get(s, url, Some((a, b))).await?;
    check(&r, a, b, f.size)?;
    let buf = bytes(s, r, (b - a) as usize).await?;
    ensure!(buf.len() as u64 == b - a, "Short block from mirror");
    if tail.is_empty() {
        s.pool().install(|| blocks(m, a, &buf))?
    } else {
        let all = [tail, buf.as_slice()].concat();
        s.pool()
            .install(|| blocks(m, a - tail.len() as u64, &all))?
    }
    Ok(buf)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range_policy() {
        assert!(validate(200, None, None, 1, 8, 8).is_err());
        assert!(validate(206, Some("bytes 2-7/8"), None, 1, 8, 8).is_err());
        assert!(validate(206, Some("bytes 1-7/8"), Some(8), 1, 8, 8).is_err());
        assert!(validate(206, Some("bytes 1-7/8"), Some(7), 1, 8, 8).is_ok());
        assert!(validate(200, None, Some(8), 0, 8, 8).is_ok())
    }
    #[test]
    fn approved_hosts() {
        for u in [
            "https://github.com.attacker.invalid",
            "http://github.com",
            "https://127.0.0.1/",
            "https://user@github.com/",
        ] {
            assert!(!permitted(&Url::parse(u).unwrap()))
        }
    }
    // Asks a server on this PC as if it were a real source, and prints the answer.
    #[tokio::test]
    #[ignore = "Started by tests/secure_links.py, which has the servers"]
    async fn secure_link() -> Result<()> {
        let port = std::env::var("OFFNET_VAULT_TEST_PORT")?.parse()?;
        let client = settings()
            .resolve("huggingface.co", ([127, 0, 0, 1], port).into())
            .build()?;
        match client.get("https://huggingface.co/file").send().await {
            Ok(r) => println!("ANSWER {}", r.text().await?),
            Err(e) => println!("REFUSED {:#}", anyhow::Error::from(e.without_url())),
        }
        Ok(())
    }
}
