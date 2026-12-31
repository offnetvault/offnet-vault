mod addition_checks;
mod answer;
mod backup;
mod browser_access;
mod browser_session;
mod bundle;
mod catalog;
mod covers;
mod diagnostics;
mod discover;
mod downloads;
mod drive;
mod engine;
mod evidence;
mod finder;
mod generations;
mod github;
mod launcher;
mod legacy;
mod locations;
mod model_hash;
#[cfg(not(windows))]
mod mounts;
mod net;
mod newer;
mod notifications;
mod pc;
mod performance;
mod pinned;
mod pipeline;
mod placement;
mod planner;
mod portable;
mod provenance;
mod reader;
#[cfg(windows)]
mod reconnect;
mod recovery;
mod releases;
mod research;
mod runtime;
mod scan;
mod security;
mod semantic;
mod setup;
mod signer;
mod store;
#[cfg(test)]
mod transfer_test;
mod trust;
mod verification;
#[cfg(test)]
mod wiki_test;
mod window_host;
use anyhow::{Context, Result, bail, ensure};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use catalog::Catalog;
use runtime::{Shared, Vault};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    net::Ipv4Addr,
    path::{Path as DiskPath, PathBuf},
    process::{Command, ExitCode},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    time::Instant,
};
type Reply = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;
fn result(r: Result<Value>) -> Reply {
    r.map(Json).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":format!("{e:#}").chars().take(300).collect::<String>()})),
        )
    })
}
async fn guard(
    State((base, token)): State<(String, String)>,
    req: Request,
    next: Next,
) -> Response {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok());
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok());
    if host != base.strip_prefix("http://")
        || origin.is_some_and(|v| v != base)
        || (req.method() == "POST"
            && (origin != Some(&base)
                || req.headers().get("x-vault").and_then(|v| v.to_str().ok()) != Some(&token)))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = req.uri().path();
    let book_policy = if path.starts_with("/book/") {
        let Some(policy) = reader::policy(&base, path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        Some(policy)
    } else {
        // Only book documents belong in reader frames. This also rejects
        // frame requests before a private API handler reads any data.
        if req
            .headers()
            .get_all("sec-fetch-dest")
            .iter()
            .any(|d| d == "iframe" || d == "frame")
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        None
    };
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    h.insert(header::CACHE_CONTROL, "private, no-store".parse().unwrap());
    let csp = if let Some(policy) = book_policy {
        h.insert(header::X_FRAME_OPTIONS, "SAMEORIGIN".parse().unwrap());
        h.insert("x-dns-prefetch-control", "off".parse().unwrap());
        policy
    } else {
        h.insert(header::X_FRAME_OPTIONS, "DENY".parse().unwrap());
        format!(
            "default-src 'self'; object-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-src {base}/book/; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
        )
    };
    h.insert(header::CONTENT_SECURITY_POLICY, csp.parse().unwrap());
    r
}
/// Built-in pictures by name, embedded by build.rs.
static PICTURES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/pictures.rs"));
async fn picture(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    file.strip_suffix(".webp")
        .and_then(|name| PICTURES.iter().find(|(known, _)| *known == name))
        .map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |(_, data)| content(*data, "image/webp"),
        )
}
fn content(data: impl Into<Body>, mime: &str) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .body(data.into())
        .unwrap_or_else(|_| StatusCode::NOT_FOUND.into_response())
}
/// Tells the scripts which system they run on. Without a mark it is Windows.
fn page(html: &str) -> Response {
    let mime = "text/html; charset=utf-8";
    if cfg!(windows) {
        content(html.to_owned(), mime)
    } else {
        let marked = "<html lang=\"en\" data-system=\"linux\">";
        content(html.replacen("<html lang=\"en\">", marked, 1), mime)
    }
}
async fn status(State(s): State<Shared>) -> Reply {
    result(
        tokio::task::spawn_blocking(move || s.status())
            .await
            .unwrap_or_else(|e| Err(e.into())),
    )
}
async fn audit(State(s): State<Shared>) -> Reply {
    result((|| {
        Catalog::ensure_root(&s.root)?;
        let (_, totals, rows) = catalog::inspect(&s.catalog, &s.root, &s.db.marks()?);
        let records = security::Records::read(&s)?;
        let mut checks = json!({});
        for f in s.catalog.files() {
            let v = records.view(&s.root, f);
            if !v.is_null() {
                checks[&f.path] = v;
            }
        }
        Ok(
            json!({"security":checks,"catalog":catalog::ID,"bytes":catalog::SIZE,"summary":totals,"files":rows,"events":s.db.events()?,"checks":s.db.checks()?,"last":s.db.last()?}),
        )
    })())
}
#[derive(Deserialize)]
struct Search {
    id: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    full: u8,
}
async fn search(State(s): State<Shared>, Query(q): Query<Search>) -> Reply {
    result(
        tokio::task::spawn_blocking(move || {
            reader::search(&s.root, s.catalog.item(&q.id)?, &q.q, q.full == 1)
        })
        .await
        .unwrap_or_else(|e| Err(e.into())),
    )
}
async fn serve_article(s: Shared, id: String, path: String, headers: HeaderMap) -> Response {
    let page = headers
        .get("sec-fetch-dest")
        .is_some_and(|d| d == "iframe" || d == "frame" || d == "document");
    let res = tokio::task::spawn_blocking(move || -> Result<Response> {
        let link = |path: &str| -> Result<String> {
            let mut uri = url::Url::parse(&format!("{}/book/{id}/", s.origin))?;
            uri.path_segments_mut()
                .unwrap()
                .pop_if_empty()
                .extend(path.split('/'));
            Ok(uri.into())
        };
        let doc = reader::article(&s.root, s.catalog.item(&id)?, &path)?;
        if !doc.redirect.is_empty() {
            return Ok(Redirect::temporary(&link(&doc.redirect)?).into_response());
        }
        // A drawing opened as a page can hold web page tags and contact a
        // website. Shown as a picture it cannot.
        if page && doc.mime.ends_with("xml") {
            let picture = link(&path)?.replace('&', "&amp;");
            return Ok(content(
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><image width="100%" height="100%" href="{picture}"/></svg>"#
                ),
                "image/svg+xml",
            ));
        }
        Ok(content(doc.data, &doc.mime))
    })
    .await;
    match res {
        Ok(Ok(v)) => v,
        _ => (
            StatusCode::NOT_FOUND,
            "Unavailable in the built-in reader. Try a title search or Kiwix.",
        )
            .into_response(),
    }
}
async fn action(State(s): State<Shared>, Json(input): Json<Value>) -> Reply {
    result(command(s, input).await)
}
async fn command(s: Shared, input: Value) -> Result<Value> {
    let ids: Vec<String> = serde_json::from_value(
        input["ids"]
            .as_array()
            .cloned()
            .map(Value::Array)
            .unwrap_or_else(|| json!([])),
    )?;
    let a = input["action"].as_str().context("Missing action")?;
    match a {
        "restoreReview" | "restoreMissing" => {
            return tokio::task::spawn_blocking(move || recovery::command(&s, &input)).await?;
        }
        "appFiles" | "appSignatures" => {
            ensure!(
                input.as_object().is_some_and(|obj| obj.len() == 1),
                "No files or options expected."
            );
            let signatures = a == "appSignatures";
            return tokio::task::spawn_blocking(move || portable::app_files(&s, signatures))
                .await?;
        }
        "driveInfo" => return tokio::task::spawn_blocking(move || drive::info(&s)).await?,
        "computer" => return Ok(tokio::task::spawn_blocking(pc::snapshot).await?),
        "diagnose" => {
            let drive = diagnostics::DriveTest::parse(&input)?;
            return tokio::task::spawn_blocking(move || diagnostics::run(&s, drive)).await?;
        }
        "planRestore" | "applyRestore" => {
            return tokio::task::spawn_blocking(move || {
                backup::restore::files::command(&s, &input)
            })
            .await?;
        }
        "restoreDrives" | "restoreSets" | "restorePreview" => {
            return tokio::task::spawn_blocking(move || backup::restore::command(&s, &input))
                .await?;
        }
        "backupInfo" | "backupReview" | "backupStart" => {
            return tokio::task::spawn_blocking(move || backup::command(&s, &input)).await?;
        }
        "readerCheck" => return tokio::task::spawn_blocking(move || portable::check(&s)).await?,
        "semanticInfo" | "semanticBatch" | "semanticSearch" | "semanticClear" => {
            return tokio::task::spawn_blocking(move || semantic::command(&s, &input)).await?;
        }
        "research" => {
            return tokio::task::spawn_blocking(move || research::search(&s, &input)).await?;
        }
        "localModels" => return answer::models(&s, &input).await,
        "reviewModel" | "startModel" | "stopModel" => return launcher::command(&s, &input),
        "benchmarkModel" => return answer::benchmark(&s, &input).await,
        "askLocal" => return answer::ask(&s, &input).await,
        "dailyLimit" => {
            s.set_ceiling(input["bytes"].as_u64().context("Missing response limit")?)?
        }
        "settings" => s.settings(
            input["mode"].as_str().unwrap_or("offline"),
            input["cap"].as_u64().unwrap_or(0),
        )?,
        "performance" => s.tune(serde_json::from_value(input["profile"].clone())?)?,
        "pause" => s.hold()?,
        "checkPinnedRelease" => return pinned::check(&s, &input).await,
        "checkHeader" | "reviewDefender" | "runDefender" => {
            return tokio::task::spawn_blocking(move || security::command(&s, &input)).await?;
        }
        "verifySigner" => {
            return tokio::task::spawn_blocking(move || signer::command(&s, &input)).await?;
        }
        "storeInfo" | "reviewDownload" | "fileEvidence" | "fetch" | "schedule" => {
            return tokio::task::spawn_blocking(move || trust::command(&s, &input)).await?;
        }
        "queueEdit" => return downloads::update(&s, &input),
        "cancelDownload" => {
            return tokio::task::spawn_blocking(move || downloads::cancel(&s, &input)).await?;
        }
        "cancelSchedule" => s.cancel_plan()?,
        "resumeScan" => {
            s.resume_scan(input["seq"].as_i64().context("Missing scan number")?, ids)?
        }
        "verifySmart" => s.check_changes(ids)?,
        "verify" => s.start(ids, true)?,
        "folder" if ids.len() == 1 => {
            let extra = s.supplemental(&ids)?;
            let it = if let Some(it) = extra.iter().find(|x| x.id == ids[0]) {
                it
            } else {
                s.catalog.item(&ids[0])?
            };
            let (f, _) = it.files[0].paths(&locations::root(&s, &it.id)?)?;
            ensure!(f.is_file());
            show(f.parent().unwrap())?;
        }
        "mergePortable" => {
            ensure!(
                !s.preview
                    && !s.temporary
                    && input["approved"] == true
                    && input["catalog"] == catalog::ID,
                "Review portable settings in the regular app."
            );
            return s.db.merge_portable(&s.catalog, &input["value"]);
        }
        "mergePrefs" => return s.db.merge_prefs(&s.catalog, &input["value"]),
        "alerts" => return notifications::change(&s, &input),
        "save" => {
            let k = input["key"].as_str().context("Missing key")?;
            ensure!(matches!(
                k,
                "pick"
                    | "saved"
                    | "articles"
                    | "view"
                    | "light"
                    | "lastQueue"
                    | "profile"
                    | "libraryViews"
                    | "libraryRecent"
                    | "additionStars"
                    | "startPage"
                    | "firstTour"
                    | "notificationRead"
                    | "computerProfiles"
                    | "watch"
                    | "ignore"
            ));
            if k == "firstTour" {
                ensure!(
                    !s.preview
                        && !s.temporary
                        && matches!(input["value"].as_str(), Some("skipped" | "completed")),
                    "Choose a valid tour outcome in the regular app."
                );
            }
            if k == "startPage" {
                ensure!(
                    !s.preview
                        && !s.temporary
                        && matches!(
                            input["value"].as_str(),
                            Some("home" | "store" | "ai" | "backup" | "everything")
                        ),
                    "Choose a valid start page in the regular app."
                );
            }
            let v = input["value"].to_string();
            let limit = match k {
                "libraryRecent" => {
                    reader::validate_recent(&s.catalog, &input["value"])?;
                    512_000
                }
                "libraryViews" if input["value"].is_object() => 1_048_576,
                "articles" => 1_048_576,
                _ => 120_000,
            };
            ensure!(
                v.len() < limit,
                "This list is too large to save. Shorten it and try again."
            );
            s.db.put(&format!("ui-{k}"), &v)?;
        }
        "locations" | "reviewLocation" | "saveLocation" => {
            return tokio::task::spawn_blocking(move || locations::command(&s, &input)).await?;
        }
        "reviewGithubPlan" | "checkGithubPlan" => {
            return github::plans::checks::command(&s, &input).await;
        }
        "githubLocal" => {
            return tokio::task::spawn_blocking(move || github::command(&s, &input)).await?;
        }
        "reviewLookup" | "lookup" => return finder::command(&s, &input).await,
        "refresh" | "release" | "addRelease" | "checkSource" => {
            return discover::command(&s, &input).await;
        }
        "quit" => {
            let _lock = s.gate.lock().unwrap();
            ensure!(!s.job.lock().unwrap().active, "Pause first");
            if window_host::connected() {
                window_host::request_close()?;
            } else {
                ensure!(
                    !s.diagnosing.load(SeqCst),
                    "Wait for the current check to finish."
                );
                ensure!(
                    s.launcher.snapshot()["active"] != true,
                    "Stop the local model first."
                );
                // Keep a planned start from racing browser shutdown. Leave
                // persisted preferences and the schedule intact for reopening.
                s.online.store(0, SeqCst);
                s.pause.store(true, SeqCst);
                s.exit.notify_one();
            }
        }
        _ => bail!("Unknown action"),
    }
    Ok(json!({"ok":true}))
}
async fn catalog_json(State(s): State<Shared>) -> Reply {
    result((|| {
        let mut ui = json!({"notificationSettings":notifications::snapshot(&s)});
        for k in [
            "saved",
            "pick",
            "articles",
            "view",
            "light",
            "lastQueue",
            "profile",
            "libraryViews",
            "libraryRecent",
            "additionStars",
            "notificationRead",
            "startPage",
            "firstTour",
            "computerProfiles",
            "watch",
            "ignore",
        ] {
            if let Some(raw) = s.db.get(&format!("ui-{k}"))? {
                ui[k] = serde_json::from_str(&raw)?;
            }
        }
        Ok(
            json!({"independent":s.db.get("workspace-id")?.is_some(),"key":s.token,"desktop":window_host::connected(),"covers":s.db.search_db(covers::snapshot)?,"settingsFile":s.db.local_path(),"launchable":launcher::MODELS,"items":s.catalog.items,"groups":s.catalog.groups,"presets":s.catalog.presets,"ui":ui,"fingerprint":catalog::ID,"version":env!("CARGO_PKG_VERSION")}),
        )
    })())
}
fn router(s: Shared) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { page(include_str!("../frontend/index.html")) }),
        )
        .route(
            "/style.css",
            get(|| async { content(include_str!("../frontend/style.css"), "text/css") }),
        )
        .route(
            "/components.json",
            get(|| async { content(include_str!("../assets/dependencies.json"), "application/json") }),
        )
        .route(
            "/downloads.js",
            get(|| async { content(include_str!("../frontend/downloads.js"), "text/javascript") }),
        )
        .route(
            "/downloads.css",
            get(|| async { content(include_str!("../frontend/downloads.css"), "text/css") }),
        )
        .route(
            "/checks.js",
            get(|| async { content(include_str!("../frontend/checks.js"), "text/javascript") }),
        )
        .route(
            "/checks.css",
            get(|| async { content(include_str!("../frontend/checks.css"), "text/css") }),
        )
        .route(
            "/trust.js",
            get(|| async { content(include_str!("../frontend/trust.js"), "text/javascript") }),
        )
        .route(
            "/app.js",
            get(|| async { content(include_str!("../frontend/app.js"), "text/javascript") }),
        )
        .route(
            "/github.js",
            get(|| async { content(include_str!("../frontend/github.js"), "text/javascript") }),
        )
        .route(
            "/snapshots.js",
            get(|| async { content(include_str!("../frontend/snapshots.js"), "text/javascript") }),
        )
        .route(
            "/github.css",
            get(|| async { content(include_str!("../frontend/github.css"), "text/css") }),
        )
        .route(
            "/finder.js",
            get(||async{content(include_str!("../frontend/finder.js"),"text/javascript")}),
        )
        .route(
            "/finder.css",
            get(||async{content(include_str!("../frontend/finder.css"),"text/css")}),
        )
        .route(
            "/picks.js",
            get(|| async { content(include_str!("../frontend/picks.js"), "text/javascript") }),
        )
        .route(
            "/picks.css",
            get(|| async { content(include_str!("../frontend/picks.css"), "text/css") }),
        )
        .route(
            "/aisles.js",
            get(|| async { content(include_str!("../frontend/aisles.js"), "text/javascript") }),
        )
        .route(
            "/releases.js",
            get(|| async { content(include_str!("../frontend/releases.js"), "text/javascript") }),
        )
        .route(
            "/releases.css",
            get(|| async { content(include_str!("../frontend/releases.css"), "text/css") }),
        )
        .route(
            "/community.js",
            get(|| async { content(include_str!("../frontend/community.js"), "text/javascript") }),
        )
        .route(
            "/community.css",
            get(|| async { content(include_str!("../frontend/community.css"), "text/css") }),
        )
        .route(
            "/tour.js",
            get(|| async { content(include_str!("../frontend/tour.js"), "text/javascript") }),
        )
        .route(
            "/tour.css",
            get(|| async { content(include_str!("../frontend/tour.css"), "text/css") }),
        )
        .route(
            "/store.js",
            get(||async{content(include_str!("../frontend/store.js"),"text/javascript")}),
        )
        .route(
            "/store.css",
            get(||async{content(include_str!("../frontend/store.css"),"text/css")}),
        )
        .route(
            "/locations.js",
            get(||async{content(include_str!("../frontend/locations.js"),"text/javascript")}),
        )
        .route(
            "/locations.css",
            get(||async{content(include_str!("../frontend/locations.css"),"text/css")}),
        )
        .route(
            "/workspace.js",
            get(||async{content(include_str!("../frontend/workspace.js"),"text/javascript")}),
        )
        .route(
            "/personal.css",
            get(||async{content(include_str!("../frontend/personal.css"),"text/css")}),
        )
        .route(
            "/workspace.css",
            get(||async{content(include_str!("../frontend/workspace.css"),"text/css")}),
        )
        .route(
            "/library.js",
            get(|| async {
                content(
                    concat!(
                        "'use strict';\nconst pictureFiles=",
                        include_str!(concat!(env!("OUT_DIR"), "/pictures.json")),
                        ";\nconst coverFamilies=",
                        include_str!("../planning/families.json"),
                        ";\nconst manualExtras=",
                        include_str!("../assets/manual.json"),
                        ";\n",
                        include_str!("../planning/illustration.cjs"),
                        "\n",
                        include_str!("../frontend/library.js")
                    ),
                    "text/javascript",
                )
            }),
        )
        .route(
            "/library.css",
            get(|| async { content(include_str!("../frontend/library.css"), "text/css") }),
        )
        .route(
            "/art.js",
            get(|| async { content(include_str!("../frontend/art.js"), "text/javascript") }),
        )
        .route(
            "/forecast.js",
            get(|| async {content(include_str!("../frontend/forecast.js"),"text/javascript")}),
        )
        .route(
            "/dashboard.js",
            get(|| async {content(include_str!("../frontend/dashboard.js"),"text/javascript")}),
        )
        .route(
            "/monitor.js",
            get(|| async {content(include_str!("../frontend/monitor.js"),"text/javascript")}),
        )
        .route(
            "/performance.js",
            get(|| async {
                content(
                    include_str!("../frontend/performance.js"),
                    "text/javascript",
                )
            }),
        )
        .route(
            "/generations.js",
            get(|| async { content(include_str!("../frontend/generations.js"), "text/javascript") }),
        )
        .route(
            "/models.js",
            get(|| async { content(include_str!("../frontend/models.js"), "text/javascript") }),
        )
        .route(
            "/newer.js",
            get(|| async { content(include_str!("../frontend/newer.js"), "text/javascript") }),
        )
        .route(
            "/models.css",
            get(|| async { content(include_str!("../frontend/models.css"), "text/css") }),
        )
        .route(
            "/discovery.js",
            get(|| async { content(include_str!("../frontend/discovery.js"), "text/javascript") }),
        )
        .route(
            "/restore.js",
            get(|| async { content(include_str!("../frontend/restore.js"), "text/javascript") }),
        )
        .route(
            "/backup.js",
            get(|| async { content(include_str!("../frontend/backup.js"), "text/javascript") }),
        )
        .route(
            "/launch.js",
            get(|| async { content(include_str!("../frontend/launch.js"), "text/javascript") }),
        )
        .route(
            "/local.js",
            get(|| async { content(include_str!("../frontend/local.js"), "text/javascript") }),
        )
        .route(
            "/semantic.js",
            get(||async {content(include_str!("../frontend/semantic.js"),"text/javascript")}),
        )
        .route(
            "/study.js",
            get(|| async { content(include_str!("../frontend/study.js"), "text/javascript") }),
        )
        .route(
            "/planner.js",
            get(|| async { content(include_str!("../frontend/planner.js"), "text/javascript") }),
        )
        .route(
            "/vault.js",
            get(|| async { content(include_str!("../frontend/vault.js"), "text/javascript") }),
        )
        .route(
            "/vault.css",
            get(|| async { content(include_str!("../frontend/vault.css"), "text/css") }),
        )
        .route("/session.js", get(|| async { content(include_str!("../frontend/session.js"), "text/javascript") }))
        .route("/session.css", get(|| async { content(include_str!("../frontend/session.css"), "text/css") }))
        .route("/pictures/{file}", get(picture))
        .route(
            "/scene.css",
            get(|| async { content(include_str!("../frontend/scene.css"), "text/css") }),
        )
        .route(
            "/mark.svg",
            get(|| async { content(include_str!("../frontend/mark.svg"), "image/svg+xml") }),
        )
        .route(
            "/guide",
            get(|| async {
                content(
                    include_str!("../assets/guide.txt"),
                    "text/plain; charset=utf-8",
                )
            }),
        )
        .route("/api/catalog", get(catalog_json))
        .route(
            "/api/covers",
            post(covers::update).layer(axum::extract::DefaultBodyLimit::max(covers::MAX_BYTES)),
        )
        .route("/api/covers/{hash}", get(covers::image))
        .route(
            "/covers.js",
            get(|| async { content(include_str!("../frontend/covers.js"), "text/javascript") }),
        )
        .route(
            "/covers.css",
            get(|| async { content(include_str!("../frontend/covers.css"), "text/css") }),
        )
        .route("/api/status", get(status))
        .route("/api/progress",get(|State(s):State<Shared>| async move {
            result(tokio::task::spawn_blocking(move||s.progress()).await.unwrap_or_else(|e|Err(e.into())))
        }))
        .route(
            "/api/jobs",
            get(|State(s): State<Shared>| async move { result(s.db.history().map(Value::Array)) }),
        )
        .route("/api/queue/{seq}",get(|State(s): State<Shared>,Path(seq):Path<i64>| async move {result(s.db.report(seq))}))
        .route("/api/recovery",get(|State(s):State<Shared>|async move{
            result(tokio::task::spawn_blocking(move||recovery::inventory(&s)).await.unwrap_or_else(|e|Err(e.into())))
        }))
        .route("/api/audit", get(audit))
        .route("/api/search", get(search))
        .route("/api/model-hash", post(model_hash::check))
        .route("/api/action", post(action))
        .route(
            "/api/library",
            get(|State(s): State<Shared>| async move {
                result(tokio::task::spawn_blocking(move||discover::shelf(&s)).await.unwrap_or_else(|e|Err(e.into())))
            }),
        )
        .route(
            "/api/discover",
            get(|State(s): State<Shared>| async move { result(discover::cached(&s)) }),
        )
        .route(
            "/book/{id}/",
            get(
                |State(s): State<Shared>, Path(id): Path<String>, headers: HeaderMap| {
                    serve_article(s, id, String::new(), headers)
                },
            ),
        )
        .route(
            "/book/{id}/{*path}",
            get(
                |State(s): State<Shared>,
                 Path((id, path)): Path<(String, String)>,
                 headers: HeaderMap| { serve_article(s, id, path, headers) },
            ),
        )
        .layer(middleware::from_fn_with_state((s.origin.clone(),s.token.clone()), guard))
        .with_state(s)
}

