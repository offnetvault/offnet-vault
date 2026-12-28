//! Cover preferences are scoped to one settings database. Never resolve a
//! filename from a request or store a user path in the catalog.
use crate::{Catalog, Reply, Shared, content, result};
use anyhow::{Context, Result, bail, ensure};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
const PROFILE_BYTES: i64 = 64 * 1024 * 1024;
const FAMILIES: &str = include_str!("../planning/families.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    id: String,
    scope: String,
    choice: String,
    revision: i64,
    x: u8,
    y: u8,
    replace: bool,
}
fn revision(db: &Connection) -> Result<i64> {
    Ok(db
        .query_row(
            "SELECT CAST(v AS INTEGER) FROM kv WHERE k='cover-revision'",
            [],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0))
}
fn used(db: &Connection) -> Result<i64> {
    Ok(db.query_row(
        "SELECT coalesce(sum(length(data)),0) FROM cover_image",
        [],
        |r| r.get(0),
    )?)
}
pub fn snapshot(db: &mut Connection) -> Result<Value> {
    let mut choices = json!({});
    let mut stmt = db.prepare("SELECT target,choice,x,y FROM cover_choice")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let target: String = row.get(0)?;
        choices[target] = json!({"choice":row.get::<_,String>(1)?,"x":row.get::<_,u8>(2)?,"y":row.get::<_,u8>(3)?});
    }
    Ok(json!({"choices":choices,"revision":revision(db)?,"bytes":used(db)?}))
}

