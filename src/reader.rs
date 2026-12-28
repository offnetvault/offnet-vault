use super::catalog::{Asset, Item};
use anyhow::{Result, bail, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
    sync::{LazyLock, Mutex},
};
#[derive(Default)]
pub struct Document {
    pub(crate) count: usize,
    title: bool,
    full: bool,
    pub(crate) hits: Vec<[String; 2]>,
    pub redirect: String,
    pub mime: String,
    pub data: Vec<u8>,
}
#[cfg(has_zim)]
unsafe extern "C" {
    fn vault_read(
        file: *const c_char,
        path: *const c_char,
        op: i32,
        ctx: *mut c_void,
        emit: extern "C" fn(*mut c_void, i32, *const c_char, *const c_char, usize),
    ) -> i32;
}
#[cfg(has_zim)]
extern "C" fn emit(ctx: *mut c_void, tag: i32, a: *const c_char, b: *const c_char, n: usize) {
    // Synchronous native callback. The producer owns a and b for this call only.
    let d = unsafe { &mut *ctx.cast::<Document>() };
    let text = unsafe { CStr::from_ptr(a) }.to_string_lossy();
    if tag == 0 {
        d.count = n;
        d.title = text == "1";
        d.full = unsafe { *b } == 49;
        return;
    }
    let buf = if n > 0 {
        unsafe { std::slice::from_raw_parts(b.cast::<u8>(), n) }
    } else {
        &[]
    };
    match tag {
        1 => d
            .hits
            .push([text.into_owned(), String::from_utf8_lossy(buf).into_owned()]),
        2 => d.redirect = String::from_utf8_lossy(buf).into_owned(),
        3 => {
            d.mime = text.into_owned();
            d.data = buf.to_vec()
        }
        _ => (),
    }
}
pub(crate) fn read(root: &Path, f: &Asset, path: &str, op: i32) -> Result<Document> {
    let (p, _) = f.paths(root)?;
    ensure!(
        p.metadata()?.len() == f.size && f.path.ends_with(".zim"),
        "Incomplete archive"
    );
    #[cfg(has_zim)]
    {
        static GUARD: Mutex<()> = Mutex::new(());
        let _guard = GUARD.lock().unwrap();
        let file = CString::new(p.to_string_lossy().as_bytes())?;
        let key = CString::new(path)?;
        let mut doc = Document::default();
        // FFI never retains the callback or its context.
        let status = unsafe {
            vault_read(
                file.as_ptr(),
                key.as_ptr(),
                op,
                (&mut doc as *mut Document).cast(),
                emit,
            )
        };
        if status == 2 {
            bail!("Use Kiwix for media larger than 64 MiB")
        }
        ensure!(
            status == 0,
            "Unavailable in this edition. Try a different title."
        );
        Ok(doc)
    }
    #[cfg(not(has_zim))]
    bail!("This build has no ZIM runtime")
}
pub fn search(root: &Path, x: &Item, term: &str, full: bool) -> Result<Value> {
    ensure!(x.kind == "read" && term.len() <= 512);
    let d = read(root, &x.files[0], term, if full { 2 } else { 1 })?;
    Ok(json!({"count":d.count,"title":d.title,"full":d.full,"results":d.hits}))
}
pub(crate) fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() < 4096
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.chars().any(char::is_control)
        && !p.split('/').any(|s| matches!(s, "." | ".."))
}
// The browser evaluates these paths after resolving relative resource URLs.
// Build a policy only for a single plain catalog ID, never arbitrary header text.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(crate) fn policy(origin: &str, route: &str) -> Option<String> {
    let (id, _) = route.strip_prefix("/book/")?.split_once('/')?;
    if !valid_id(id) {
        return None;
    }
    let scope = format!("{origin}/book/{id}/");
    Some(format!(
        "default-src 'none'; style-src 'unsafe-inline' {scope}; img-src {scope} data:; media-src {scope}; font-src {scope} data:; frame-src 'none'; base-uri 'none'; form-action 'none'; sandbox allow-same-origin; frame-ancestors 'self'"
    ))
}

pub fn article(root: &Path, x: &Item, path: &str) -> Result<Document> {
    ensure!(x.kind == "read" && (path.is_empty() || safe_path(path)));
    prepare(read(root, &x.files[0], path, 0)?, &x.id)
}

