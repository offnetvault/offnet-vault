//! An explicit, single-provider keyword lookup. Terms and results stay out of
//! the settings database. A release inspection is a separate reviewed action.
use crate::{discover, net, runtime::Shared};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{Url, header};
use serde_json::{Value, json};
use std::{
    sync::atomic::Ordering::SeqCst,
    time::{Duration, Instant},
};

const MAX_BYTES: usize = 6_000_000;
pub struct Permit {
    token: String,
    url: Url,
    source: String,
    epoch: u64,
    created: Instant,
}

fn endpoint(source: &str, term: &str) -> Result<Url> {
    ensure!(
        !term.trim().is_empty()
            && term.chars().count() <= 120
            && term
                .chars()
                .all(|c| c.is_alphanumeric() || " -_.,+#()/&'’".contains(c)),
        "Use a name or keywords up to 120 characters. Leave out links, paths and special instructions."
    );
    if matches!(source, "github" | "software") && discover::repo(term) {
        return Ok(Url::parse(&format!("https://api.github.com/repos/{term}"))?);
    }
    let mut url = Url::parse(match source {
        "models" | "gguf" => "https://huggingface.co/api/models",
        "github" | "software" => "https://api.github.com/search/repositories",
        "books" => "https://openlibrary.org/search.json",
        _ => bail!("Choose a supported provider."),
    })?;
    {
        let mut pairs = url.query_pairs_mut();
        match source {
            "models" | "gguf" => {
                // Vault saves GGUF files. Listings without one only add dead ends.
                if source == "gguf" {
                    pairs.append_pair("filter", "gguf");
                }
                pairs
                    .append_pair("search", term)
                    .append_pair("sort", "downloads")
                    .append_pair("direction", "-1")
                    .append_pair("limit", "30");
            }
            "books" => {
                pairs
                    .append_pair("q", term)
                    .append_pair("fields", "key,title,author_name,first_publish_year")
                    .append_pair("limit", "30");
            }
            _ => {
                let query = format!("{term} in:name,description archived:false fork:false");
                pairs.append_pair("q", &query).append_pair("per_page", "30");
            }
        }
    }
    Ok(url)
}
fn clean(s: &Value, n: usize) -> String {
    s.as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(n)
        .collect()
}
fn results(source: &str, response: &Value) -> Result<Value> {
    let rows = match source {
        "models" | "gguf" => response,
        "books" => &response["docs"],
        _ => &response["items"],
    }
    .as_array()
    .context("The provider returned unexpected results.")?;
    let mut items = vec![];
    let mut seen = std::collections::HashSet::new();
    for r in rows.iter().take(30) {
        if source == "books" {
            let title = clean(&r["title"], 180);
            let key = clean(&r["key"], 64);
            if title.trim().is_empty()
                || !key.starts_with("/works/OL")
                || !key.ends_with('W')
                || !key[7..].chars().all(|c| c.is_ascii_alphanumeric())
                || !seen.insert(key.clone())
            {
                continue;
            }
            items.push(json!({"name":title,"book":key,"text":clean(&r["author_name"][0],100),"year":r["first_publish_year"].as_u64().filter(|&n|n<10000)}));
            continue;
        }
        let model = matches!(source, "models" | "gguf");
        let Some(name) = r[if model { "id" } else { "full_name" }]
            .as_str()
            .filter(|s| discover::repo(s))
        else {
            continue;
        };
        if r["disabled"] == true || r["private"] == true || !seen.insert(name.to_ascii_lowercase())
        {
            continue;
        }
        let profile = discover::profile(if model { "models" } else { "github" }, name, r);
        items.push(json!({"name":name,"text":clean(&profile["text"],180),
            "count":profile[if model{"downloads"}else{"stars"}].as_u64(),
            "license":clean(&profile["license"],48),"archived":r["archived"]==true,
            "gated":model && !r["gated"].is_null() && r["gated"]!=false}));
    }
    Ok(json!({"items":items,"source":source}))
}
pub async fn command(s: &Shared, input: &Value) -> Result<Value> {
    let epoch = s.epochs.load(SeqCst);
    ensure!(
        !s.preview && !s.temporary && s.online.load(SeqCst) == 2,
        "Use Online mode in the regular app to search a provider."
    );
    let term = input["term"]
        .as_str()
        .context("Enter search words.")?
        .trim();
    let source = input["source"].as_str().context("Choose a provider.")?;
    let url = endpoint(source, term)?;
    if input["action"] == "reviewLookup" {
        let token = hex::encode(rand::random::<[u8; 32]>());
        *s.lookup_permit.lock().unwrap() = Some(Permit {
            token: token.clone(),
            url: url.clone(),
            source: source.into(),
            epoch,
            created: Instant::now(),
        });
        return Ok(json!({"token":token,"url":url.as_str(),"term":term,"limit":MAX_BYTES}));
    }
    ensure!(
        input["action"] == "lookup" && input["approved"] == true,
        "Review this search first."
    );
    let p = s
        .lookup_permit
        .lock()
        .unwrap()
        .take()
        .context("Review this search again.")?;
    ensure!(
        input["token"] == p.token
            && p.url == url
            && p.source == source
            && p.epoch == epoch
            && p.created.elapsed() < Duration::from_secs(300),
        "Your search or connection changed, or this review expired. Review the search again."
    );
    net::controlled(s, epoch, true, async {
        ensure!(!s.at_limit()?, "Daily response limit reached.");
        // The shared client never follows redirects. Keep the book provider
        // scoped to this one endpoint, outside the download host allowlist.
        #[cfg(test)]
        let url = Url::parse(&format!(
            "http://127.0.0.1:{}{}?{}",
            s.fixture_port.context("Loopback fixture required.")?,
            url.path(),
            url.query().unwrap_or_default()
        ))?;
        let request = s
            .client
            .get(url)
            .header(header::ACCEPT_ENCODING, "identity");
        let r = tokio::time::timeout(Duration::from_secs(25), request.send())
            .await?
            .map_err(|e| e.without_url())?;
        ensure!(
            r.status().is_success(),
            "Search returned HTTP {}. No additional request was made.",
            r.status().as_u16()
        );
        ensure!(
            r.content_length().is_none_or(|n| n <= MAX_BYTES as u64)
                && r.headers()
                    .get(header::CONTENT_ENCODING)
                    .is_none_or(|v| v == "identity"),
            "The search response is too large or encoded."
        );
        let bytes = net::bytes(s, r, MAX_BYTES).await?;
        let data: Value =
            serde_json::from_slice(&bytes).context("Could not read these search results.")?;
        ensure!(
            s.epochs.load(SeqCst) == epoch && s.online.load(SeqCst) == 2,
            "Network mode changed."
        );
        if matches!(source, "github" | "software") && discover::repo(term) {
            ensure!(
                data["full_name"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(term)),
                "GitHub returned a different repository."
            );
            return results(source, &json!({"items":[data]}));
        }
        results(source, &data)
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, response::Redirect, routing::get};
    #[test]
    fn fixed_endpoints_and_untrusted_results() -> Result<()> {
        assert!(endpoint("models", "abc&key=123").is_err());
        assert!(endpoint("other", "test").is_err());
        assert!(endpoint("books", "a\u{202e}b").is_err());
        assert!(endpoint("github", &"a".repeat(121)).is_err());
        assert_eq!(
            endpoint("models", "DeepSeek & C++")?
                .query_pairs()
                .next()
                .unwrap()
                .1,
            "DeepSeek & C++"
        );
        assert_eq!(
            endpoint("gguf", "qwen 8b")?.as_str(),
            "https://huggingface.co/api/models?filter=gguf&search=qwen+8b&sort=downloads&direction=-1&limit=30"
        );
        assert_eq!(
            endpoint("github", "NVIDIA/NOCA")?.as_str(),
            "https://api.github.com/repos/NVIDIA/NOCA"
        );
        let out = results(
            "models",
            &json!([{"id":"foo/bar","downloads":34},{"id":"foo/bar"},{"id":"bad/<img>"},{"id":"bad/private","private":true}]),
        )?;
        assert_eq!(out["items"].as_array().unwrap().len(), 1);
        assert_eq!(out["items"][0]["count"], 34);
        assert!(results("github", &json!([])).is_err());
        assert_eq!(
            results(
                "books",
                &json!({"docs":[{"key":"https://untrusted","title":"x"}]})
            )?["items"],
            json!([])
        );
        Ok(())
    }
    #[tokio::test]
    async fn loopback_consent_and_provider_limits() -> Result<()> {
        use crate::{catalog::Catalog, store::Store, transfer_test::fixture};
        let tmp = tempfile::tempdir()?;
        let c = Catalog::open()?;
        let db = Store::open(&tmp.path().join("fixture.sqlite"), &c)?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let app = fixture(tmp.path().to_owned(), c, db, listener.local_addr()?.port())?;
        let server=Router::new()
            .route("/api/models",get(||async{Json(json!([{"id":"demo/DeepSeek","downloads":101}]))}))
            .route("/repos/demo/test",get(||async{Json(json!({"full_name":"demo/test","stargazers_count":12}))}))
            .route("/search/repositories",get(||async{Json(json!({"items":[{"full_name":"demo/test","stargazers_count":12}]}))}))
            .route("/search.json",get(|u:axum::http::Uri|async move{
               use axum::response::IntoResponse;
               if u.query().unwrap().starts_with("q=redirect&"){return Redirect::temporary("/api/models").into_response()}
               if u.query().unwrap().starts_with("q=large&"){return " ".repeat(MAX_BYTES+1).into_response()}
               Json(json!({"docs":[{"title":"Demo book","key":"/works/OL12W","author_name":["Sample"]}]})).into_response()
            }));
        let task = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
        let review = json!({"action":"reviewLookup","source":"models","term":"DeepSeek"});
        assert!(command(&app, &review).await.is_err());
        app.settings("online", 0)?;
        let token = command(&app, &review).await?["token"].clone();
        app.lookup_permit.lock().unwrap().as_mut().unwrap().created -= Duration::from_secs(310);
        assert!(command(&app,&json!({"action":"lookup","approved":true,"token":token,"term":"DeepSeek","source":"models"})).await.is_err());
        let mut send = json!({"action":"lookup","source":"models","term":"Other","approved":true,"token":command(&app,&review).await?["token"]});
        assert!(command(&app, &send).await.is_err());
        send["term"] = json!("DeepSeek");
        send["token"] = command(&app, &review).await?["token"].clone();
        app.settings("offline", 0)?;
        app.settings("online", 0)?;
        assert!(command(&app, &send).await.is_err());
        for (source, term, name) in [
            ("models", "DeepSeek", "demo/DeepSeek"),
            ("gguf", "DeepSeek", "demo/DeepSeek"),
            ("books", "local", "Demo book"),
            ("github", "tool", "demo/test"),
            ("software", "demo/test", "demo/test"),
            ("books", "redirect", ""),
            ("books", "large", ""),
        ] {
            let mut req = json!({"source":source,"action":"reviewLookup","term":term});
            let token = command(&app, &req).await?["token"].clone();
            req["token"] = token;
            req["action"] = json!("lookup");
            assert!(command(&app, &req).await.is_err());
            req["approved"] = json!(true);
            let v = command(&app, &req).await;
            if name.is_empty() {
                assert!(v.is_err())
            } else {
                assert_eq!(v?["items"][0]["name"], name)
            }
            assert!(command(&app, &req).await.is_err());
        }
        assert!(app.db.get("searches")?.is_none());
        assert!(discover::queue(&app)?.is_empty());
        task.abort();
        Ok(())
    }
}