// Bound dimensions before handing the image to a browser. The editor also
// requires a successful local decode. The server never runs an image codec.
fn dimensions(mime: &'static str, w: u32, h: u32) -> Result<&'static str> {
    ensure!(
        (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16_000_000,
        "Use an image up to 16 megapixels and 8192 pixels per side."
    );
    Ok(mime)
}
fn be16(d: &[u8]) -> u32 {
    u16::from_be_bytes([d[0], d[1]]).into()
}
fn be32(d: &[u8]) -> u32 {
    u32::from_be_bytes([d[0], d[1], d[2], d[3]])
}
fn raster(d: &[u8]) -> Result<&'static str> {
    ensure!(
        (32..=MAX_BYTES).contains(&d.len()),
        "Choose a PNG, JPEG or WebP image up to 5 MiB."
    );
    if d.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        let mut rest = &d[8..];
        let mut pixels = false;
        while rest.len() >= 12 {
            let n = be32(rest) as usize;
            ensure!(n <= rest.len() - 12, "Truncated PNG.");
            match &rest[4..8] {
                b"acTL" | b"fcTL" | b"fdAT" => bail!("Choose a still image."),
                b"IDAT" if n > 0 => pixels = true,
                b"IEND" if n == 0 && pixels && rest.len() == 12 => {
                    return dimensions("image/png", be32(&d[16..]), be32(&d[20..]));
                }
                _ => {}
            }
            rest = &rest[n + 12..];
        }
    } else if d.starts_with(b"\xff\xd8\xff") && d.ends_with(b"\xff\xd9") {
        let mut rest = &d[2..];
        let mut size = None;
        while rest.len() >= 4 && rest[0] == 255 {
            if rest[1] == 255 {
                rest = &rest[1..];
                continue;
            }
            let n = be16(&rest[2..]) as usize;
            ensure!(n >= 2 && n <= rest.len() - 2, "Truncated JPEG.");
            match rest[1] {
                0xc0..=0xc2 if n >= 8 => {
                    ensure!(size.is_none(), "Unexpected JPEG frame.");
                    size = Some((be16(&rest[7..]), be16(&rest[5..])));
                }
                0xda => {
                    let (w, h) = size.context("Missing JPEG frame.")?;
                    return dimensions("image/jpeg", w, h);
                }
                _ => {}
            }
            rest = &rest[n + 2..];
        }
    } else if d.starts_with(b"RIFF") && &d[8..12] == b"WEBP" {
        let le = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        ensure!(le(&d[4..]) as usize == d.len() - 8, "Truncated WebP.");
        let mut rest = &d[12..];
        let mut decoded = None;
        while rest.len() >= 8 {
            let n = le(&rest[4..]) as usize;
            ensure!(n <= rest.len() - 8, "Invalid WebP block.");
            let b = &rest[8..8 + n];
            let size = match &rest[..4] {
                b"ANIM" | b"ANMF" => bail!("Choose a still image."),
                b"VP8X" if n == 10 => {
                    ensure!(b[0] & 2 == 0, "Choose a still image.");
                    let len = |p: &[u8]| u32::from_le_bytes([p[0], p[1], p[2], 0]) + 1;
                    dimensions("image/webp", len(&b[4..]), len(&b[7..]))?;
                    None
                }
                b"VP8 " if n >= 10 && b[3..6] == [157, 1, 42] => {
                    Some((le(&b[6..]) & 16383, (le(&b[6..]) >> 16) & 16383))
                }
                b"VP8L" if n >= 5 && b[0] == 47 => {
                    Some(((le(&b[1..]) & 16383) + 1, ((le(&b[1..]) >> 14) & 16383) + 1))
                }
                _ => None,
            };
            if let Some((w, h)) = size {
                ensure!(decoded.is_none(), "Unexpected WebP frame.");
                decoded = Some(dimensions("image/webp", w, h)?);
            }
            rest = rest.get(8 + n + n % 2..).context("Missing WebP padding.")?;
        }
        if rest.is_empty() {
            return decoded.context("Missing WebP frame.");
        }
    }
    bail!("Choose a valid still PNG, JPEG or WebP image.")
}
fn valid_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())
}
fn apply(db: &mut Connection, catalog: &Catalog, edit: &Edit, d: &[u8]) -> Result<Value> {
    catalog.item(&edit.id)?;
    ensure!(edit.x <= 100 && edit.y <= 100, "Invalid image position.");
    let families: Vec<[String; 4]> = serde_json::from_str(FAMILIES)?;
    let mut members = Vec::new();
    let target = match edit.scope.as_str() {
        "item" if !edit.replace => edit.id.clone(),
        "family" => {
            let f = families
                .iter()
                .find(|f| f[2].split_whitespace().any(|id| id == edit.id))
                .context("This item has no model family.")?;
            members.extend(f[2].split_whitespace());
            format!("family:{}", f[0])
        }
        _ => bail!("Invalid cover selection."),
    };
    let tx = db.transaction()?;
    ensure!(
        revision(&tx)? == edit.revision,
        "Your covers changed in another window. Reload Vault and try again."
    );
    let choice = if edit.choice == "upload" {
        let mime = raster(d)?;
        let hash = hex::encode(Sha256::digest(d));
        tx.execute(
            "INSERT OR IGNORE INTO cover_image VALUES(?1,?2,?3)",
            params![hash, mime, d],
        )?;
        format!("image:{hash}")
    } else {
        ensure!(d.is_empty(), "Unexpected picture data.");
        if let Some(name) = edit.choice.strip_prefix("art:") {
            ensure!(
                families.iter().any(|f| f[0] == name),
                "Unknown built-in cover."
            );
        } else if let Some(hash) = edit.choice.strip_prefix("image:") {
            ensure!(
                valid_hash(hash)
                    && tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM cover_image WHERE hash=?1)",
                        [hash],
                        |r| r.get::<_, bool>(0)
                    )?,
                "Select the picture again."
            );
        } else {
            ensure!(
                edit.choice == "reset" || (edit.scope == "item" && edit.choice == "original"),
                "Invalid cover."
            );
        }
        edit.choice.clone()
    };
    if edit.replace {
        for id in members {
            tx.execute("DELETE FROM cover_choice WHERE target=?1", [id])?;
        }
    }
    if choice == "reset" {
        tx.execute("DELETE FROM cover_choice WHERE target=?1", [target])?;
    } else {
        tx.execute(
            "INSERT OR REPLACE INTO cover_choice VALUES(?1,?2,?3,?4)",
            params![target, choice, edit.x, edit.y],
        )?;
    }
    tx.execute("DELETE FROM cover_image WHERE NOT EXISTS (SELECT 1 FROM cover_choice WHERE choice='image:'||cover_image.hash)",[])?;
    ensure!(
        used(&tx)? <= PROFILE_BYTES,
        "The cover collection exceeds 64 MiB. Choose a smaller photo or reset another cover."
    );
    tx.execute(
        "INSERT OR REPLACE INTO kv VALUES('cover-revision',?1)",
        [edit.revision + 1],
    )?;
    tx.commit()?;
    snapshot(db)
}
pub async fn update(State(s): State<Shared>, Query(edit): Query<Edit>, data: Bytes) -> Reply {
    result(
        tokio::task::spawn_blocking(move || {
            s.db.search_db(|db| apply(db, &s.catalog, &edit, &data))
        })
        .await
        .unwrap_or_else(|e| Err(e.into())),
    )
}
pub async fn image(State(s): State<Shared>, Path(hash): Path<String>) -> Response {
    if !valid_hash(&hash) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let read = tokio::task::spawn_blocking(move || {
        // Release the shared SQLite lock before hashing or parsing an image.
        let data: Vec<u8> = s.db.search_db(|db| {
            Ok(db.query_row(
                "SELECT data FROM cover_image WHERE hash=?1 AND length(data)<=?2",
                params![hash, MAX_BYTES],
                |r| r.get(0),
            )?)
        })?;
        ensure!(hex::encode(Sha256::digest(&data)) == hash, "Invalid cover.");
        let mime = raster(&data)?;
        Ok::<_, anyhow::Error>((data, mime))
    })
    .await;
    match read {
        Ok(Ok((d, mime))) => {
            let mut response = content(d, mime);
            response.headers_mut().insert(
                "cross-origin-resource-policy",
                "same-origin".parse().unwrap(),
            );
            response
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    fn picture() -> Vec<u8> {
        hex::decode("89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c020000000b4944415478da6364f80f00010501012718e3660000000049454e44ae426082").unwrap()
    }
    fn edit(id: &str, choice: &str, revision: i64) -> Edit {
        Edit {
            id: id.into(),
            scope: "item".into(),
            choice: choice.into(),
            revision,
            x: 47,
            y: 60,
            replace: false,
        }
    }
    #[test]
    fn format_limits_and_incomplete_images() {
        let png = picture();
        assert_eq!(raster(&png).unwrap(), "image/png");
        for i in 0..png.len() {
            assert!(raster(&png[..i]).is_err());
        }
        let mut huge = png.clone();
        huge[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(raster(&huge).is_err());
        assert!(raster(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>").is_err());
        let mut animated = png.clone();
        animated[37..41].copy_from_slice(b"acTL");
        assert!(raster(&animated).is_err());
        assert!(raster(&[0xff; 256]).is_err());
        let webp = hex::decode(
            "524946461e0000005745425056503820120000003001009d012a010001000ec0fe25a400037000000000",
        )
        .unwrap();
        let mut frame = webp[..38].to_vec();
        assert_eq!(raster(&frame).unwrap(), "image/webp");
        frame[12..16].copy_from_slice(b"ANIM");
        assert!(raster(&frame).is_err());
        let jpeg=hex::decode("ffd8ffe000104a46494600010100000100010000ffc0000b080001000101011100ffda0008010100003f00ffd9").unwrap();
        assert_eq!(raster(&jpeg).unwrap(), "image/jpeg");
        for raw in [&jpeg, &frame] {
            for n in 0..raw.len() {
                assert!(raster(&raw[..n]).is_err())
            }
        }
    }
    #[test]
    fn cover_assignments_are_atomic_and_scoped() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let cat = Catalog::open()?;
        let path = dir.path().join("cover-test.sqlite");
        let store = Store::open(&path, &cat)?;
        let data = picture();
        store.search_db(|db| {
            let start = snapshot(db)?;
            for bad in [
                edit("../bad", "art:Gemma", 0),
                edit("wiki", "art:unknown", 0),
                Edit {
                    scope: "family".into(),
                    ..edit("wiki", "reset", 0)
                },
                Edit {
                    replace: true,
                    ..edit("q38", "reset", 0)
                },
                Edit {
                    x: 101,
                    ..edit("q38", "art:Gemma", 0)
                },
                edit("q38", "image:../file", 0),
                edit("q38", "upload", 0),
            ] {
                assert!(apply(db, &cat, &bad, &[]).is_err())
            }
            assert_eq!(snapshot(db)?, start);
            let first = apply(db, &cat, &edit("q38", "upload", 0), &data)?;
            assert!(apply(db, &cat, &edit("q38", "reset", 0), &[]).is_err());
            assert_eq!(snapshot(db)?, first);
            let second = apply(db, &cat, &edit("wiki", "upload", 1), &data)?;
            assert_eq!(second["bytes"], data.len());
            assert_eq!(first["choices"]["q38"], second["choices"]["wiki"]);
            let mut group = Edit {
                scope: "family".into(),
                ..edit("qwen4", "art:Gemma", 2)
            };
            let changed = apply(db, &cat, &group, &[])?;
            assert_eq!(changed["choices"]["family:Qwen"]["choice"], "art:Gemma");
            assert_eq!(first["choices"]["q38"], changed["choices"]["q38"]);
            group.replace = true;
            group.revision = 3;
            let changed = apply(db, &cat, &group, &[])?;
            assert!(changed["choices"]["q38"].is_null());
            assert_eq!(changed["bytes"], data.len());
            let final_state = apply(db, &cat, &edit("wiki", "reset", 4), &[])?;
            assert_eq!(final_state["bytes"], 0);
            assert_eq!(final_state["revision"], 5);
            Ok(())
        })?;
        drop(store);
        Store::open(&path, &cat)?.search_db(|db| {
            let restored = snapshot(db)?;
            assert_eq!(restored["choices"]["family:Qwen"]["x"], 47);
            assert_eq!(restored["revision"], 5);
            let blank = apply(
                db,
                &cat,
                &Edit {
                    scope: "family".into(),
                    ..edit("q38", "reset", 5)
                },
                &[],
            )?;
            assert_eq!(blank["choices"], json!({}));
            Ok(())
        })
    }
}