fn prepare(mut doc: Document, id: &str) -> Result<Document> {
    ensure!(valid_id(id));
    if !doc.redirect.is_empty() {
        ensure!(safe_path(&doc.redirect));
        return Ok(doc);
    }
    let mt = doc
        .mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    ensure!(
        matches!(
            mt.as_str(),
            "text/html"
                | "text/plain"
                | "text/css"
                | "application/font-woff"
                | "application/x-font-ttf"
        ) || ["image/", "audio/", "video/", "font/"]
            .iter()
            .any(|m| mt.starts_with(m)),
        "Unsupported format"
    );
    if mt == "text/html" {
        static DROP: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)<base\b[^>]*>|<meta\b[^>]*http-equiv\s*=\s*["']?refresh[^>]*>"#)
                .unwrap()
        });
        static ROOT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)(\s(?:href|src|poster)\s*=\s*['"])/([^/])"#).unwrap()
        });
        static OUT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?i)(\s(?:href|src|poster)\s*=\s*['"])\s*(?:[a-z]+:|//)[^'"]*"#).unwrap()
        });
        let h = String::from_utf8_lossy(&doc.data);
        let h = DROP.replace_all(&h, "");
        let h = OUT.replace_all(&h, "$1#");
        let h = ROOT.replace_all(&h, format!("$1/book/{id}/$2"));
        doc.data = h.as_bytes().to_vec();
    }
    doc.mime = if mt.starts_with("text/") {
        format!("{mt}; charset=utf-8")
    } else {
        mt
    };
    Ok(doc)
}
#[test]
#[ignore = "requires the real offline drive"]
fn local_read() -> Result<()> {
    let c = super::catalog::Catalog::open()?;
    let root = Path::new("X:/OfflineVault");
    let x = c.item("devdocs-6")?;
    let result = search(root, x, "tuple", true)?;
    println!("{}", result["results"][0]);
    let path = result["results"][0][1].as_str().unwrap();
    let doc = article(root, x, path)?;
    assert!(doc.data.len() > 100);
    let result = search(root, x, "tuple", false)?;
    assert!(result["results"].is_array());
    Ok(())
}

// Local reading positions are UI data only. They never supply a disk path,
// a remote address, an import field or authority to open a program.
pub(crate) fn validate_recent(catalog: &crate::catalog::Catalog, value: &Value) -> Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct History {
        #[serde(rename = "paused")]
        _paused: bool,
        rows: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Row {
        id: String,
        at: u64,
        article: Option<Article>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Article {
        path: String,
        title: String,
        position: u32,
    }
    let history: History = serde_json::from_value(value.clone())?;
    ensure!(history.rows.len() <= 24);
    let mut ids = std::collections::HashSet::new();
    for row in &history.rows {
        ensure!(ids.insert(&row.id) && (1..=8_640_000_000_000_000).contains(&row.at));
        if let Some(article) = &row.article {
            ensure!(catalog.item(&row.id)?.kind == "read");
            ensure!(article.position <= 10000 && article.title.chars().count() <= 160);
            ensure!(safe_path(&article.path));
        } else if catalog.item(&row.id).is_err() {
            let Some(id) = row.id.strip_prefix("extra-") else {
                bail!("Unknown library item")
            };
            ensure!(
                id.len() == 24
                    && id
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_for_one_book_only() -> Result<()> {
        let origin = "http://127.0.0.1:1234";
        let catalog = crate::catalog::Catalog::open()?;
        for item in catalog.items.iter().filter(|i| i.kind == "read") {
            let prefix = format!("/book/{}/", item.id);
            let csp = policy(origin, &prefix).expect("catalog book");
            assert_eq!(csp.matches(&format!("{origin}{prefix}")).count(), 4);
            assert!(csp.contains("frame-src 'none'") && csp.contains("sandbox allow-same-origin"));
            assert!(!csp.contains("allow-scripts"));
        }
        for path in [
            "/book//x",
            "/book/../x",
            "/book/wiki;x/x",
            "/book/a%2fb/x",
            "/book/wiki",
        ] {
            assert!(policy(origin, path).is_none());
        }
        Ok(())
    }

    #[test]
    fn articles_and_citations_share_paths() -> Result<()> {
        let target = "A/One chapter/日本語 #1";
        assert!(safe_path(target));
        let redirect = |path: &str| {
            prepare(
                Document {
                    redirect: path.to_owned(),
                    ..Default::default()
                },
                "devdocs-6",
            )
        };
        assert_eq!(redirect(target)?.redirect, target);
        for path in [
            "/A",
            "../outside",
            "A/./B",
            "A/../B",
            "A\\B",
            "A\nB",
            &"a".repeat(4096),
        ] {
            assert!(!safe_path(path));
            assert!(redirect(path).is_err());
        }
        let page = prepare(
            Document {
                mime: "text/html; charset=UTF-8".into(),
                data: br#"<base href="/"><a href="/A/Page">Next</a><img src="/I/icon.png">"#
                    .to_vec(),
                ..Default::default()
            },
            "devdocs-6",
        )?;
        assert_eq!(
            page.data,
            br#"<a href="/book/devdocs-6/A/Page">Next</a><img src="/book/devdocs-6/I/icon.png">"#
        );
        Ok(())
    }
}
