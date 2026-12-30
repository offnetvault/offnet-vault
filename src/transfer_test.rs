//! A real queue against generated data, confined to a temporary library and loopback.
use crate::{
    catalog::{Asset, Catalog},
    runtime::{Shared, Vault},
    store::Store,
};
use anyhow::{Result, ensure};
use axum::{
    Router,
    body::Body,
    extract::Path,
    http::{HeaderMap, Response, StatusCode, header},
    routing::get,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    sync::{Arc, Mutex, atomic::AtomicU64},
    time::{Duration, Instant},
};
use tokio::time::{sleep, timeout};

async fn idle(app: &Shared) -> Result<()> {
    timeout(Duration::from_secs(35), async {
        while app.job.lock().unwrap().active {
            sleep(Duration::from_millis(40)).await;
        }
    })
    .await?;
    Ok(())
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn capped_resume_retry_and_priority() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_path_buf();
    fs::create_dir(root.join("Kit"))?;
    fs::create_dir(root.join("Library"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut catalog = Catalog::open()?;
    let payload = Arc::new([vec![71u8; 8_000_333], vec![132u8; 4_000_129]]);
    let ids = vec!["rg".to_owned(), "books".to_owned()];
    let mut partials = Vec::new();
    for (n, id) in ids.iter().enumerate() {
        let item = catalog.items.iter_mut().find(|it| it.id == *id).unwrap();
        item.bytes = payload[n].len() as u64;
        let f = Asset {
            path: format!("Library/fixture{n}.bin"),
            url: format!("https://github.com/fixture/{n}"),
            size: item.bytes,
            method: "sha256".into(),
            digest: hex::encode(Sha256::digest(&payload[n])),
        };
        partials.push(f.paths(&root)?);
        item.files = vec![f];
    }
    // The later item already has a partial. The reviewed order must still win.
    fs::write(&partials[1].1, &payload[1][..100_011])?;
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = seen.clone();
    let chunks = payload.clone();
    let server = Router::new().route(
        "/fixture/{n}",
        get(move |Path(n): Path<usize>, headers: HeaderMap| {
            let chunks = chunks.clone();
            let recorded = recorded.clone();
            async move {
                let start = headers.get(header::RANGE).map_or(0usize, |h| {
                    h.to_str()
                        .unwrap()
                        .strip_prefix("bytes=")
                        .unwrap()
                        .split('-')
                        .next()
                        .unwrap()
                        .parse()
                        .unwrap()
                });
                let mut calls = recorded.lock().unwrap();
                calls.push((n, start));
                if n == 1 && calls.iter().filter(|x| x.0 == 1).count() == 1 {
                    return Response::builder()
                        .status(StatusCode::SERVICE_UNAVAILABLE)
                        .body(Body::empty())
                        .unwrap();
                }
                let data = &chunks[n];
                let mut response = Response::builder();
                if start != 0 {
                    response = response.status(206).header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{}/{}", data.len() - 1, data.len()),
                    );
                }
                response.body(Body::from(data[start..].to_vec())).unwrap()
            }
        }),
    );
    let server = provider_routes(server);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let app = fixture(root, catalog, db, port)?;
    let started = Instant::now();
    app.start(ids.clone(), false)?;
    timeout(Duration::from_secs(12), async {
        while {
            let job = app.job.lock().unwrap();
            job.active && job.checked < 1_100_000
        } {
            sleep(Duration::from_millis(40)).await;
        }
    })
    .await?;
    let snapshot = app.status()?;
    let progress = app.progress()?;
    assert_eq!(snapshot["stats"]["rg"]["n"], snapshot["activeSaved"]);
    assert!(snapshot["activeSaved"].as_u64().unwrap() >= 1_100_000);
    assert!(progress.get("stats").is_none() && progress.get("summary").is_none());
    assert_eq!(snapshot["job"]["file"], progress["job"]["file"]);
    assert!(progress["job"]["active"].as_bool().unwrap());
    app.settings("offline", 1_500_000)?;
    idle(&app).await?;
    assert_eq!(app.progress()?["job"]["active"], false);
    let metered_before = app.plan_view()?["used"].as_u64().unwrap();
    let saved = fs::metadata(&partials[0].1)?.len() as usize;
    ensure!((1_100_000..payload[0].len()).contains(&saved));
    assert_eq!(app.job.lock().unwrap().flushed, saved as u64);
    ensure!(fs::read(&partials[0].1)? == payload[0][..saved]);
    assert_eq!(app.db.last()?["state"], "paused");
    let paused = app.db.report(app.db.last()?["seq"].as_i64().unwrap())?;
    assert_eq!(paused["files"][0]["state"], "paused");
    assert_eq!(paused["files"][1]["state"], "queued");
    assert_eq!(app.db.rate_history()?["files"], 0);
    assert!(app.start(ids.clone(), false).is_err());
    app.settings("restricted", 1_500_000)?;
    app.start(ids, false)?;
    idle(&app).await?;

    assert_eq!(
        app.db.last()?["state"],
        "complete",
        "{}",
        app.job.lock().unwrap().message
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec![(0, 0), (0, saved), (1, 100_011), (1, 100_011)]
    );
    for (i, (final_path, partial)) in partials.iter().enumerate() {
        ensure!(fs::read(final_path)? == payload[i] && !partial.exists());
    }
    let complete = app.db.report(app.db.last()?["seq"].as_i64().unwrap())?;
    assert_eq!(complete["files"][1]["retries"], 1);
    let speeds = app.db.rate_history()?;
    assert_eq!(speeds["files"], 2);
    assert_eq!(
        speeds["bytes"],
        payload[0].len() - saved + payload[1].len() - 100_011
    );
    let used = app.plan_view()?["used"].as_u64().unwrap();
    assert_eq!(
        used,
        metered_before + (payload[0].len() - saved + payload[1].len() - 100_011) as u64
    );
    ensure!(started.elapsed() >= Duration::from_secs(9));
    crate::backup::complete_fixture(&app).await?;
    crate::discover::queue_fixture(&app)?;
    exercise_providers(&app).await?;
    worker.abort();
    println!(
        "Resumed at {saved} bytes, retried HTTP 503, verified both files. {used} payload bytes metered in {:?}.",
        started.elapsed()
    );
    Ok(())
}

fn provider_routes(server: Router) -> Router {
    use axum::Json;
    use serde_json::json;
    server
        .route("/api/models/fixture/dual",get(||async{
            let files= ["p1","p2"].iter().enumerate().map(|(i,data)|{
                json!({"rfilename":format!("weights-{:05}-of-00002.gguf",i+1),"size":data.len(),
                    "lfs":{"sha256":hex::encode(Sha256::digest(data.as_bytes()))}})
            }).collect::<Vec<_>>();
            Json(json!({"id":"fixture/dual","sha":"a".repeat(40),"downloads":4621,"likes":16,"tags":["license:mit"],"siblings":files}))
        }))
        .route("/fixture/dual/resolve/{rev}/{name}",get(|Path((rev,name)):Path<(String,String)>|async move{
            assert_eq!(rev,"a".repeat(40));
            if name=="weights-00001-of-00002.gguf"{"p1"}else{"p2"}
        }))
        .route("/fixture/code/releases/download/v7/tool.zip",get(||async{
            sleep(Duration::from_millis(900)).await;
            StatusCode::NOT_FOUND
        }))
        .route("/repos/fixture/code",get(||async{Json(json!({"full_name":"fixture/code","id":201,"owner":{"login":"fixture","id":992},"fork":false,"archived":false}))}))
        .route("/repos/fixture/code/releases/latest",get(||async{Json(json!({
            "tag_name":"v7","draft":false,"prerelease":false,"html_url":"https://github.com/fixture/code/releases/tag/v7",
            "assets":[{"browser_download_url":"https://github.com/fixture/code/releases/download/v7/tool.zip","state":"uploaded",
               "name":"tool.zip","size":50,"digest":format!("sha256:{}","3".repeat(64))}]}))}))
        .route("/repos/fixture/code/security-advisories",get(||async{Json(json!([{"summary":"Example","severity":"high","ghsa_id":"sample"}]))}))
}

async fn exercise_providers(s: &Shared) -> Result<()> {
    use crate::discover::{cached, command, queue};
    use serde_json::json;
    let query = json!({"action":"release","source":"models","repo":"fixture/dual"});
    assert!(command(s, &query).await.is_err());
    s.settings("online", 0)?;
    assert!(command(s, &query).await.is_err());
    let mut query = query;
    query["approved"] = json!(true);
    let model = command(s, &query).await?;
    assert_eq!(model["options"].as_array().unwrap().len(), 1);
    let id = model["options"][0]["id"].as_str().unwrap().to_owned();
    use crate::locations::{edit as store_edit, root as storage_root};
    let drives = tempfile::tempdir()?;
    let first = drives.path().join("models");
    let second = drives.path().join("scratch");
    let register = |path: &std::path::Path| store_edit(s, json!({"op":"register","path":path}));
    assert!(register(&s.root.join("nested")).is_err());
    assert!(
        crate::locations::command(
            s,
            &json!({"action":"saveLocation","op":"register","path":first,"approved":true})
        )
        .is_err()
    );
    assert!(!first.exists());
    let a = register(&first)?["places"][1]["key"].clone();
    assert!(register(&first).is_err());
    assert!(register(&first.join("nested")).is_err());
    let places = register(&second)?;
    let b = places["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["path"] == json!(second))
        .unwrap()["key"]
        .clone();
    store_edit(s, json!({"op":"default","role":"Models","key":a}))?;
    assert!(store_edit(s, json!({"op":"forget","key":a})).is_err());
    let request = json!({"action":"addRelease","review":model["token"],"key":id});
    command(s, &request).await?;
    assert!(!s.job.lock().unwrap().active);
    let check = command(
        s,
        &json!({"action":"checkSource","source":"github","repo":"fixture/code","approved":true}),
    )
    .await?;
    assert_eq!(check["versions"][0]["tag"], "v7");
    let project = command(
        s,
        &json!({"action":"release","source":"github","repo":"fixture/code","approved":true}),
    )
    .await?;
    assert_eq!(project["advisories"][0]["severity"], "high");
    assert_eq!(project["sourceId"], "992/201");
    assert_eq!(project["continuity"]["stage"], "first");
    assert_eq!(project["options"].as_array().unwrap().len(), 1);
    let view = crate::trust::command(s, &json!({"action":"reviewDownload","ids":[id]}))?;
    assert_eq!(storage_root(s, &id)?, first);
    assert_eq!(view["storage"]["movable"], json!([id]));
    assert_eq!(view["storage"]["needed"][a.as_str().unwrap()], 4);
    assert_eq!(view["files"][0]["evidence"]["repo"], "fixture/dual");
    assert_eq!(view["checks"][&id]["level"], "caution");
    assert_eq!(view["checks"][&id]["reason"], "pending");
    assert_eq!(view["checks"][&id]["ready"], true);
    assert_eq!(view["checks"][&id]["community"]["downloads"], 4621);
    assert_eq!(view["checks"][&id]["community"]["stars"], 16);
    assert_eq!(cached(s)?["checks"][&id], view["checks"][&id]);
    let checks = crate::addition_checks::Inspections::read(s)?;
    let software: crate::catalog::Item = serde_json::from_value(project["options"][0].clone())?;
    let advisory = checks.check(s, &software, "verified")?;
    assert_eq!(advisory["level"], "caution");
    assert_eq!(advisory["reason"], "advisories");
    assert_eq!(advisory["reports"], 1);
    assert_eq!(advisory["ready"], false);
    assert!(!s.job.lock().unwrap().active);
    // An unlisted release must not strand the next approved model. This
    // fixture uses loopback for all provider requests and tiny scratch shards.
    let gh = &software.id;
    command(
        s,
        &json!({"action":"addRelease","review":project["token"],"key":gh}),
    )
    .await?;
    let edit = |op: &str, key: &str, before: &str, revision: u64| {
        crate::downloads::update(
            s,
            &json!({"op":op,"id":key,"before":before,"revision":revision}),
        )
    };
    let order: Vec<String> = serde_json::from_value(edit("move", gh, &id, 0)?["order"].clone())?;
    assert!(
        order
            .windows(2)
            .any(|pair| pair == [gh.as_str(), id.as_str()])
    );
    assert!(edit("later", gh, "", 0).is_err());
    assert_eq!(edit("later", gh, "", 1)?["later"][0], *gh);
    assert_eq!(edit("hide", gh, "", 2)?["hidden"][0], *gh);
    assert!(edit("hide", "wiki", "", 3).is_err());
    assert!(
        edit("restore", gh, "", 3)?["hidden"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let scoped = |only: bool| {
        crate::trust::command(
            s,
            &json!({"action":"reviewDownload","ids":[gh,id],"onlySelected":only}),
        )
    };
    let approve = |token: &serde_json::Value, only: bool| {
        crate::trust::command(
            s,
            &json!({"action":"fetch","ids":[gh,id],"onlySelected":only,"token":token,"approved":true}),
        )
    };
    s.settings("offline", 0)?;
    assert!(
        scoped(true)
            .and_then(|v| approve(&v["token"], true))
            .is_err()
    );
    s.settings("restricted", 0)?;
    assert!(s.start(vec![id.clone()], false).is_err());
    assert!(approve(&scoped(true)?["token"], false).is_err());
    assert!(approve(&scoped(false)?["token"], true).is_err());
    let stale = scoped(true)?;
    assert_eq!(stale["storage"]["needed"].as_object().unwrap().len(), 2);
    assert_eq!(storage_root(s, gh)?, s.root);
    store_edit(s, json!({"op":"assign","ids":[id],"key":b}))?;
    assert_eq!(storage_root(s, &id)?, second);
    assert!(approve(&stale["token"], true).is_err());
    store_edit(s, json!({"op":"default","role":"Models","key":"archive"}))?;
    store_edit(s, json!({"op":"forget","key":a}))?;
    assert!(first.is_dir());
    assert!(!s.job.lock().unwrap().active);
    let token = scoped(true)?["token"].clone();
    approve(&token, true)?;
    idle(s).await?;
    assert_eq!(
        cached(s)?["issues"][gh]["state"],
        "unavailable",
        "{}",
        s.job.lock().unwrap().message
    );
    assert_eq!(cached(s)?["checks"][&id]["level"], "passed");
    assert!(approve(&token, true).is_err());
    assert!(store_edit(s, json!({"op":"assign","ids":[id],"key":"archive"})).is_err());
    assert!(store_edit(s, json!({"op":"forget","key":b})).is_err());
    let moved = drives.path().join("reconnected");
    fs::rename(&second, &moved)?;
    fs::create_dir(&second)?;
    assert_eq!(cached(s)?["status"][&id], "disconnected");
    assert_eq!(cached(s)?["checks"][&id]["level"], "warning");
    assert!(storage_root(s, &id).is_err());
    assert!(scoped(true).is_err());
    assert!(store_edit(s, json!({"op":"reconnect","path":second,"key":b})).is_err());
    assert!(fs::read_dir(&second)?.next().is_none());
    assert_eq!(storage_root(s, gh)?, s.root);
    store_edit(s, json!({"op":"reconnect","path":moved,"key":b}))?;
    assert_eq!(cached(s)?["checks"][&id]["level"], "passed");
    assert!(!s.root.join("Additions/Models").join(&id).exists());
    // Hold just the slow source while its request is pending.
    approve(&scoped(true)?["token"], true)?;
    timeout(Duration::from_secs(5), async {
        while &s.job.lock().unwrap().current != gh {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    let seq = s.job.lock().unwrap().seq;
    crate::downloads::update(s, &json!({"op":"later","id":gh,"seq":seq,"revision":4}))?;
    idle(s).await?;
    let report = s.db.report(seq)?;
    assert_eq!(report["files"][0]["state"], "paused");
    assert_eq!(report["files"][1]["state"], "verified");
    assert_eq!(report["files"][2]["state"], "verified");
    assert!(approve(&scoped(true)?["token"], true).is_err());
    // A reboot may resume an authorized job only with that exact manifest.
    let ids = vec![gh.clone(), id.clone()];
    let hash = crate::locations::Registry::read(s)?
        .scope(&ids, crate::downloads::scope(&ids, &queue(s)?)?)?;
    let stale = s.db.begin_download("fetch", &ids, false, Some("stale"))?;
    assert!(s.recover_interrupted().is_err());
    s.db.end(stale, "paused")?;
    s.db.begin_download("fetch", &ids, false, Some(&hash))?;
    s.recover_interrupted()?;
    idle(s).await?;
    assert_eq!(s.db.last()?["state"], "paused");
    assert_eq!(cached(s)?["checks"][&id]["level"], "passed");
    let rev = || -> Result<u64> { Ok(crate::downloads::Layout::read(s)?.revision) };
    edit("restore", gh, "", rev()?)?;
    let abandoned = scoped(true)?["token"].clone();
    edit("move", gh, &id, rev()?)?;
    assert!(approve(&abandoned, true).is_err());
    // Individual pause survives an unrelated job, cancellation of the review
    // and a recovered batch. Fresh approval is required to release it.
    approve(&scoped(true)?["token"], true)?;
    let seq = s.job.lock().unwrap().seq;
    crate::downloads::update(
        s,
        &json!({"op":"pause","id":gh,"seq":seq,"revision":rev()?}),
    )?;
    idle(s).await?;
    assert_eq!(cached(s)?["layout"]["paused"], json!([gh]));
    assert_eq!(s.db.report(seq)?["files"][0]["state"], "paused");
    let _cancelled = scoped(true)?;
    assert_eq!(cached(s)?["layout"]["paused"], json!([gh]));
    s.db.begin_download("fetch", &ids, true, Some(&hash))?;
    s.recover_interrupted()?;
    idle(s).await?;
    assert_eq!(cached(s)?["layout"]["paused"], json!([gh]));
    approve(&scoped(true)?["token"], true)?;
    idle(s).await?;
    assert!(crate::downloads::Layout::read(s)?.paused.is_empty());
    assert!(command(s, &query).await.is_err());
    s.settings("online", 0)?;
    let view = crate::trust::command(
        s,
        &json!({"action":"reviewDownload","ids":[id],"onlySelected":true}),
    )?;
    crate::trust::command(
        s,
        &json!({"action":"fetch","ids":[id],"onlySelected":true,"approved":true,"token":view["token"]}),
    )?;
    idle(s).await?;
    assert!(command(s, &query).await.is_err());
    s.settings("online", 0)?;

    assert_eq!(
        s.db.last()?["state"],
        "complete",
        "{}",
        s.job.lock().unwrap().message
    );
    let q = queue(s)?;
    let added = q.iter().find(|x| x.id == id).unwrap();
    assert_eq!(added.files.len(), 2);
    let f = added.files[0].paths(&storage_root(s, &id)?)?.0;
    let g = added.files[1].paths(&storage_root(s, &id)?)?.0;
    assert_eq!(f.parent(), g.parent());
    assert_eq!(fs::read(f)?, b"p1");
    assert_eq!(fs::read(g)?, b"p2");
    s.settings("offline", 0)?;
    assert_eq!(cached(s)?["status"][&id], "verified");
    assert_eq!(cached(s)?["checks"][&id]["level"], "passed");
    // A replaced shard, stale evidence, and a mismatched same-version review
    // must never keep a green signal, even after a previous successful check.
    let mut stale = crate::addition_checks::Inspections::read(s)?;
    stale.observations = json!([]);
    let outdated = stale.check(s, added, "queued")?;
    assert_eq!(outdated["ready"], false);
    assert!(outdated["community"]["downloads"].is_null());
    assert_eq!(stale.check(s, added, "verified")?["source"], "outdated");
    stale.reviews = json!([]);
    assert_eq!(stale.check(s, added, "verified")?["level"], "caution");
    let mut changed = model.clone();
    changed["options"][0]["files"][1]["digest"] = json!("0".repeat(64));
    stale.reviews = json!([changed]);
    assert_eq!(stale.check(s, added, "verified")?["level"], "warning");
    assert_eq!(stale.check(s, added, "queued")?["ready"], false);
    let check = crate::provenance::inspect(&s.db, &changed, added.files.iter())?;
    assert_eq!(check["stage"], "blocked");
    s.db.put("reviews", "[]")?;
    let view = crate::trust::command(s, &json!({"action":"reviewDownload","ids":[id]}))?;
    assert_eq!(view["checks"][&id]["level"], "warning");
    assert_eq!(view["checks"][&id]["reason"], "source");
    let denied = crate::trust::command(
        s,
        &json!({"action":"fetch","ids":[id],"token":view["token"],"approved":true}),
    )
    .unwrap_err();
    assert!(denied.to_string().contains("Addition blocked"));
    s.settings("online", 0)?;
    let rejected = s.start(vec![id.clone()], false).unwrap_err();
    assert!(rejected.to_string().contains("Source conflict"));
    assert!(!s.job.lock().unwrap().active);
    command(s, &query).await?;
    assert_eq!(cached(s)?["checks"][&id]["level"], "passed");
    // Check the second synthetic shard. A matching hash must not suppress a bad header.
    let a = &added.files[1];
    let check = crate::security::command(
        s,
        &json!({"action":"checkHeader","id":id,"index":1,
        "path":a.path,"source":a.url,"digest":a.digest}),
    )?;
    assert_eq!(check["format"], "mismatch");
    let view = crate::trust::command(s, &json!({"action":"fileEvidence","ids":[id]}))?;
    assert_eq!(view["checks"][&id]["reason"], "local");
    assert_eq!(view["checks"][&id]["level"], "warning");
    assert_eq!(view["files"][1]["security"]["hold"], true);
    assert!(view["files"][0]["security"].is_null());
    let path = added.files[1].paths(&storage_root(s, &id)?)?.0;
    s.db.mark(
        &added.files[1].path,
        crate::catalog::stamp(&path.metadata()?),
        false,
    )?;
    assert_eq!(cached(s)?["checks"][&id]["level"], "warning");
    s.settings("offline", 0)?;
    assert!(command(s, &request).await.is_err());
    assert_eq!(s.catalog.files().count(), 325);
    Ok(())
}

pub(crate) fn fixture(
    root: std::path::PathBuf,
    catalog: Catalog,
    db: Store,
    port: u16,
) -> Result<Shared> {
    let app = Arc::new(Vault {
        fixture_port: Some(port),
        approval: Default::default(),
        security_permit: Default::default(),
        location_review: Default::default(),
        backup_review: Default::default(),
        restore_review: Default::default(),
        lookup_permit: Default::default(),
        github_permit: Default::default(),
        launcher: Default::default(),
        plan: Default::default(),
        meter: Default::default(),
        scheduled: Default::default(),
        root,
        catalog,
        db,
        preview: false,
        temporary: false,
        origin: String::new(),
        online: AtomicU64::new(1),
        cap: AtomicU64::new(1_500_000),
        token: String::new(),
        exit: Default::default(),
        pause: Default::default(),
        job: Default::default(),
        diagnosing: Default::default(),
        throttle: Mutex::new(Instant::now()),
        gate: Default::default(),
        epochs: Default::default(),
        client: reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        performance: Mutex::new(crate::performance::Performance::new(Default::default())?),
        legacy: Mutex::new((0, Instant::now(), 0)),
    });

    Ok(app)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ordered_windows_and_recovery() -> Result<()> {
    use crate::{
        catalog::PIECE,
        performance::{Performance, Profile},
    };
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    fs::create_dir(root.join("Kit"))?;
    fs::create_dir(root.join("Library"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let data = Arc::new(
        (0..(9 * PIECE + 321))
            .map(|i| ((i / PIECE * 37 + i) % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let mut catalog = Catalog::open()?;
    let ids: Vec<String> = ["rg", "books", "wiki"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut paths = Vec::new();
    let hash = hex::encode(Sha256::digest(&*data));
    for (i, id) in ids.iter().enumerate() {
        let item = catalog.items.iter_mut().find(|x| &x.id == id).unwrap();
        item.bytes = data.len() as u64;
        let f = Asset {
            path: format!("Library/window{i}.bin"),
            size: item.bytes,
            method: "sha256".into(),
            digest: hash.clone(),
            url: format!("https://github.com/fixture/test/{i}"),
        };
        paths.push(f.paths(&root)?);
        item.files = vec![f];
    }
    let saved = 97usize;
    fs::write(&paths[0].1, &data[..saved])?;
    let peak = Arc::new(AtomicUsize::new(0));
    let live = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (stats, log, payload) = (peak.clone(), seen.clone(), data.clone());
    let server = Router::new().route(
        "/fixture/test/{i}",
        get(move |Path(i): Path<usize>, headers: HeaderMap| {
            let (live, peak, log, data) =
                (live.clone(), stats.clone(), log.clone(), payload.clone());
            async move {
                let (a, b) = headers.get(header::RANGE).map_or((0, data.len()), |h| {
                    let (a, b) = h
                        .to_str()
                        .unwrap()
                        .strip_prefix("bytes=")
                        .unwrap()
                        .split_once('-')
                        .unwrap();
                    (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap() + 1)
                });
                log.lock().unwrap().push((i, a, b));
                if i == 1 {
                    return Response::builder()
                        .status(200)
                        .body(Body::from(data.to_vec()))
                        .unwrap();
                }
                peak.fetch_max(live.fetch_add(1, SeqCst) + 1, SeqCst);
                // Later ranges complete first. A deliberately incorrect Content-Range
                // must trigger a safe single connection retry from the written offset.
                sleep(Duration::from_millis(if a == saved + PIECE as usize {
                    150
                } else {
                    30
                }))
                .await;
                live.fetch_sub(1, SeqCst);
                let bad = i == 2 && a == PIECE as usize && b < data.len();
                let from = if bad { a + 1 } else { a };
                let body = if bad {
                    vec![255u8; b - a]
                } else {
                    data[a..b].to_vec()
                };
                Response::builder()
                    .status(206)
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {from}-{}/{}", b - 1, data.len()),
                    )
                    .body(Body::from(body))
                    .unwrap()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let app = fixture(root, catalog, db, port)?;
    let profile = Profile {
        connections: 3,
        checks: 2,
        readers: 2,
    };
    app.tune(profile)?;
    assert_eq!(Performance::load(&app.db)?.profile, profile);
    app.settings("restricted", 0)?;
    app.start(ids.clone(), false)?;
    assert!(app.tune(Profile::default()).is_err());
    assert!(crate::diagnostics::run(&app, crate::diagnostics::DriveTest::Off).is_err());
    idle(&app).await?;
    assert_eq!(
        app.db.last()?["state"],
        "complete",
        "{}",
        app.job.lock().unwrap().message
    );
    assert_eq!(peak.load(SeqCst), 3);
    let calls = seen.lock().unwrap().clone();
    assert_eq!(calls[0], (0, saved, saved + PIECE as usize));
    assert_eq!(calls.iter().filter(|v| v.0 == 1).count(), 1);
    assert!(calls.contains(&(2, PIECE as usize, data.len())));
    for (d, t) in &paths {
        assert!(!t.exists());
        assert_eq!(hex::encode(Sha256::digest(fs::read(d)?)), hash);
    }
    worker.abort();
    // A killed job finished one file. A fresh manual run must never reuse it.
    app.settings("offline", 0)?;
    // The test enters the worker directly to simulate loss of the process.
    // Normal start_locked clears a previous network-mode pause before dispatch.
    app.pause.store(false, SeqCst);
    app.db.begin("verify", &ids, false)?;
    let first = &app.catalog.item(&ids[0])?.files[0];
    *app.job.lock().unwrap() = Default::default();
    crate::verification::run(&app, &[(&ids[0], first)])?;
    app.start_locked(ids.clone(), true, false, true)?;
    idle(&app).await?;
    {
        let j = app.job.lock().unwrap();
        assert_eq!(j.reused, 1);
        assert_eq!(j.index, 3);
        assert_eq!(j.checked, 3 * data.len() as u64);
        assert_eq!(j.readers.len(), 2);
        assert!(!j.error);
    }
    let mut altered = data.to_vec();
    altered[77] ^= 1;
    fs::write(&paths[0].0, altered)?;
    app.start(ids, true)?;
    idle(&app).await?;
    let j = app.job.lock().unwrap();
    assert!(j.error);
    assert_eq!(j.reused, 0);
    assert_eq!(j.index, 3);
    assert_eq!(j.checked, j.limit);
    println!(
        "Verified ordered parallel ranges, ignored-range fallback, incorrect range rejection and recovery across {} readers.",
        j.readers.len()
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kiwix_saved_blocks_and_mirrors() -> Result<()> {
    use crate::catalog::{PIECE, Pieces};
    use sha1::Sha1;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    fs::create_dir(root.join("Kit"))?;
    fs::create_dir(root.join("Library"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut catalog = Catalog::open()?;
    let len = PIECE as usize;
    let data = Arc::new(vec![47u8; 7 * len + 17]);
    let digest = hex::encode(Sha256::digest(&*data));
    let table: Vec<u8> = data
        .chunks(len)
        .flat_map(|chunk| Sha1::digest(chunk).to_vec())
        .collect();
    let offset = 4 * len + 301;
    let mut paths = vec![];
    for (i, id) in ["books", "wiki"].iter().enumerate() {
        let item = catalog.items.iter_mut().find(|it| it.id == *id).unwrap();
        item.bytes = data.len() as u64;
        let f = Asset {
            path: format!("Library/partial{i}.zim"),
            size: item.bytes,
            method: "sha256".into(),
            digest: digest.clone(),
            url: format!("https://github.com/fixture/saved/{i}"),
        };
        let (d, p) = f.paths(&root)?;
        let mut prefix = data[..offset].to_vec();
        if i == 1 {
            prefix[2 * len + 10] ^= 1;
        }
        fs::write(&p, &prefix)?;
        paths.push((d, p, prefix));
        catalog.pieces.insert(
            f.filename().into(),
            Pieces {
                sha256: digest.clone(),
                offset: 0,
                length: table.len(),
                fixture: Some(table.clone()),
                mirrors: ["slow", "bad", "good"]
                    .iter()
                    .map(|m| format!("https://github.com/fixture/mirror/{i}/{m}"))
                    .collect(),
            },
        );
        item.files = vec![f];
    }
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    let server = Router::new().route(
        "/fixture/mirror/{i}/{mirror}",
        get(
            move |Path((i, mirror)): Path<(usize, String)>, headers: HeaderMap| {
                let seen = seen.clone();
                let data = data.clone();
                async move {
                    let (a, b) = headers[header::RANGE]
                        .to_str()
                        .unwrap()
                        .strip_prefix("bytes=")
                        .unwrap()
                        .split_once('-')
                        .unwrap();
                    let a = a.parse::<usize>().unwrap();
                    let b = b.parse::<usize>().unwrap() + 1;
                    seen.lock().unwrap().push((i, mirror.clone(), a));
                    if mirror == "slow" || i == 1 {
                        sleep(Duration::from_secs(25)).await
                    }
                    if mirror == "good" {
                        sleep(Duration::from_millis(80)).await
                    }
                    let mut bytes = data[a..b].to_vec();
                    if mirror == "bad" {
                        bytes[0] ^= 1;
                    }
                    Response::builder()
                        .status(206)
                        .header(
                            header::CONTENT_RANGE,
                            format!("bytes {a}-{}/{}", b - 1, data.len()),
                        )
                        .body(Body::from(bytes))
                        .unwrap()
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let app = fixture(root, catalog, db, port)?;
    app.settings("restricted", 0)?;
    let start = Instant::now();
    app.start(vec!["books".to_owned()], false)?;
    timeout(Duration::from_secs(11), idle(&app)).await??;
    assert!(!app.job.lock().unwrap().error);
    assert_eq!(hex::encode(Sha256::digest(fs::read(&paths[0].0)?)), digest);
    let calls = requests.lock().unwrap().clone();
    assert!(calls.iter().any(|(_, m, at)| m == "slow" && *at == offset));
    assert!(calls.iter().any(|(_, m, at)| m == "good" && *at == 5 * len));
    assert!(calls.iter().all(|(_, _, at)| *at >= offset));
    println!(
        "Resumed after {offset} bytes with a stalled mirror and a corrupt mirror in {:?}.",
        start.elapsed()
    );
    app.start(vec!["wiki".to_owned()], false)?;
    timeout(Duration::from_secs(10), idle(&app)).await??;
    assert!(
        app.job
            .lock()
            .unwrap()
            .message
            .contains("Kiwix block mismatch at byte 8388608")
    );
    assert!(!paths[1].0.exists());
    assert_eq!(fs::read(&paths[1].1)?, paths[1].2);
    worker.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn isolated_source_errors_and_job_report() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    fs::create_dir(root.join("Kit"))?;
    fs::create_dir(root.join("Library"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut catalog = Catalog::open()?;
    let mut ids = vec![];
    let mut paths = vec![];
    for (i, item) in catalog
        .items
        .iter_mut()
        .filter(|x| x.files.len() == 1)
        .take(10)
        .enumerate()
    {
        ids.push(item.id.clone());
        item.bytes = 4;
        let f = Asset {
            path: format!("Library/report{i}.bin"),
            size: 4,
            method: "sha256".into(),
            digest: hex::encode(Sha256::digest(b"data")),
            url: format!("https://github.com/fixture/source/{i}"),
        };
        paths.push(f.paths(&root)?);
        item.files = vec![f];
    }
    let example = &catalog.item(&ids[8])?.files[0];
    catalog.pieces.insert(
        example.filename().into(),
        crate::catalog::Pieces {
            sha256: example.digest.clone(),
            offset: 0,
            length: 20,
            fixture: Some(vec![0; 20]),
            mirrors: vec![
                "https://github.com/fixture/source/4".into(),
                "https://github.com/fixture/source/5".into(),
            ],
        },
    );
    fs::write(&paths[0].1, b"da")?;
    fs::write(&paths[1].0, b"data")?;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let server = Router::new().route(
        "/fixture/source/{i}",
        get(move |Path(i): Path<usize>| {
            let calls = seen.clone();
            async move {
                calls.lock().unwrap().push(i);
                match i {
                    0 | 3 | 4 | 5 => (StatusCode::NOT_FOUND, ""),
                    6 => (StatusCode::OK, "oops"),
                    7 => (StatusCode::TOO_MANY_REQUESTS, ""),
                    1 => (StatusCode::REQUEST_TIMEOUT, ""),
                    _ => (StatusCode::OK, "data"),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let app = fixture(root, catalog, db, port)?;
    app.start(ids[..3].to_vec(), false)?;
    idle(&app).await?;
    let first = app.db.last()?["seq"].as_i64().unwrap();
    let report = app.db.report(first)?;
    assert_eq!(report["state"], "error");
    let files = &report["files"];
    assert_eq!(files[0]["state"], "unavailable");
    assert!(files[0]["note"].as_str().unwrap().contains("404"));
    assert_eq!(files[1]["state"], "existing");
    assert_eq!(files[2]["state"], "verified");
    assert_eq!(fs::read(&paths[0].1)?, b"da");
    assert_eq!(fs::read(&paths[2].0)?, b"data");
    assert_eq!(*calls.lock().unwrap(), vec![0, 2]);
    app.start(ids[3..7].to_vec(), false)?;
    idle(&app).await?;
    assert_eq!(*calls.lock().unwrap(), vec![0, 2, 3, 4, 5]);
    let seq = app.db.last()?["seq"].as_i64().unwrap();
    assert_eq!(app.db.report(seq)?["files"][3]["state"], "queued");
    for i in [7, 6] {
        app.start(vec![ids[i].clone(), ids[3].clone()], false)?;
        idle(&app).await?;
        let seq = app.db.last()?["seq"].as_i64().unwrap();
        let result = app.db.report(seq)?;
        assert_eq!(result["files"][0]["state"], "stopped");
        assert_eq!(result["files"][1]["state"], "queued");
    }
    assert_eq!(*calls.lock().unwrap(), vec![0, 2, 3, 4, 5, 7, 6]);
    assert_eq!(fs::read(&paths[6].1)?, b"oops");
    assert!(!paths[6].0.exists());
    app.start(ids[8..10].to_vec(), false)?;
    idle(&app).await?;
    let seq = app.db.last()?["seq"].as_i64().unwrap();
    let mirrors = app.db.report(seq)?;
    assert_eq!(mirrors["files"][0]["state"], "unavailable");
    assert_eq!(mirrors["files"][1]["state"], "verified");
    assert_eq!(fs::read(&paths[9].0)?, b"data");
    app.start(ids[..3].to_vec(), true)?;
    idle(&app).await?;
    let seq = app.db.last()?["seq"].as_i64().unwrap();
    let checked = app.db.report(seq)?;
    assert_eq!(checked["files"][0]["state"], "absent");
    assert_eq!(checked["files"][2]["state"], "verified");
    assert_eq!(app.db.report(first)?, report);
    let disk_timeout = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::TimedOut));
    assert!(!crate::net::network_timeout(&disk_timeout));
    let transport_timeout = timeout(Duration::from_millis(1), std::future::pending::<()>())
        .await
        .unwrap_err();
    assert!(crate::net::network_timeout(
        &anyhow::Error::new(transport_timeout).context("transport")
    ));
    // A timeout after five retries must leave the partial and continue the
    // next independent approved transfer. This test server is loopback-only.
    fs::remove_file(&paths[1].0)?;
    fs::write(&paths[1].1, b"da")?;
    fs::remove_file(&paths[2].0)?;
    app.start(ids[1..3].to_vec(), false)?;
    idle(&app).await?;
    let after = app.db.report(app.db.last()?["seq"].as_i64().unwrap())?;
    assert_eq!(after["files"][0]["retries"], 5);
    assert_eq!(after["files"][0]["state"], "stopped");
    assert_eq!(
        crate::downloads::issues(&app)?[&ids[1]]["reason"],
        "timeout"
    );
    assert_eq!(after["files"][1]["state"], "verified");
    assert_eq!(fs::read(&paths[1].1)?, b"da");
    assert_eq!(fs::read(&paths[2].0)?, b"data");
    let reopened = Store::open(&app.root.join("test.sqlite"), &app.catalog)?;
    assert_eq!(reopened.report(first)?, report);
    worker.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn recover_missing_without_replacing_files() -> Result<()> {
    use crate::recovery::{command, inventory, repair_asset};
    use serde_json::json;
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_owned();
    fs::create_dir(root.join("Kit"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut catalog = Catalog::open()?;
    let data = vec![34u8; 5_600_123];
    let f = Asset {
        path: "Library/recovery.bin".into(),
        size: data.len() as u64,
        url: "https://github.com/fixture/restore".into(),
        digest: hex::encode(Sha256::digest(&data)),
        method: "sha256".into(),
    };
    catalog.items[0].files[0] = f.clone();
    let (original, part) = f.paths(&root)?;
    let copy = repair_asset(&f);
    let (source, unfinished) = copy.paths(&root)?;
    fs::create_dir_all(source.parent().unwrap())?;
    fs::create_dir_all(original.parent().unwrap())?;
    let staging = original.with_file_name("recovery.bin.vaultcopy");
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let app = fixture(root, catalog, db, 1)?;
    app.settings("offline", 0)?;
    let request = json!({"action":"restoreReview","index":0});
    fs::write(&unfinished, &data[..123])?;
    assert_eq!(inventory(&app)?["rows"][0]["repair"], "partial");
    assert!(command(&app, &request).is_err());
    fs::rename(&unfinished, &source)?;
    assert_eq!(inventory(&app)?["rows"][0]["repair"], "conflict");
    fs::write(&source, &data)?;
    assert_eq!(inventory(&app)?["rows"][0]["repair"], "present");
    assert!(command(&app, &request).is_err());
    app.start(vec!["restore:0".into()], true)?;
    idle(&app).await?;
    assert_eq!(inventory(&app)?["rows"][0]["repair"], "verified");
    assert_eq!(inventory(&app)?["rows"][0]["original"]["state"], "missing");
    let plan = command(&app, &request)?;
    let mut submit =
        json!({"action":"restoreMissing","index":0,"token":plan["token"],"confirm":false});
    assert!(command(&app, &submit).is_err());
    submit["confirm"] = json!(true);
    fs::write(&part, b"legacy")?;
    assert!(command(&app, &submit).is_err());
    assert_eq!(fs::read(&part)?, b"legacy");
    fs::rename(&part, &original)?;
    assert!(command(&app, &submit).is_err());
    assert_eq!(fs::read(&original)?, b"legacy");
    fs::rename(&original, app.root.join("test-original"))?;
    fs::write(&staging, b"wrong")?;
    assert!(command(&app, &submit).is_err());
    submit["token"] = command(&app, &request)?["token"].clone();
    command(&app, &submit)?;
    idle(&app).await?;
    assert!(app.job.lock().unwrap().error);
    assert!(!original.exists());
    assert_eq!(fs::read(&staging)?, b"wrong");
    fs::write(&staging, &data[..321])?;
    let plan = command(&app, &request)?;
    assert_eq!(plan["needed"], data.len() - 321);
    submit["token"] = plan["token"].clone();
    command(&app, &submit)?;
    idle(&app).await?;
    assert!(!app.job.lock().unwrap().error);
    assert_eq!(fs::read(&original)?, data);
    assert_eq!(fs::read(&source)?, data);
    assert!(!staging.exists());
    assert_eq!(inventory(&app)?["rows"][0]["original"]["state"], "verified");
    assert!(command(&app, &submit).is_err());
    assert_eq!(app.plan_view()?["used"], 0);
    assert_eq!(app.db.last()?["kind"], "verify");
    Ok(())
}

// Start a disposable copy of this test executable. Its only server is the
// parent's loopback range fixture. Process exit skips normal worker cleanup.
fn crash_catalog(data: &[u8]) -> Result<Catalog> {
    let mut catalog = Catalog::open()?;
    let item = catalog.items.iter_mut().find(|i| i.id == "rg").unwrap();
    assert_eq!(item.files.len(), 1);
    item.bytes = data.len() as u64;
    item.files[0] = Asset {
        path: "Library/outage.bin".into(),
        url: "https://github.com/fixture/outage".into(),
        size: item.bytes,
        method: "sha256".into(),
        digest: hex::encode(Sha256::digest(data)),
    };
    Ok(catalog)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn download_crash_and_explicit_hold() -> Result<()> {
    use crate::catalog::PIECE;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let bytes = Arc::new(vec![33; (4 * PIECE + 25) as usize]);
    if let Ok(port) = std::env::var("OV_FIXTURE_CRASH_PORT") {
        let root = std::env::current_dir()?.canonicalize()?;
        ensure!(
            root.parent() == Some(std::env::temp_dir().canonicalize()?.as_path())
                && root
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("ov-interrupt-")
        );
        ensure!(root.join("Kit/catalog.json").is_file() && !root.join("state.sqlite").exists());
        let catalog = crash_catalog(&bytes)?;
        let db = Store::open(&root.join("state.sqlite"), &catalog)?;
        let app = fixture(root, catalog, db, port.parse()?)?;
        app.settings("restricted", 0)?;
        app.start(vec!["rg".into()], false)?;
        timeout(Duration::from_secs(12), async {
            while app.job.lock().unwrap().checked < PIECE {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        if std::env::var("OV_FIXTURE_HOLD")? == "true" {
            app.hold()?;
        }
        std::process::exit(73);
    }
    for hold in [false, true] {
        let dir = tempfile::Builder::new().prefix("ov-interrupt-").tempdir()?;
        let root = dir.path().to_owned();
        fs::create_dir(root.join("Kit"))?;
        fs::write(
            root.join("Kit/catalog.json"),
            include_bytes!("../assets/catalog.json"),
        )?;
        let stall = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (freeze, logged, data) = (stall.clone(), calls.clone(), bytes.clone());
        let server = Router::new().route(
            "/fixture/outage",
            get(move |h: HeaderMap| {
                let (freeze, logged, data) = (freeze.clone(), logged.clone(), data.clone());
                async move {
                    let (a, b) = h[header::RANGE]
                        .to_str()
                        .unwrap()
                        .strip_prefix("bytes=")
                        .unwrap()
                        .split_once('-')
                        .unwrap();
                    let a: usize = a.parse().unwrap();
                    let b: usize = b.parse().unwrap();
                    if freeze.load(SeqCst) && a > 0 {
                        sleep(Duration::from_secs(20)).await;
                    }
                    logged.lock().unwrap().push(a);
                    Response::builder()
                        .status(206)
                        .header(
                            header::CONTENT_RANGE,
                            format!("bytes {a}-{b}/{}", data.len()),
                        )
                        .body(Body::from(data[a..=b].to_vec()))
                        .unwrap()
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
        let mut command = std::process::Command::new(std::env::current_exe()?);
        command
            .current_dir(&root)
            .args([
                "--exact",
                "transfer_test::download_crash_and_explicit_hold",
                "--nocapture",
            ])
            .env("OV_FIXTURE_CRASH_PORT", port.to_string())
            .env("OV_FIXTURE_HOLD", hold.to_string());
        let output = tokio::task::spawn_blocking(move || command.output()).await??;
        ensure!(
            output.status.code() == Some(73),
            "Child ended unexpectedly: {output:?}"
        );
        let catalog = crash_catalog(&bytes)?;
        let (finished, part) = catalog.item("rg")?.files[0].paths(&root)?;
        assert!(!finished.exists());
        assert_eq!(fs::read(&part)?, bytes[..PIECE as usize]);
        let db = Store::open(&root.join("state.sqlite"), &catalog)?;
        assert_eq!(db.last()?["state"], if hold { "paused" } else { "running" });
        assert_eq!(db.get("mode")?.as_deref(), Some("restricted"));
        let app = fixture(root, catalog, db, port)?;
        app.cap.store(0, SeqCst);
        stall.store(false, SeqCst);
        app.recover_interrupted()?;
        if hold {
            assert!(!app.job.lock().unwrap().active);
            assert_eq!(app.db.last()?["state"], "paused");
            assert_eq!(calls.lock().unwrap().as_slice(), &[0]);
            app.start(vec!["rg".into()], false)?;
        }
        idle(&app).await?;
        assert_eq!(
            app.db.last()?["state"],
            "complete",
            "{}",
            app.job.lock().unwrap().message
        );
        assert_eq!(calls.lock().unwrap().as_slice(), &[0, PIECE as usize]);
        assert_eq!(fs::read(&finished)?, *bytes);
        assert!(!part.exists());
        assert_eq!(
            app.db.history()?[1]["state"],
            if hold { "paused" } else { "interrupted" }
        );
        server.abort();
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_only_unchanged_files_and_report_disappearances() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    fs::create_dir(root.join("Kit"))?;
    fs::create_dir(root.join("Library"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut catalog = Catalog::open()?;
    let ids = vec!["rg".to_string(), "books".to_string(), "wiki".to_string()];
    for id in &ids {
        let it = catalog.items.iter_mut().find(|it| it.id == *id).unwrap();
        assert_eq!(it.files.len(), 1);
        it.bytes = 4;
        let f = &mut it.files[0];
        f.size = 4;
        f.path = format!("Library/{id}.bin");
        f.digest = hex::encode(Sha256::digest(b"good"));
        f.method = "sha256".into();
        fs::write(f.paths(&root)?.0, b"good")?;
    }
    let path = root.join("test.sqlite");
    let db = Store::open(&path, &catalog)?;
    let app = fixture(root.clone(), catalog, db, 1)?;
    let seq = app.db.begin("verify", &ids, false)?;
    app.job.lock().unwrap().seq = seq;
    let files: Vec<_> = ids
        .iter()
        .map(|id| (id, &app.catalog.item(id).unwrap().files[0]))
        .collect();
    app.db.plan_files(
        seq,
        &files
            .iter()
            .map(|(id, f)| (id.as_str(), *f, "queued"))
            .collect::<Vec<_>>(),
        true,
    )?;
    crate::verification::run(&app, &files[..2])?;
    app.db.end(seq, "paused")?;
    assert_eq!(
        app.db.last()?["scan"],
        serde_json::json!({"files":2,"bytes":8})
    );
    // Replace the second file and keep the old one to guarantee a new identity.
    fs::rename(
        root.join("Library/books.bin"),
        root.join("Library/previous.bin"),
    )?;
    fs::write(root.join("Library/books.bin"), b"oops")?;
    app.settings("offline", 0)?;
    app.recover_interrupted()?;
    assert!(!app.job.lock().unwrap().active);
    assert!(app.resume_scan(seq + 1, ids.clone()).is_err());
    assert!(
        app.resume_scan(seq, ids.iter().rev().cloned().collect())
            .is_err()
    );
    app.resume_scan(seq, ids.clone())?;
    idle(&app).await?;
    assert!(app.job.lock().unwrap().error);
    assert_eq!(app.job.lock().unwrap().reused, 1);
    let report = app.db.report(app.db.last()?["seq"].as_i64().unwrap())?;
    assert_eq!(report["files"][1]["state"], "damaged");
    assert_eq!(report["files"][2]["state"], "verified");
    assert!(app.resume_scan(seq, ids.clone()).is_err());
    fs::write(root.join("Library/books.bin"), b"good")?;
    let before = app.db.checks()?["recent"].as_array().unwrap().len();
    app.check_changes(ids.clone())?;
    idle(&app).await?;
    assert!(!app.job.lock().unwrap().error);
    assert_eq!(app.job.lock().unwrap().reused, 2);
    assert_eq!(app.job.lock().unwrap().saved_reads, 8);
    assert_eq!(
        app.db.checks()?["recent"].as_array().unwrap().len(),
        before + 1
    );
    app.start(ids.clone(), true)?;
    idle(&app).await?;
    assert_eq!(app.job.lock().unwrap().reused, 0);
    assert_eq!(
        app.db.checks()?["recent"].as_array().unwrap().len(),
        before + 4
    );
    let seq = app.db.begin("verify", &ids, false)?;
    app.db.plan_files(
        seq,
        &files
            .iter()
            .map(|(id, f)| (id.as_str(), *f, "queued"))
            .collect::<Vec<_>>(),
        true,
    )?;
    app.db.end(seq, "paused")?;
    fs::rename(
        root.join("Library/wiki.bin"),
        root.join("Library/moved.bin"),
    )?;
    app.resume_scan(seq, ids.clone())?;
    idle(&app).await?;
    assert!(app.job.lock().unwrap().message.contains("disappeared"));
    assert_eq!(app.job.lock().unwrap().reused, 0);
    let report = app.db.report(app.db.last()?["seq"].as_i64().unwrap())?;
    assert_eq!(report["files"][2]["state"], "stopped");
    assert_eq!(app.plan_view()?["used"], 0);
    Ok(())
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn checked_launch_rejects_stale_and_tampered_inputs() -> Result<()> {
    use crate::launcher::command;
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    fs::create_dir(root.join("Kit"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let mut c = Catalog::open()?;
    for id in ["tiny", "llama-win"] {
        let item = c.items.iter_mut().find(|x| x.id == id).unwrap();
        let f = &mut item.files[0];
        f.size = 5;
        let (p, _) = f.paths(&root)?;
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, b"wrong")?;
    }
    let db = Store::open(&root.join("test.sqlite"), &c)?;
    let app = fixture(root, c, db, 1)?;
    app.settings("offline", 0)?;
    let req = json!({"action":"reviewModel","id":"tiny","backend":"cpu"});
    let old = command(&app, &req)?;
    let valid = command(&app, &req)?;
    let mut launch = json!({"action":"startModel","id":"tiny","backend":"cpu","consent":true,"token":old["token"]});
    assert!(command(&app, &launch).is_err());
    launch["token"] = valid["token"].clone();
    launch["backend"] = json!("vulkan");
    assert!(command(&app, &launch).is_err());
    launch["backend"] = json!("cpu");
    launch["consent"] = json!(false);
    assert!(command(&app, &launch).is_err());
    launch["consent"] = json!(true);
    command(&app, &launch)?;
    timeout(Duration::from_secs(6), async {
        while app.launcher.snapshot()["active"] == true {
            sleep(Duration::from_millis(20)).await
        }
    })
    .await?;
    let final_state = app.launcher.snapshot();
    assert_eq!(final_state["phase"], "error");
    assert!(
        final_state["message"].as_str().unwrap().contains("SHA-256"),
        "{final_state}"
    );
    assert!(command(&app, &launch).is_err());
    assert!(app.db.last()?.is_null());
    assert_eq!(app.plan_view()?["used"], 0);
    Ok(())
}

#[test]
fn shared_response_ceiling_survives_unclean_exit_and_allows_local_checks() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let make = || -> Result<Shared> {
        let catalog = Catalog::open()?;
        let db = Store::open(&tmp.path().join("meter.sqlite"), &catalog)?;
        fixture(tmp.path().into(), catalog, db, 1)
    };
    let app = make()?;
    assert!(app.set_ceiling(5).is_err());
    app.set_ceiling(100_000_000)?;
    app.account(97_000_000)?;
    assert!(!app.at_limit()?);
    drop(app);
    let app = make()?;
    assert!(app.at_limit()?);
    app.set_ceiling(101_000_000)?;
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| app.account(750_000));
        let b = scope.spawn(|| app.account(750_000));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|v| v.is_ok()).count(), 1);
    assert!(app.at_limit()?);
    assert_eq!(app.plan_view()?["used"], 101_500_000);
    app.set_ceiling(0)?;
    assert!(!app.at_limit()?);
    Ok(())
}

// Local only. Run in release mode to compare pipeline timing independently of
// providers. Delay early responses to exercise ordered writes behind a slow range.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "loopback throughput comparison with temporary generated files"]
async fn range_speed_matrix() -> Result<()> {
    use crate::{catalog::PIECE, performance::Profile};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let size = (25 * PIECE + 217) as usize;
    let payload = Arc::new(
        (0..size)
            .map(|i| ((i * 31 + i / 97) % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let hash = hex::encode(Sha256::digest(payload.as_slice()));
    let peak = Arc::new(AtomicUsize::new(0));
    let active = Arc::new(AtomicUsize::new(0));
    let sample = peak.clone();
    let served = Arc::new(AtomicUsize::new(0));
    let counter = served.clone();
    let service = Router::new().route(
        "/fixture/probe/{mode}",
        get(move |Path(mode): Path<String>, headers: HeaderMap| {
            let (bytes, active, peak, served) = (
                payload.clone(),
                active.clone(),
                sample.clone(),
                counter.clone(),
            );
            async move {
                let (a, b) = headers
                    .get(header::RANGE)
                    .map(|range| {
                        let (s, e) = range
                            .to_str()
                            .unwrap()
                            .strip_prefix("bytes=")
                            .unwrap()
                            .split_once('-')
                            .unwrap();
                        (s.parse().unwrap(), e.parse::<usize>().unwrap() + 1)
                    })
                    .unwrap_or((0, size));
                peak.fetch_max(active.fetch_add(1, SeqCst) + 1, SeqCst);
                let slow = mode == "slow" && (a as u64 == PIECE || a as u64 == 13 * PIECE);
                sleep(Duration::from_millis(if slow { 210 } else { 55 })).await;
                active.fetch_sub(1, SeqCst);
                served.fetch_add(b - a, SeqCst);
                let mut response = Response::builder();
                if headers.contains_key(header::RANGE) {
                    response = response
                        .status(206)
                        .header(header::CONTENT_RANGE, format!("bytes {a}-{}/{size}", b - 1));
                }
                response.body(Body::from(bytes[a..b].to_vec())).unwrap()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for lanes in [1, 3, 6] {
        for mode in ["steady", "slow"] {
            if lanes == 1 && mode == "slow" {
                continue;
            }
            let mut times = vec![];
            for _ in 0..3 {
                let dir = tempfile::tempdir()?;
                let root = dir.path().to_owned();
                fs::create_dir(root.join("Kit"))?;
                fs::create_dir(root.join("Library"))?;
                fs::write(
                    root.join("Kit/catalog.json"),
                    include_bytes!("../assets/catalog.json"),
                )?;
                let mut catalog = Catalog::open()?;
                let item = catalog.items.iter_mut().find(|it| it.id == "rg").unwrap();
                item.bytes = size as u64;
                item.files = vec![Asset {
                    path: "Library/probe.bin".into(),
                    size: size as u64,
                    method: "sha256".into(),
                    digest: hash.clone(),
                    url: format!("https://github.com/fixture/probe/{mode}"),
                }];
                let path = item.files[0].paths(&root)?.0;
                let db = Store::open(&root.join("benchmark.sqlite"), &catalog)?;
                let app = fixture(root, catalog, db, port)?;
                app.tune(Profile {
                    connections: lanes,
                    checks: 2,
                    readers: 1,
                })?;
                app.settings("restricted", 0)?;
                peak.store(0, SeqCst);
                served.store(0, SeqCst);
                let start = Instant::now();
                app.start(vec!["rg".into()], false)?;
                timeout(Duration::from_secs(20), async {
                    while app.job.lock().unwrap().active {
                        sleep(Duration::from_millis(2)).await
                    }
                })
                .await?;
                times.push(start.elapsed().as_millis());
                assert_eq!(
                    app.db.last()?["state"],
                    "complete",
                    "{}",
                    app.job.lock().unwrap().message
                );
                assert!(peak.load(SeqCst) <= lanes);
                assert_eq!(served.load(SeqCst), size);
                assert_eq!(hex::encode(Sha256::digest(fs::read(&path)?)), hash);
            }
            times.sort();
            println!(
                "connections={lanes} scenario={mode} median_ms={} all_ms={times:?}",
                times[1]
            );
        }
    }
    worker.abort();
    Ok(())
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pinned_metadata_only() -> Result<()> {
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_path_buf();
    fs::create_dir(root.join("Kit"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let catalog = Catalog::open()?;
    let db = Store::open(&root.join("test.sqlite"), &catalog)?;
    let f = catalog.item("kobold")?.files[0].clone();
    let pin = crate::pinned::preview(&f).unwrap();
    let mut input = json!({"action":"checkPinnedRelease","id":"kobold","path":f.path,"source":f.url,
        "digest":f.digest,"endpoints":pin["endpoints"],"approved":true});
    let responses = if let Some(folder) = std::env::var_os("VAULT_PINNED_REPLAY") {
        let load = |k: &str| -> Result<Value> {
            let path = std::path::PathBuf::from(&folder).join(format!("{k}.json"));
            let bytes = fs::read(path)?;
            ensure!(bytes.len() <= 6_000_000);
            Ok(serde_json::from_slice(&bytes)?)
        };
        let items = [load("project")?, load("tag")?, load("advisories")?];
        ensure!(items[1]["message"] == "Not Found" && items[2].is_array());
        items
    } else {
        [
            json!({"full_name":"LostRuins/koboldcpp","owner":{"login":"LostRuins","id":12},"id":21}),
            json!({"message":"Not Found"}),
            json!([]),
        ]
    };
    let count = responses[2].as_array().unwrap().len();
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    let server = Router::new().fallback(get(move |uri: axum::http::Uri| {
        let i = seen.fetch_add(1, SeqCst);
        let body = responses.get(i).cloned().unwrap_or_default();
        async move {
            match (i, uri.path()) {
                (0 | 3, "/repos/LostRuins/koboldcpp") => {
                    if i == 3 {
                        return Response::builder()
                            .status(302)
                            .header(header::LOCATION, "https://github.com/fixture/unapproved")
                            .body(Body::empty())
                            .unwrap();
                    }
                }
                (1, "/repos/LostRuins/koboldcpp/releases/tags/v1.127") => {}
                (2, "/repos/LostRuins/koboldcpp/security-advisories") => {}
                _ => panic!("Unexpected endpoint"),
            }
            Response::builder()
                .status(if i == 1 { 404 } else { 200 })
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap()
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let app = fixture(root, catalog, db, port)?;
    assert!(crate::pinned::check(&app, &input).await.is_err());
    app.settings("online", 0)?;
    input["approved"] = json!(false);
    assert!(crate::pinned::check(&app, &input).await.is_err());
    input["approved"] = json!(true);
    for key in ["digest", "path", "source", "id", "endpoints"] {
        let mut altered = input.clone();
        altered[key] = json!("different");
        assert!(crate::pinned::check(&app, &altered).await.is_err());
    }
    assert_eq!(requests.load(SeqCst), 0);
    let result = crate::pinned::check(&app, &input).await?;
    assert_eq!(requests.load(SeqCst), 3);
    assert_eq!(result["status"], "release-404");
    assert_eq!(result["advisories"], count);
    assert_eq!(result["pin"], f.digest);
    assert_eq!(result["tag"], "v1.127");
    println!(
        "Local replay only: exact v1.127 record 404, {count} advisory records, no file requests."
    );
    assert!(crate::pinned::check(&app, &input).await.is_err());
    assert_eq!(requests.load(SeqCst), 4);
    assert!(app.db.last()?.is_null());
    assert!(crate::discover::queue(&app)?.is_empty());
    assert!(app.db.get("reviews")?.is_none());
    assert_eq!(app.catalog.files().count(), 325);
    assert!(!app.root.join("Software").exists());
    worker.abort();
    Ok(())
}

// What the window sends after the owner confirmed the amount it shows.
fn cancel(app: &Shared, id: &str, bytes: u64, finished: u64) -> Result<serde_json::Value> {
    crate::downloads::cancel(
        app,
        &serde_json::json!({"id":id,"bytes":bytes,"finished":finished,"approved":true}),
    )
}
fn refused(result: Result<serde_json::Value>, reason: &str) {
    let error = format!("{:#}", result.unwrap_err());
    assert!(error.contains(reason), "{error}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_paused_download_can_be_cancelled_and_started_again() -> Result<()> {
    use crate::catalog::PIECE;
    use std::sync::atomic::Ordering::SeqCst;
    let bytes = Arc::new(vec![33; (4 * PIECE + 25) as usize]);
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    Catalog::initialize(&root)?;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (seen, data) = (calls.clone(), bytes.clone());
    let server = Router::new().route(
        "/fixture/outage",
        get(move |h: HeaderMap| {
            let (a, b) = h[header::RANGE]
                .to_str()
                .unwrap()
                .strip_prefix("bytes=")
                .unwrap()
                .split_once('-')
                .unwrap();
            let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
            seen.lock().unwrap().push(a);
            let range = format!("bytes {a}-{b}/{}", data.len());
            let body = Body::from(data[a..=b].to_vec());
            async move {
                Response::builder()
                    .status(206)
                    .header(header::CONTENT_RANGE, range)
                    .body(body)
                    .unwrap()
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let catalog = crash_catalog(&bytes)?;
    let (whole, part) = catalog.item("rg")?.files[0].paths(&root)?;
    let db = Store::open(&dir.path().join("profile.sqlite"), &catalog)?;
    let app = fixture(root.clone(), catalog, db, port)?;
    app.settings("restricted", 6_000_000)?;
    app.start(vec!["rg".into()], false)?;
    timeout(Duration::from_secs(12), async {
        while app.job.lock().unwrap().checked < PIECE {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    // A running download is left alone, whatever the request says.
    let n = part.metadata()?.len();
    refused(cancel(&app, "rg", n, 0), "Pause the running job first");
    app.hold()?;
    idle(&app).await?;
    let n = part.metadata()?.len();
    assert!((PIECE..bytes.len() as u64).contains(&n));
    assert_eq!(app.status()?["stats"]["rg"]["n"], n);
    assert_eq!(app.db.last()?["state"], "paused");
    // Nothing goes without a yes to exactly this amount.
    refused(cancel(&app, "rg", n - 1, 0), "changed");
    refused(cancel(&app, "rg", n, 1), "changed");
    refused(
        crate::downloads::cancel(&app, &serde_json::json!({"id":"rg","bytes":n,"finished":0})),
        "Confirm",
    );
    *app.plan.lock().unwrap() = Some(crate::planner::Plan {
        ids: vec!["rg".into()],
        ..Default::default()
    });
    refused(cancel(&app, "rg", n, 0), "schedule");
    *app.plan.lock().unwrap() = None;
    let reader = fs::File::open(&part)?;
    #[cfg(windows)]
    refused(cancel(&app, "rg", n, 0), "Another program is using");
    drop(reader);
    assert_eq!(fs::read(&part)?, bytes[..n as usize]);
    assert_eq!(app.db.last()?["state"], "paused");

    assert_eq!(cancel(&app, "rg", n, 0)?["bytes"], n);
    assert!(!part.exists() && !whole.exists());
    let after = app.status()?;
    assert_eq!(after["stats"]["rg"]["state"], "missing");
    assert_eq!(after["last"]["state"], "cancelled");
    assert_eq!(after["job"]["message"], "");
    let seq = after["last"]["seq"].as_i64().unwrap();
    assert_eq!(app.db.report(seq)?["files"][0]["state"], "cancelled");
    assert_eq!(crate::downloads::issues(&app)?, serde_json::json!({}));
    // A restart brings nothing back.
    app.recover_interrupted()?;
    assert!(!app.job.lock().unwrap().active);

    // Asked for again, it starts from the beginning.
    calls.lock().unwrap().clear();
    app.cap.store(0, SeqCst);
    app.start(vec!["rg".into()], false)?;
    idle(&app).await?;
    assert_eq!(app.db.last()?["state"], "complete");
    assert_eq!(calls.lock().unwrap()[0], 0);
    assert_eq!(fs::read(&whole)?, *bytes);
    refused(cancel(&app, "rg", bytes.len() as u64, 1), "complete");
    assert_eq!(fs::read(&whole)?, *bytes);
    server.abort();
    Ok(())
}

#[test]
fn cancelling_deletes_only_what_one_unfinished_download_saved() -> Result<()> {
    use crate::catalog::stamp;
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("library");
    fs::create_dir(&root)?;
    Catalog::initialize(&root)?;
    let mut catalog = Catalog::open()?;
    let asset = |path: &str, size: u64| Asset {
        path: path.into(),
        url: "https://github.com/fixture/none".into(),
        size,
        method: "sha256".into(),
        digest: "7".repeat(64),
    };
    // Two titles in one folder, and one that never started.
    for (id, files) in [
        (
            "rg",
            vec![
                asset("Tools/set/a.bin", 10),
                asset("Tools/set/deep/b.bin", 20),
            ],
        ),
        ("books", vec![asset("Tools/other/c.bin", 30)]),
        ("wiki", vec![asset("Tools/set/d.bin", 40)]),
    ] {
        let item = catalog.items.iter_mut().find(|i| i.id == id).unwrap();
        item.bytes = files.iter().map(|f| f.size).sum();
        item.files = files;
    }
    let paths = |id: &str, n: usize| catalog.item(id).unwrap().files[n].paths(&root);
    let (a, a_part) = paths("rg", 0)?;
    let (b, b_part) = paths("rg", 1)?;
    let (c, c_part) = paths("books", 0)?;
    let (d, _) = paths("wiki", 0)?;
    let db = Store::open(&dir.path().join("profile.sqlite"), &catalog)?;
    let app = fixture(root.clone(), catalog, db, 1)?;
    let job = |ids: &[&str], state: &str, files: &[(&str, usize, &str)]| -> Result<i64> {
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        let seq = app.db.begin("fetch", &ids, false)?;
        let rows: Vec<_> = files
            .iter()
            .map(|&(id, n, state)| (id, &app.catalog.item(id).unwrap().files[n], state))
            .collect();
        app.db.plan_files(seq, &rows, false)?;
        if state != "running" {
            app.db.end(seq, state)?;
        }
        Ok(seq)
    };
    let save = |rows: &[(&std::path::PathBuf, u64)]| -> Result<()> {
        for (path, size) in rows {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, vec![5; *size as usize])?;
        }
        Ok(())
    };
    let last = || -> Result<(serde_json::Value, serde_json::Value)> {
        let last = app.db.last()?;
        Ok((last["state"].clone(), last["ids"].clone()))
    };

    // One file is finished and checked, the next is half done.
    save(&[(&a, 10), (&b_part, 7)])?;
    app.db
        .mark("Tools/set/a.bin", stamp(&a.metadata()?), true)?;
    let seq = job(
        &["rg", "books"],
        "paused",
        &[
            ("rg", 0, "verified"),
            ("rg", 1, "paused"),
            ("books", 0, "queued"),
        ],
    )?;
    // The finished file needs its own yes.
    refused(cancel(&app, "rg", 17, 0), "changed");
    refused(cancel(&app, "rg", 7, 0), "changed");
    // Files that do not fit this download are never deleted.
    save(&[(&a_part, 3)])?;
    refused(cancel(&app, "rg", 17, 1), "does not match");
    fs::remove_file(&a_part)?;
    fs::write(&a, b"other")?;
    refused(cancel(&app, "rg", 12, 1), "does not match");
    save(&[(&a, 10), (&b_part, 21)])?;
    refused(cancel(&app, "rg", 31, 1), "does not match");
    save(&[(&b_part, 7)])?;
    let time = stamp(&b_part.metadata()?);
    app.db.mark("Tools/set/deep/b.bin", time, false)?;
    refused(cancel(&app, "rg", 17, 1), "does not match");
    app.db.forget_files(&["Tools/set/deep/b.bin"])?;
    // A folder in place of a file, an unknown title and other jobs are refused.
    fs::remove_file(&b_part)?;
    fs::create_dir(&b_part)?;
    assert!(cancel(&app, "rg", 10, 1).is_err());
    fs::remove_dir(&b_part)?;
    save(&[(&b_part, 7)])?;
    assert!(cancel(&app, "restore:1", 0, 0).is_err());
    let running = |ids: &[&str], current: &str, deferred: &[&str], verify: bool| {
        let list = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
        *app.job.lock().unwrap() = crate::runtime::Job {
            active: !ids.is_empty(),
            ids: list(ids),
            current: current.into(),
            deferred: list(deferred),
            verify,
            ..Default::default()
        };
    };
    running(&["rg", "books"], "rg", &["rg"], false);
    refused(cancel(&app, "rg", 17, 1), "still pausing");
    for (current, deferred, verify) in [
        ("rg", &[][..], false),
        ("books", &[], false),
        ("books", &["rg"], true),
    ] {
        running(&["rg", "books"], current, deferred, verify);
        refused(cancel(&app, "rg", 17, 1), "Pause the running job first");
    }
    running(&[], "", &[], false);
    let blocked = crate::engine::open(&root.join("Kit/.transfer.lock"), true)?;
    #[cfg(windows)]
    refused(cancel(&app, "rg", 17, 1), "Could not lock");
    drop(blocked);
    assert!(a.is_file() && b_part.is_file());
    assert_eq!(last()?, (json!("paused"), json!(["rg", "books"])));

    // The other title and the person's own file in that folder stay.
    let own = root.join("Tools/set/my notes.txt");
    save(&[(&d, 40), (&own, 1)])?;
    app.db.put(
        "download-layout",
        r#"{"order":[],"later":["rg","wiki"],"hidden":[],"revision":4}"#,
    )?;
    let layout = cancel(&app, "rg", 17, 1)?["layout"].clone();
    assert_eq!(layout["later"], json!(["wiki"]));
    assert_eq!(layout["hidden"], json!([]));
    assert_eq!(layout["revision"], 5);
    assert!(!a.exists() && !b_part.exists() && !b.exists());
    assert!(!root.join("Tools/set/deep").exists());
    assert!(d.is_file() && own.is_file());
    let (stats, sum, _) = crate::catalog::inspect(&app.catalog, &root, &app.db.marks()?);
    assert_eq!(stats["rg"]["state"], "missing");
    // Deleted on purpose, so Health does not report a lost file.
    assert_eq!(sum.library.missing, 0);
    // The rest of that job still waits, and the report keeps a record.
    assert_eq!(last()?, (json!("paused"), json!(["books"])));
    let files = app.db.report(seq)?["files"].clone();
    assert_eq!(files[0]["state"], "verified");
    assert_eq!(files[1]["state"], "cancelled");
    // One that never started has nothing to delete.
    assert_eq!(cancel(&app, "books", 0, 0)?["bytes"], 0);
    assert_eq!(last()?, (json!("cancelled"), json!(["books"])));

    // A failed title goes, and what is left of that job is complete.
    save(&[(&c_part, 30)])?;
    job(
        &["wiki", "books"],
        "error",
        &[("wiki", 0, "existing"), ("books", 0, "unavailable")],
    )?;
    assert_eq!(crate::downloads::issues(&app)?["books"]["reason"], "other");
    cancel(&app, "books", 30, 0)?;
    assert_eq!(crate::downloads::issues(&app)?, json!({}));
    assert_eq!(last()?, (json!("complete"), json!(["wiki"])));
    // Folders go only when they are empty, and never the shared ones.
    assert!(!c.parent().unwrap().exists() && root.join("Tools").is_dir());
    refused(cancel(&app, "wiki", 40, 1), "complete");

    // After a crash, a cancelled title is not started again.
    save(&[(&b_part, 7)])?;
    job(
        &["rg", "books"],
        "running",
        &[("rg", 1, "working"), ("books", 0, "queued")],
    )?;
    cancel(&app, "rg", 7, 0)?;
    assert_eq!(last()?, (json!("interrupted"), json!(["books"])));
    app.recover_interrupted()?;
    assert!(!app.job.lock().unwrap().active);

    // While other titles still download, only a paused one can go.
    save(&[(&b_part, 7)])?;
    let seq = job(
        &["rg", "books"],
        "running",
        &[("rg", 1, "paused"), ("books", 0, "working")],
    )?;
    running(&["rg", "books"], "books", &["rg"], false);
    let lock = crate::engine::open(&root.join("Kit/.transfer.lock"), true)?;
    cancel(&app, "rg", 7, 0)?;
    drop(lock);
    assert!(!b_part.exists());
    assert_eq!(app.db.report(seq)?["files"][0]["state"], "cancelled");
    assert_eq!(last()?, (json!("running"), json!(["rg", "books"])));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn a_cancelled_addition_can_be_restored() -> Result<()> {
    use crate::{discover, downloads, trust};
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("library");
    fs::create_dir(&root)?;
    Catalog::initialize(&root)?;
    let catalog = Catalog::open()?;
    let db = Store::open(&dir.path().join("profile.sqlite"), &catalog)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let app = fixture(root.clone(), catalog, db, listener.local_addr()?.port())?;
    let slow = Router::new()
        .route(
            "/api/models/fixture/slow",
            get(|| async {
                let lfs = json!({"sha256":hex::encode(Sha256::digest(b"slow"))});
                let files = json!([{"rfilename":"slow.gguf","size":4,"lfs":lfs}]);
                axum::Json(json!({"id":"fixture/slow","sha":"b".repeat(40),"siblings":files}))
            }),
        )
        .route(
            "/fixture/slow/resolve/{rev}/slow.gguf",
            get(|| async {
                sleep(Duration::from_millis(900)).await;
                "slow"
            }),
        );
    let server = provider_routes(slow);
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    // Models live in a second folder, as on another drive.
    let drives = tempfile::tempdir()?;
    let drive = drives.path().join("models");
    let place = |input: serde_json::Value| crate::locations::edit(&app, input);
    let key = place(json!({"op":"register","path":drive}))?["places"][1]["key"].clone();
    place(json!({"op":"default","role":"Models","key":key}))?;
    app.settings("online", 0)?;
    let listing = discover::command(
        &app,
        &json!({"action":"release","source":"models","repo":"fixture/dual","approved":true}),
    )
    .await?;
    let id = listing["options"][0]["id"].as_str().unwrap();
    let add = json!({"action":"addRelease","review":listing["token"],"key":id});
    discover::command(&app, &add).await?;
    let item = discover::queue(&app)?.remove(0);
    assert_eq!(crate::locations::root(&app, id)?, drive);
    let (one, _) = item.files[0].paths(&drive)?;
    let (_, two) = item.files[1].paths(&drive)?;
    fs::create_dir_all(one.parent().unwrap())?;
    fs::write(&one, b"p1")?;
    fs::write(&two, b"p")?;
    app.db.put(
        "download-layout",
        &json!({"order":[],"later":[],"paused":[id],"hidden":[],"revision":1}).to_string(),
    )?;
    assert_eq!(discover::cached(&app)?["stored"][id], 3);
    refused(cancel(&app, id, 3, 0), "changed");
    let layout = cancel(&app, id, 3, 1)?["layout"].clone();
    assert_eq!(layout["hidden"], json!([id]));
    assert_eq!(layout["paused"], json!([]));
    assert!(!one.parent().unwrap().exists() && drive.join("Additions").is_dir());
    // It waits under Removed, and nothing starts it from there.
    let review = || trust::command(&app, &json!({"action":"reviewDownload","ids":[id]}));
    let fetch = || -> Result<serde_json::Value> {
        let token = review()?["token"].clone();
        trust::command(
            &app,
            &json!({"action":"fetch","ids":[id],"token":token,"approved":true}),
        )
    };
    refused(fetch(), "set aside");
    downloads::update(&app, &json!({"op":"restore","id":id,"revision":2}))?;
    assert_eq!(discover::cached(&app)?["status"][id], "queued");
    fetch()?;
    idle(&app).await?;
    assert_eq!(discover::cached(&app)?["status"][id], "verified");
    refused(cancel(&app, id, 4, 2), "complete");
    assert_eq!(fs::read(&one)?, b"p1");

    // While another title keeps downloading, a paused one can go for good.
    fs::remove_file(item.files[1].paths(&drive)?.0)?;
    fs::write(&two, b"p")?;
    app.settings("online", 0)?;
    let other = discover::command(
        &app,
        &json!({"action":"release","source":"models","repo":"fixture/slow","approved":true}),
    )
    .await?;
    let slow = other["options"][0]["id"].as_str().unwrap();
    let add = json!({"action":"addRelease","review":other["token"],"key":slow});
    discover::command(&app, &add).await?;
    let both = json!({"action":"reviewDownload","ids":[slow,id],"onlySelected":true});
    let mut both = both.as_object().unwrap().clone();
    let token = trust::command(&app, &json!(both))?["token"].clone();
    both.insert("action".into(), json!("fetch"));
    both.insert("approved".into(), json!(true));
    both.insert("token".into(), token);
    trust::command(&app, &json!(both))?;
    timeout(Duration::from_secs(5), async {
        while app.job.lock().unwrap().current != slow {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    refused(cancel(&app, id, 3, 1), "Pause the running job first");
    let seq = app.job.lock().unwrap().seq;
    let revision = downloads::Layout::read(&app)?.revision;
    downloads::update(
        &app,
        &json!({"op":"pause","id":id,"seq":seq,"revision":revision}),
    )?;
    assert_eq!(cancel(&app, id, 3, 1)?["bytes"], 3);
    assert!(app.job.lock().unwrap().active);
    idle(&app).await?;
    assert!(!one.exists() && !two.exists());
    // The job went past it afterwards and still does not call it paused.
    let files = app.db.report(seq)?["files"].clone();
    let of = |id: &str| -> Vec<_> {
        let rows = files.as_array().unwrap().iter();
        rows.filter(|f| f["id"] == id).cloned().collect()
    };
    assert_eq!(of(slow)[0]["state"], "verified");
    assert_eq!(of(id).last().unwrap()["state"], "cancelled");
    assert!(of(id).iter().all(|f| f["state"] != "paused"));
    // Nothing is left to wait for.
    assert_eq!(app.db.last()?["state"], "complete");
    let message = app.job.lock().unwrap().message.clone();
    assert!(message.starts_with("1 new files"), "{message}");
    let layout = downloads::Layout::read(&app)?;
    assert!(layout.paused.is_empty() && layout.hidden == [id]);
    server.abort();
    Ok(())
}

#[test]
fn paused_selection_survives_reopen_and_other_jobs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let catalog = Catalog::open()?;
    let file = dir.path().join("test.sqlite");
    let ids = vec![
        "extra-c".to_owned(),
        "extra-a".to_owned(),
        "extra-b".to_owned(),
    ];
    let db = Store::open(&file, &catalog)?;
    let seq = db.begin("fetch", &ids, false)?;
    db.end(seq, "paused")?;
    db.end(seq, "paused")?;
    drop(db);
    let opened = Store::open(&file, &catalog)?;
    let read = || -> Result<Vec<String>> {
        Ok(serde_json::from_str::<crate::downloads::Layout>(
            &opened.get("download-layout")?.unwrap(),
        )?
        .paused)
    };
    assert_eq!(read()?, ids);
    let seq = opened.begin("verify", &["rg".into()], false)?;
    opened.end(seq, "complete")?;
    assert_eq!(read()?, ids);
    let _ = opened.begin("fetch", &ids[1..2], false)?;
    assert_eq!(read()?, vec![ids[0].clone(), ids[2].clone()]);
    Ok(())
}

#[tokio::test]
async fn exact_tag_reviews_are_separate_and_persist() -> Result<()> {
    use crate::discover::{cached, command, queue};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let temp = tempfile::tempdir()?;
    let root = temp.path().to_path_buf();
    fs::create_dir(root.join("Kit"))?;
    fs::write(
        root.join("Kit/catalog.json"),
        include_bytes!("../assets/catalog.json"),
    )?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let seen = attempts.clone();
    let server = provider_routes(Router::new()).route("/repos/fixture/code/releases/tags/{version}",get(move |Path(version):Path<String>|{
        let attempt = seen.fetch_add(1,SeqCst);
        async move {
            let tag = if attempt==1 {"Release/v1+cpu"} else {&version};
            let hash = if attempt==3 {"5"} else {"4"};
            let path = tag.replace('/',"%2F").replace('+',"%2B");
            axum::Json(json!({"tag_name":tag,"draft":false,"prerelease":false,
                "html_url":format!("https://github.com/fixture/code/releases/tag/{path}"),
                "assets":[{"browser_download_url":format!("https://github.com/fixture/code/releases/download/{path}/tool.zip"),
                "state":"uploaded","name":"tool.zip","size":35,"digest":format!("sha256:{}",hash.repeat(64))}]}))
        }
    }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = socket.local_addr()?.port();
    let worker = tokio::spawn(async move { axum::serve(socket, server).await.unwrap() });
    let open = || -> Result<Shared> {
        let catalog = Catalog::open()?;
        let db = Store::open(&root.join("test.sqlite"), &catalog)?;
        fixture(root.clone(), catalog, db, port)
    };
    let s = open()?;
    let latest =
        json!({"action":"release","source":"github","repo":"fixture/code","approved":true});
    let mut req = latest.clone();
    req["tag"] = json!("release/v1+cpu");
    assert!(command(&s, &req).await.is_err());
    s.settings("online", 0)?;
    for bad in [
        json!(null),
        json!(""),
        json!("v1?test"),
        json!("v%2F1"),
        json!("../v7"),
        json!("v1//part"),
        json!("v#1"),
        json!("x".repeat(181)),
    ] {
        let mut invalid = req.clone();
        invalid["tag"] = bad;
        assert!(command(&s, &invalid).await.is_err());
    }
    let mut unapproved = req.clone();
    unapproved["approved"] = json!(false);
    assert!(command(&s, &unapproved).await.is_err());
    assert_eq!(attempts.load(SeqCst), 0);
    let new = command(&s, &latest).await?;
    let observed = s.db.get("observations")?;
    let saved = s.db.get("reviews")?;
    let old = command(&s, &req).await?;
    assert_eq!(old["tag"], req["tag"]);
    assert_eq!(old["observation"]["inspection"], old["token"]);
    assert_eq!(old["sourceId"], new["sourceId"]);
    let mut add = json!({"action":"addRelease","review":old["token"],"key":old["options"][0]["id"],
        "repo":req["repo"],"tag":req["tag"],"digest":"4".repeat(64)});
    for (key, value) in [
        ("tag", "v7"),
        ("repo", "fixture/other"),
        ("digest", "wrong"),
        ("key", "wrong"),
    ] {
        let mut invalid = add.clone();
        invalid[key] = json!(value);
        assert!(command(&s, &invalid).await.is_err());
    }
    let mut missing = add.clone();
    missing.as_object_mut().unwrap().remove("tag");
    assert!(command(&s, &missing).await.is_err());
    assert!(queue(&s)?.is_empty());
    // A case mismatch must invalidate only this exact-tag approval.
    assert!(command(&s, &req).await.is_err());
    assert!(command(&s, &add).await.is_err());
    assert_eq!(
        cached(&s)?["tagReviews"][0]["observation"]["available"],
        false
    );
    assert_eq!(s.db.get("observations")?, observed);
    assert_eq!(s.db.get("reviews")?, saved);
    let again = command(&s, &req).await?;
    assert!(command(&s, &add).await.is_err());
    add["review"] = again["token"].clone();
    let stored = s.db.get("tagReviews")?;
    drop(s);
    let s = open()?;
    s.settings("online", 0)?;
    let current = command(&s, &latest).await?;
    assert_eq!(s.db.get("tagReviews")?, stored);
    command(&s, &add).await?;
    assert_eq!(command(&s, &add).await?["duplicate"], true);
    let id = add["key"].as_str().unwrap();
    let view = crate::trust::command(&s, &json!({"action":"reviewDownload","ids":[id]}))?;
    assert_eq!(view["checks"][id]["source"], "matched");
    assert_eq!(view["checks"][id]["comparison"]["latest"], "v7");
    assert_eq!(view["files"][0]["evidence"]["tag"], req["tag"]);
    assert_eq!(view["files"][0]["evidence"]["current"], true);
    let changed = command(&s, &req).await?;
    assert_eq!(changed["continuity"]["stage"], "blocked");
    assert_eq!(cached(&s)?["checks"][id]["level"], "warning");
    add["review"] = changed["token"].clone();
    add["digest"] = json!("5".repeat(64));
    assert!(command(&s, &add).await.is_err());
    command(
        &s,
        &json!({"action":"addRelease","review":current["token"],"key":current["options"][0]["id"]}),
    )
    .await?;
    let q = queue(&s)?;
    assert_eq!(q.len(), 2);
    assert_eq!(q[0].files[0].digest, "4".repeat(64));
    assert_eq!(q[1].files[0].digest, "3".repeat(64));
    assert!(!s.job.lock().unwrap().active);
    assert_eq!(s.catalog.files().count(), 325);
    worker.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn chosen_model_is_saved_only_after_approval() -> Result<()> {
    use crate::{discover, trust};
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    Catalog::initialize(&root)?;
    let catalog = crash_catalog(&[1; 10])?;
    let db = Store::open(&root.join("profile.sqlite"), &catalog)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let app = fixture(root.clone(), catalog, db, listener.local_addr()?.port())?;
    let server = provider_routes(Router::new());
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    app.settings("online", 0)?;
    let list = json!({"action":"release","source":"models","repo":"fixture/dual","approved":true});
    let old = discover::command(&app, &list).await?;
    let listing = discover::command(&app, &list).await?;
    let id = listing["options"][0]["id"].as_str().unwrap();
    let review = |pick: &serde_json::Value| {
        trust::command(
            &app,
            &json!({"action":"reviewDownload","ids":[id],"onlySelected":true,"pick":pick}),
        )
    };
    let untouched = || -> Result<()> {
        assert!(discover::queue(&app)?.is_empty());
        assert!(app.db.history()?.is_empty());
        assert!(!root.join("Additions").exists());
        Ok(())
    };
    // An unknown, replaced or missing listing never reaches the approval step.
    for pick in [&json!(null), &json!("other"), &old["token"]] {
        assert!(review(pick).is_err());
    }
    let view = review(&listing["token"])?;
    assert_eq!(view["unsaved"], json!([id]));
    assert_eq!(view["files"].as_array().unwrap().len(), 2);
    assert_eq!(view["checks"][id]["source"], "matched");
    assert_eq!(view["checks"][id]["reason"], "pending");
    assert_eq!(view["storage"]["needed"]["archive"], 4);
    assert_eq!(view["storage"]["movable"], json!([]));
    untouched()?;
    let fetch = |token: &serde_json::Value, change: serde_json::Value| {
        let mut input = json!({"action":"fetch","ids":[id],"onlySelected":true,
            "pick":listing["token"],"token":token,"approved":true});
        for (key, value) in change.as_object().unwrap() {
            input[key] = value.clone();
        }
        trust::command(&app, &input)
    };
    for change in [
        json!({"approved":false}),
        json!({"token":"other"}),
        json!({"pick":null}),
        json!({"pick":old["token"]}),
        json!({"onlySelected":false}),
        json!({"storeOnly":true}),
    ] {
        let token = review(&listing["token"])?["token"].clone();
        assert!(fetch(&token, change.clone()).is_err(), "{change}");
        untouched()?;
    }
    // A refused start leaves the queue as it was.
    let token = review(&listing["token"])?["token"].clone();
    app.job.lock().unwrap().active = true;
    assert!(fetch(&token, json!({})).is_err());
    app.job.lock().unwrap().active = false;
    untouched()?;
    // Leaving Online mode cancels the choice.
    let token = review(&listing["token"])?["token"].clone();
    app.settings("restricted", 0)?;
    assert!(review(&listing["token"]).is_err());
    assert!(fetch(&token, json!({})).is_err());
    untouched()?;
    app.settings("online", 0)?;
    let token = review(&listing["token"])?["token"].clone();
    fetch(&token, json!({}))?;
    assert_eq!(discover::queue(&app)?.len(), 1);
    idle(&app).await?;
    assert_eq!(app.db.last()?["state"], "complete");
    assert_eq!(discover::cached(&app)?["checks"][id]["level"], "passed");
    assert!(fetch(&token, json!({})).is_err());
    // One approval ends with the batch. Vault is back in Restricted mode.
    assert_eq!(app.status()?["mode"], "restricted");
    app.settings("online", 0)?;
    // A saved item uses the same review and is not added twice.
    assert_eq!(review(&listing["token"])?["unsaved"], json!([]));
    assert_eq!(discover::queue(&app)?.len(), 1);
    server.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn newer_program_is_saved_next_to_the_old_one() -> Result<()> {
    use crate::{discover, trust};
    use axum::{Json, response::IntoResponse};
    use serde_json::{Value, json};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    Catalog::initialize(&root)?;
    let catalog = crash_catalog(&[1; 10])?;
    let db = Store::open(&root.join("profile.sqlite"), &catalog)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let app = fixture(root.clone(), catalog, db, listener.local_addr()?.port())?;
    fn release(version: &str, day: &str, files: bool) -> Value {
        let (name, data) = (
            format!("app-{version}-x64.zip"),
            format!("program {version}"),
        );
        let file = json!({"name":name,"state":"uploaded","size":data.len(),"digest":format!("sha256:{}",hex::encode(Sha256::digest(data.as_bytes()))),
            "browser_download_url":format!("https://github.com/fixture/app/releases/download/v{version}/{name}")});
        json!({"tag_name":format!("v{version}"),"draft":false,"prerelease":false,"published_at":day,
            "html_url":format!("https://github.com/fixture/app/releases/tag/v{version}"),"assets":if files{json!([file])}else{json!([])}})
    }
    let all = || {
        [
            release("1.0", "2026-10-01", true),
            release("2.0", "2026-11-01", true),
            release("3.0", "2026-12-01", false),
        ]
    };
    // 0 and 1 are the newest version, 2 is a refusal, 3 a version without files.
    // From 4 on the list only has test builds, so the saved versions need a date.
    let (stage, lists) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (now, asked) = (stage.clone(), lists.clone());
    let (builds, dates) = (stage.clone(), stage.clone());
    let server = Router::new()
        .route("/repos/fixture/app",get(||async{Json(json!({"full_name":"fixture/app","id":301,"owner":{"login":"fixture","id":992},"fork":false,"archived":false}))}))
        .route("/repos/fixture/app/security-advisories", get(||async{Json(json!([]))}))
        .route("/repos/fixture/app/releases/latest",get(move||{
            let step = now.load(SeqCst);
            async move {
                match step {
                    2 => StatusCode::FORBIDDEN.into_response(),
                    n => Json(all()[n.min(2)].clone()).into_response(),
                }
            }
        }))
        .route("/repos/fixture/app/releases",get(move||{
            asked.fetch_add(1, SeqCst);
            let step = builds.load(SeqCst);
            async move {
                let mut list = json!(all());
                if step > 3 {
                    list = json!([release("9.1", "2026-12-28", true), release("9.0", "2026-12-27", true)]);
                    for x in list.as_array_mut().unwrap() {
                        x["prerelease"] = json!(true);
                    }
                }
                Json(list)
            }
        }))
        // In step 5 the second version came out after the newest one. In step 6 it is
        // gone, and in step 7 the answer is about another version.
        .route("/repos/fixture/app/releases/tags/{tag}",get(move|Path(tag):Path<String>|{
            let step = dates.load(SeqCst);
            async move {
                match (tag.as_str(), step) {
                    (_, 6) => StatusCode::NOT_FOUND.into_response(),
                    (_, 7) => Json(all()[0].clone()).into_response(),
                    ("v2.0", 5) => Json(release("2.0", "2026-12-02", true)).into_response(),
                    ("v2.0", _) => Json(all()[1].clone()).into_response(),
                    _ => Json(all()[0].clone()).into_response(),
                }
            }
        }))
        .route("/fixture/app/releases/download/{tag}/{name}",get(|Path((tag,_)):Path<(String,String)>|async move{
            format!("program {}", &tag[1..])
        }));
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let check =
        json!({"action":"checkSource","source":"github","repo":"fixture/app","approved":true});
    let look = json!({"action":"release","source":"github","repo":"fixture/app","approved":true});
    let row = || -> Result<Value> {
        let feed = discover::cached(&app)?;
        let rows = feed["newer"].as_array().unwrap();
        Ok(rows
            .iter()
            .find(|x| x["sources"] == json!(["github:fixture/app"]))
            .cloned()
            .unwrap_or_default())
    };
    let get_file = async |url: Value| -> Result<String> {
        app.settings("online", 0)?;
        let listing = discover::command(&app, &look).await?;
        let option = listing["options"][0].clone();
        assert!(url.is_null() || option["files"][0]["url"] == url);
        let mut input = json!({"action":"reviewDownload","ids":[option["id"]],"onlySelected":true,"pick":listing["token"]});
        let view = trust::command(&app, &input)?;
        let id = option["id"].as_str().unwrap().to_owned();
        assert_eq!(view["unsaved"], json!([id]));
        assert_eq!(view["checks"][&id]["reason"], "software");
        assert_eq!(view["checks"][&id]["source"], "matched");
        // Looking at it saves and downloads nothing.
        let count = discover::queue(&app)?.len();
        input["action"] = json!("fetch");
        input["token"] = view["token"].clone();
        assert!(trust::command(&app, &input).is_err());
        assert_eq!(discover::queue(&app)?.len(), count);
        input["token"] = trust::command(&app, &json!({"action":"reviewDownload","ids":[id],"onlySelected":true,"pick":listing["token"]}))?["token"].clone();
        input["approved"] = json!(true);
        trust::command(&app, &input)?;
        idle(&app).await?;
        assert_eq!(app.db.last()?["state"], "complete");
        assert_eq!(app.status()?["mode"], "restricted");
        app.settings("online", 0)?;
        Ok(id)
    };
    let saved = |id: &str, version: &str| {
        fs::read_to_string(root.join(format!("Additions/GitHub/{id}/app-{version}-x64.zip")))
    };
    app.settings("online", 0)?;
    assert!(row()?.is_null());
    let first = get_file(Value::Null).await?;
    assert_eq!(saved(&first, "1.0")?, "program 1.0");
    assert_eq!(row()?["state"], "same");
    // The next version is reported with the file that replaces the saved one.
    stage.store(1, SeqCst);
    let found = discover::command(&app, &check).await?;
    assert_eq!(
        (&found["available"], &found["why"]),
        (&json!(true), &Value::Null)
    );
    let open = row()?;
    assert_eq!(
        (&open["id"], &open["state"]),
        (&json!(first), &json!("newer"))
    );
    assert_eq!(open["have"], json!({"id":first,"tag":"v1.0"}));
    assert_eq!(
        (&open["files"][0]["tag"], &open["files"][0]["add"]),
        (&json!("v2.0"), &json!(true))
    );
    assert_eq!(discover::shelf(&app)?["newer"].as_array().unwrap().len(), 1);
    assert_eq!(discover::queue(&app)?.len(), 1);
    let second = get_file(open["files"][0]["url"].clone()).await?;
    assert_eq!(saved(&second, "2.0")?, "program 2.0");
    assert_eq!(saved(&first, "1.0")?, "program 1.0", "the old copy stays");
    let done = row()?;
    assert_eq!(
        (&done["state"], &done["added"]),
        (&json!("same"), &json!([second]))
    );
    assert_eq!(done["newest"], json!({"id":second,"tag":"v2.0"}));
    // Taken off the list, it can be offered again. Restoring settles it.
    for (op, state) in [("hide", "newer"), ("restore", "same")] {
        let revision = discover::cached(&app)?["layout"]["revision"].clone();
        crate::downloads::update(&app, &json!({"op":op,"id":second,"revision":revision}))?;
        assert_eq!(row()?["state"], state);
    }
    assert!(
        discover::shelf(&app)?["newer"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // A refused check keeps the last answer, names the reason and blocks old picks.
    stage.store(2, SeqCst);
    let failed = discover::command(&app, &check).await?;
    assert_eq!(
        (&failed["available"], &failed["why"]),
        (&json!(false), &json!("limit"))
    );
    assert_eq!(
        (&row()?["state"], &row()?["failed"]),
        (&json!("same"), &json!("limit"))
    );
    // Only a version without the file needs the list of releases.
    assert_eq!(lists.load(SeqCst), 0);
    stage.store(3, SeqCst);
    discover::command(&app, &check).await?;
    assert_eq!(lists.load(SeqCst), 1);
    let kept = row()?;
    assert_eq!(
        (&kept["state"], &kept["later"], &kept["failed"]),
        (&json!("same"), &json!("v3.0"), &Value::Null)
    );
    // Looking at that version again doesn't repeat the request or lose the answer.
    discover::command(&app, &look).await?;
    assert_eq!((lists.load(SeqCst), &row()?["later"]), (1, &json!("v3.0")));
    // Test builds never turn a title green. A saved version that came out after the
    // newest normal one is up to date, and a failed lookup keeps that answer.
    for (step, state, later) in [
        (4, "unsure", json!("v3.0")),
        (5, "same", Value::Null),
        (6, "same", Value::Null),
        (7, "same", Value::Null),
    ] {
        stage.store(step, SeqCst);
        discover::command(&app, &check).await?;
        let line = row()?;
        assert_eq!(
            (&line["state"], &line["later"], &line["trial"]),
            (&json!(state), &later, &json!("v9.1")),
            "step {step}"
        );
        assert!(
            discover::shelf(&app)?["newer"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    server.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn guided_store_needs_a_separate_yes_for_file_warnings() -> Result<()> {
    use crate::trust;
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    Catalog::initialize(&root)?;
    let data = vec![0x37; 90_001];
    let mut catalog = crash_catalog(&data)?;
    let item = catalog.items.iter_mut().find(|i| i.id == "rg").unwrap();
    item.files[0].path = "Library/Portable-64-bit.7z.exe".into();
    let db = Store::open(&root.join("profile.sqlite"), &catalog)?;
    let server = Router::new().route("/fixture/outage", get(move || async move { data }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let app = fixture(root.clone(), catalog, db, listener.local_addr()?.port())?;
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let approve = |extra: serde_json::Value| -> Result<serde_json::Value> {
        let review = trust::command(
            &app,
            &json!({"action":"reviewDownload","ids":["rg"],"storeOnly":true}),
        )?;
        assert_eq!(review["files"][0]["nameRisk"], true);
        let mut input = json!({"action":"fetch","ids":["rg"],"approved":true,
            "token":review["token"],"storeOnly":true});
        if !extra.is_null() {
            input["warned"] = extra;
        }
        trust::command(&app, &input)
    };
    for missing in [json!(null), json!(false), json!("true")] {
        let error = approve(missing).unwrap_err().to_string();
        assert!(error.contains("Confirm the file warning"), "{error}");
    }
    assert!(app.db.history()?.is_empty());
    let saved = root.join("Library/Portable-64-bit.7z.exe");
    assert!(!saved.exists());
    // A damaged or different file still stops the download after a yes.
    std::fs::create_dir_all(saved.parent().unwrap())?;
    std::fs::write(&saved, b"different")?;
    assert!(approve(json!(true)).is_err());
    assert_eq!(std::fs::read(&saved)?, b"different");
    std::fs::remove_file(&saved)?;
    approve(json!(true))?;
    idle(&app).await?;
    assert_eq!(app.db.last()?["state"], "complete");
    assert_eq!(app.status()?["stats"]["rg"]["verified"], true);
    server.abort();
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn guided_store_preserves_drafts_and_requires_exact_review() -> Result<()> {
    use crate::{command, trust};
    use serde_json::json;
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_owned();
    Catalog::initialize(&root)?;
    let data = vec![0x19; 185_213];
    let catalog = crash_catalog(&data)?;
    let db = Store::open(&root.join("profile.sqlite"), &catalog)?;
    db.put("ui-pick", r#"["books"]"#)?;
    db.put("local-backups",r#"[{"state":"paused","selection":{"drive":"B","indices":[1]}},{"state":"complete","selection":{"drive":"V","indices":[0]},"finished":153}]"#)?;
    let server = Router::new().route("/fixture/outage", get(move || async move { data }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let app = fixture(root.clone(), catalog, db, listener.local_addr()?.port())?;
    let server = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let info = command(app.clone(), json!({"action":"storeInfo"})).await?;
    assert_eq!(info["reserve"], 5_000_000_000_u64);
    assert_eq!(
        info["history"],
        json!([{"indices":[0],"drive":"V","finished":153}])
    );
    let preference = |value: &str| json!({"action":"save","key":"startPage","value":value});
    assert!(
        command(app.clone(), preference("https://invalid"))
            .await
            .is_err()
    );
    command(app.clone(), preference("store")).await?;
    assert_eq!(app.db.get("ui-startPage")?.as_deref(), Some(r#""store""#));
    let review = || {
        trust::command(
            &app,
            &json!({"action":"reviewDownload","ids":["rg"],"storeOnly":true}),
        )
    };
    let approve = |token: &serde_json::Value, guided: bool| {
        trust::command(
            &app,
            &json!({"action":"fetch","ids":["rg"],"approved":true,"token":token,"storeOnly":guided}),
        )
    };
    let first = review()?;
    assert!(approve(&first["token"], false).is_err());
    let changed = review()?;
    app.db.put(
        "download-layout",
        r#"{"revision":1,"order":[],"later":["rg"],"hidden":[]}"#,
    )?;
    assert!(approve(&changed["token"], true).is_err());
    assert!(review().is_err());
    app.db.put(
        "download-layout",
        r#"{"revision":2,"order":[],"later":[],"hidden":[]}"#,
    )?;
    assert!(approve(&changed["token"], true).is_err());
    assert!(app.db.history()?.is_empty());
    assert!(!root.join("Library/outage.bin").exists());
    let selected = review()?;
    assert_eq!(selected["files"][0]["asset"]["size"], 185_213);
    approve(&selected["token"], true)?;
    idle(&app).await?;
    assert_eq!(app.db.last()?["state"], "complete");
    assert_eq!(app.status()?["stats"]["rg"]["verified"], true);
    assert_eq!(app.db.get("ui-pick")?.as_deref(), Some(r#"["books"]"#));
    assert!(approve(&selected["token"], true).is_err());
    assert_eq!(app.db.history()?.len(), 1);
    server.abort();
    Ok(())
}