/// Show a folder or a page of this app in the program the system uses for it.
fn show(target: impl AsRef<std::ffi::OsStr>) -> Result<()> {
    let child = explorer()?.arg(target).spawn()?;
    #[cfg(windows)]
    drop(child);
    // Linux keeps a finished program on its list until someone asks for it.
    #[cfg(not(windows))]
    std::thread::spawn(move || {
        let mut child = child;
        child.wait()
    });
    Ok(())
}
fn explorer() -> Result<Command> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
        let mut path = vec![0u16; 32768];
        // SAFETY: capacity in UTF-16 units. Avoid searching the program or working directory.
        let len =
            unsafe { GetSystemWindowsDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
        ensure!(len > 0 && len < path.len(), "Windows folder unavailable");
        let dir = PathBuf::from(std::ffi::OsString::from_wide(&path[..len]));
        Ok(Command::new(dir.join("explorer.exe")))
    }
    #[cfg(not(windows))]
    {
        use std::process::Stdio;
        let path = DiskPath::new("/usr/bin/xdg-open");
        let mut cmd = Command::new(if path.is_file() {
            path
        } else {
            DiskPath::new("xdg-open")
        });
        // Browsers write messages there. The app window reads our output.
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(cmd)
    }
}

/// Settings stay beside the program, so a copied folder keeps them. A program
/// that is installed for everyone on a Linux PC uses a folder of the user.
fn profile_folder(folder: &DiskPath) -> Result<PathBuf> {
    #[cfg(not(windows))]
    {
        use rustix::fs::{Access, access};
        let shared = ["/usr", "/opt"].iter().any(|dir| folder.starts_with(dir));
        if shared || access(folder, Access::WRITE_OK).is_err() {
            let data = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
                .context("Unknown home folder")?;
            private_folder(&data)?;
            return Ok(data.canonicalize()?.join("offnet-vault"));
        }
    }
    Ok(folder.to_owned())
}
fn private_folder(path: &DiskPath) -> Result<()> {
    let mut folder = fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(not(windows))]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    Ok(folder.create(path)?)
}
/// Ctrl+C. On Linux also a closed terminal, or a PC that shuts down.
async fn interrupted() {
    #[cfg(not(windows))]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let (Ok(mut end), Ok(mut gone)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) {
            tokio::select! {_=tokio::signal::ctrl_c()=>{},_=end.recv()=>{},_=gone.recv()=>{}}
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn locate(exe: &DiskPath, explicit: Option<String>) -> Result<(PathBuf, bool)> {
    if let Some(p) = explicit {
        let root = PathBuf::from(p);
        ensure!(root.is_absolute(), "Use an absolute archive path");
        Catalog::ensure_root(&root)?;
        return Ok((root, false));
    }
    // A fresh Vault can have the same folder name and catalog as the legacy
    // archive. Never run a legacy queue against a new user's library.
    let legacy =
        |root: &DiskPath| matches!(root.join(catalog::WORKSPACE_LOCK).try_exists(), Ok(false));
    if let Some(root) = exe
        .ancestors()
        .take(4)
        .find(|root| drive::matches(root) && legacy(root))
    {
        return Ok((root.to_owned(), true));
    }
    let root = drive::select(
        backup::drives()
            .into_iter()
            .map(|drive| backup::drive_path(&drive).join("OfflineVault"))
            .filter(|p| legacy(p)),
    )?;
    // Always compare auto-detected legacy locations with this profile's last
    // archive. No particular drive letter should bypass the offline review.
    Ok((root, true))
}
#[tokio::main(worker_threads = 4)]
async fn main() -> Result<ExitCode> {
    if std::env::args().nth(1).as_deref() == Some("--export-legacy") {
        return legacy::export().await.map(|()| ExitCode::SUCCESS);
    }
    let mut args = std::env::args().skip(1);
    let default_open = args.len() == 0;
    let mut temporary = false;
    let mut setup_requested = false;
    let mut desktop = false;
    let (mut dir, mut location, mut preview, mut open, mut audit_only, mut port) =
        (None, None, false, false, false, 8747u16);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--root" => dir = Some(args.next().context("Missing archive directory")?),
            "--state" => {
                location = Some(PathBuf::from(
                    args.next().context("Missing state directory")?,
                ))
            }
            "--preview" => preview = true,
            "--setup" => setup_requested = true,
            "--desktop-host" => desktop = true,
            "--temporary" => temporary = true,
            "--open" => open = true,
            "--audit" => audit_only = true,
            "--port" => port = args.next().context("Missing port")?.parse()?,
            "--help" => {
                println!(
                    "offnet-vault [--root PATH | --setup] [--state DIR] [--port 8747] [--open] [--preview [--temporary]] [--audit] | --export-legacy"
                );
                return Ok(ExitCode::SUCCESS);
            }
            _ => bail!("Unknown option {a}"),
        }
    }
    let window_key = if desktop {
        ensure!(!open && !temporary && !audit_only, "Invalid window options");
        port = 0;
        // The window starts the file that it has checked, not a path. The
        // system would show a number as the name of this program.
        #[cfg(target_os = "linux")]
        // SAFETY: a fixed name that ends with a zero.
        unsafe {
            libc::prctl(libc::PR_SET_NAME, c"OffNetVault".as_ptr());
        }
        Some(window_host::WindowKey::read(std::io::stdin().lock())?)
    } else {
        None
    };
    let exe = std::env::current_exe()?;
    let folder = exe.parent().unwrap();
    ensure!(
        !setup_requested || (dir.is_none() && !temporary && !audit_only && !preview),
        "Use --setup with a regular profile and no --root."
    );
    if audit_only {
        let (root, _) = locate(folder, dir)?;
        let catalog = Catalog::open()?;
        let (_, summary, files) = catalog::inspect(&catalog, &root, &Default::default());
        println!(
            "{}",
            json!({"summary":summary,"size":catalog::SIZE,"files":files})
        );
        return Ok(ExitCode::SUCCESS);
    }
    ensure!(
        !temporary || (preview && location.is_none() && !open),
        "Temporary mode requires --preview without --state or --open."
    );
    let scratch = temporary
        .then(|| tempfile::Builder::new().prefix("ov-reader-").tempdir())
        .transpose()?;
    let settings = profile_folder(folder)?;
    let standalone_preview = preview
        && !temporary
        && dir.is_none()
        && location.is_none()
        && !settings.join("State/vault.sqlite").try_exists()?;
    let state = location
        .or_else(|| scratch.as_ref().map(|d| d.path().to_owned()))
        .unwrap_or_else(|| settings.join(if preview { "PreviewState" } else { "State" }));
    #[cfg(windows)]
    let profile = reconnect::Profile::new(&state, dir.as_deref(), preview, setup_requested)?;
    let addr = (Ipv4Addr::LOCALHOST, port);
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && (open || default_open) => {
            #[cfg(windows)]
            if let Ok(_owner) = profile.verify(port) {
                show(format!("http://127.0.0.1:{port}"))?;
                return Ok(ExitCode::SUCCESS);
            }
            eprintln!(
                "Port {port} is busy. Could not confirm this Vault and profile. No browser opened. Switch to the existing Vault window or check which program is using the port."
            );
            return Ok(ExitCode::from(3));
        }
        Err(e) => return Err(e.into()),
    };
    if !desktop {
        browser_access::check_output()?;
    }
    let origin = format!("http://{}", listener.local_addr()?);
    private_folder(&state)?;
    let instance = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("instance.lock"))?;
    fs2::FileExt::try_lock_exclusive(&instance).context("This library state is already open")?;
    let session = Arc::new(setup::Session::new(state, origin.clone()));
    let app = if standalone_preview {
        let regular = setup::Session::new(settings.join("State"), origin.clone());
        let (root, subdir) = regular.preview_path()?;
        let profile = session.state.join(subdir);
        catalog::plain(&session.state.join("Vaults"))?;
        catalog::plain(&profile)?;
        catalog::plain(&profile.join("vault.sqlite"))?;
        fs::create_dir_all(&profile)?;
        let s = load_vault(
            root,
            &profile,
            &origin,
            true,
            false,
            false,
            false,
            session.exit.clone(),
        )?;
        s.db.put("workspace-id", "preview")?;
        session.activate(s)
    } else if dir.is_none()
        && !temporary
        && !preview
        && (setup_requested || !session.state.join("vault.sqlite").try_exists()?)
    {
        setup::welcome(session.clone(), setup_requested)?
    } else {
        let (root, redirected) = locate(folder, dir)?;
        let vault = load_vault(
            root,
            &session.state,
            &origin,
            preview,
            temporary,
            redirected,
            false,
            session.exit.clone(),
        )?;
        session.activate(vault)
    };
    // Only publish readiness after the profile lock and routes are ready.
    #[cfg(windows)]
    let registration = if desktop || temporary {
        None
    } else {
        match profile.register(listener.local_addr()?.port()) {
            Ok(server) => Some(server),
            Err(_) => {
                eprintln!("Browser reopening unavailable. Keep this Vault window open.");
                None
            }
        }
    };
    // Wrap both the initial setup router and every library it activates.
    let app = if let Some(key) = window_key {
        let guarded = key.protect(app);
        window_host::watch(session.clone())?;
        guarded
    } else {
        browser_access::wrap(browser_session::wrap(app), &origin)?
    };
    if open || default_open {
        show(&origin)?;
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {_=session.exit.notified()=>{},_=interrupted()=>{}}
            #[cfg(windows)]
            drop(registration);
            *session.closing.lock().unwrap() = true;
            let Some((shutdown, _)) = session.active.get() else {
                return;
            };
            // Prevent a scheduled start from racing with shutdown. Persist the plan for relaunch.
            {
                let _guard = shutdown.gate.lock().unwrap();
                shutdown.launcher.close();
                shutdown.online.store(0, SeqCst);
                shutdown.pause.store(true, SeqCst);
            }
            while shutdown.job.lock().unwrap().active
                || shutdown.launcher.snapshot()["active"] == true
            {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        })
        .await?;
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn load_vault(
    root: PathBuf,
    state: &DiskPath,
    origin: &str,
    preview: bool,
    temporary: bool,
    redirected: bool,
    selected: bool,
    exit: Arc<tokio::sync::Notify>,
) -> Result<Shared> {
    let catalog = Catalog::open()?;
    let db = store::Store::open(&state.join("vault.sqlite"), &catalog)?;
    let moved = selected || (redirected && db.get("archive_path")?.as_deref() != root.to_str());
    if !preview {
        db.put("archive_path", &root.to_string_lossy())?;
        if moved {
            db.put("mode", "offline")?;
        }
        if moved && !selected {
            db.event("Archive location is new or changed. Staying offline until you review the drive and queue.");
        }
    }
    let mode = if preview || moved {
        0
    } else {
        runtime::mode_id(&db.get("mode")?.unwrap_or_default())
    };
    let cap = db.get("cap")?.and_then(|s| s.parse().ok()).unwrap_or(0);
    let performance = performance::Performance::load(&db)?;
    let plan: Option<planner::Plan> =
        serde_json::from_str(&db.get("schedule")?.unwrap_or_else(|| "null".into()))?;
    if let Some(p) = &plan {
        p.check()?;
        for id in &p.ids {
            catalog.item(id)?;
        }
    }
    let s = Arc::new(Vault {
        #[cfg(test)]
        fixture_port: None,
        approval: Default::default(),
        security_permit: Default::default(),
        location_review: Default::default(),
        backup_review: Default::default(),
        restore_review: Default::default(),
        lookup_permit: Default::default(),
        github_permit: Default::default(),
        plan: Mutex::new(plan),
        meter: Default::default(),
        scheduled: AtomicBool::new(false),
        root,
        launcher: Default::default(),
        catalog,
        db,
        preview,
        temporary,
        origin: origin.to_owned(),
        online: AtomicU64::new(mode),
        cap: AtomicU64::new(cap),
        token: hex::encode(rand::random::<[u8; 32]>()),
        exit,
        pause: AtomicBool::new(false),
        job: Default::default(),
        diagnosing: Default::default(),
        throttle: Mutex::new(Instant::now()),
        gate: Default::default(),
        epochs: AtomicU64::new(0),
        client: net::client()?,
        performance: Mutex::new(performance),
        legacy: Mutex::new((0, Instant::now(), 0)),
    });
    if !moved && let Err(e) = s.recover_interrupted() {
        s.db.event(&format!("Recovery waiting. {e}"));
    }
    Ok(s)
}
