//! Which saved files have a newer version. A check keeps what the provider
//! lists for the exact files Vault knows, so an edited web page never looks
//! like a new version. Nothing here asks the internet or adds a download. A
//! newer file still needs its own review and approval.
use crate::{
    catalog::{Asset, Catalog, Item},
    discover, releases,
};
use regex::{Captures, Regex};
use serde_json::{Value, json};
use std::{
    cmp::{Ordering, Reverse},
    sync::LazyLock,
};

struct Origin<'a> {
    kind: &'static str,
    repo: &'a str,
    tag: String,
    path: &'a str,
}
fn origin(url: &str) -> Option<Origin<'_>> {
    let (kind, rest, mark) = match url.strip_prefix("https://github.com/") {
        Some(rest) => ("github", rest, "/releases/download/"),
        None => (
            "models",
            url.strip_prefix("https://huggingface.co/")?,
            "/resolve/",
        ),
    };
    let (repo, rest) = rest.split_once(mark)?;
    let (tag, path) = rest.split_once('/')?;
    let tag = percent_encoding::percent_decode_str(tag)
        .decode_utf8()
        .ok()?;
    (discover::repo(repo) && !path.is_empty()).then(|| Origin {
        kind,
        repo,
        tag: tag.into_owned(),
        path,
    })
}
// Text on a model page changes often and never changes what the model does.
fn page_text(path: &str) -> bool {
    let leaf = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    leaf.ends_with(".md")
        || leaf.starts_with("license")
        || matches!(leaf.as_str(), ".gitattributes" | "model_card" | "notice")
}
fn checkable(url: &str) -> Option<Origin<'_>> {
    origin(url).filter(|o| o.kind == "github" || !page_text(o.path))
}

/// The files Vault knows from one project, in its own list and among additions.
pub(crate) fn known<'a>(
    catalog: &'a Catalog,
    extras: &'a [Item],
    kind: &str,
    repo: &str,
) -> Vec<&'a Asset> {
    let mut files: Vec<&Asset> = Vec::new();
    for f in catalog
        .files()
        .chain(extras.iter().flat_map(|it| &it.files))
    {
        if checkable(&f.url).is_some_and(|o| o.kind == kind && o.repo.eq_ignore_ascii_case(repo))
            && !files.iter().any(|x| x.url == f.url)
        {
            files.push(f);
        }
    }
    files
}

// Some projects end a version with the commit it was built from.
fn commit(tag: &str) -> Option<(&str, &str)> {
    let (base, end) = tag.rsplit_once('-')?;
    ((7..=40).contains(&end.len())
        && end.bytes().all(|c| c.is_ascii_hexdigit())
        && end.bytes().any(|c| c.is_ascii_alphabetic())
        && base.bytes().any(|c| c.is_ascii_digit()))
    .then_some((base, end))
}
fn number(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit())
}
// Words and numbers of a version, without a leading v or a commit.
fn parts(tag: &str) -> Vec<String> {
    static PART: LazyLock<Regex> = LazyLock::new(|| Regex::new("[0-9]+|[a-z]+").unwrap());
    let tag = tag.to_ascii_lowercase();
    let base = commit(&tag).map_or(tag.as_str(), |(base, _)| base);
    let base = base.strip_prefix('v').filter(|s| number(s)).unwrap_or(base);
    PART.find_iter(base).map(|m| m.as_str().into()).collect()
}
/// Compare two versions, but only when both follow the same pattern.
fn order(mine: &str, other: &str) -> Option<Ordering> {
    let (a, b) = (parts(mine), parts(other));
    for (x, y) in a.iter().zip(&b) {
        match (number(x), number(y)) {
            (true, true) => {
                let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
                match x.len().cmp(&y.len()).then_with(|| x.cmp(y)) {
                    Ordering::Equal => {}
                    found => return Some(found),
                }
            }
            (false, false) if x == y => {}
            _ => return None,
        }
    }
    // One goes on where the other ends: 3.9 and 3.9.1, but not 3.9 and 3.9-beta.
    let rest = if a.len() > b.len() {
        &a[b.len()..]
    } else {
        &b[a.len()..]
    };
    rest.first()
        .filter(|x| number(x))
        .map(|_| a.len().cmp(&b.len()))
}
// A file name without its version. The same download keeps this shape from one
// release to the next, for example llama-*-bin-win-cpu-x64.zip.
fn shape(name: &str, tag: &str) -> String {
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[0-9]+(?:[._][0-9]+)*").unwrap());
    let (name, tag) = (name.to_ascii_lowercase(), tag.to_ascii_lowercase());
    let (base, name) = match commit(&tag) {
        Some((base, end)) => (base, name.replace(end, "*")),
        None => (tag.as_str(), name),
    };
    let own: Vec<&str> = base
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    let without = |same: &dyn Fn(&[&str]) -> bool| {
        VERSION
            .replace_all(&name, |m: &Captures| {
                let found: Vec<&str> = m[0].split(['.', '_']).collect();
                if same(&found) {
                    "*".to_owned()
                } else {
                    m[0].to_owned()
                }
            })
            .into_owned()
    };
    let plain = without(&|found| {
        let n = own.len().min(found.len());
        found == own || n > 1 && found[..n] == own[..n]
    });
    if plain != name {
        return plain;
    }
    // 7-Zip 26.06 is 7z2606-x64.exe. Some names carry only a long build number.
    let joined = own.concat();
    without(&|found| {
        found.len() == 1
            && (found[0] == joined || found[0].len() > 4 && own.iter().any(|x| *x == found[0]))
    })
}
// The one file in a release that takes the place of a saved file.
fn successor<'a>(from: &Origin, release: &'a Value) -> Option<&'a Value> {
    let tag = release["tag_name"].as_str()?;
    let files: Vec<(&str, &Value)> = release["assets"]
        .as_array()?
        .iter()
        .filter(|f| f["state"] == "uploaded" && f["size"].as_u64().is_some_and(|n| n > 0))
        .filter(|f| {
            f["browser_download_url"]
                .as_str()
                .and_then(origin)
                .is_some_and(|o| {
                    o.kind == "github" && o.repo.eq_ignore_ascii_case(from.repo) && o.tag == tag
                })
        })
        .filter_map(|f| Some((f["name"].as_str()?, f)))
        .collect();
    let only = |test: &dyn Fn(&str) -> bool| {
        let mut found = files.iter().filter(|(name, _)| test(name));
        let first = found.next()?.1;
        found.next().is_none().then_some(first)
    };
    let own = shape(from.path, &from.tag);
    only(&|name| name.eq_ignore_ascii_case(from.path))
        .or_else(|| only(&|name| shape(name, tag) == own))
}
fn sha256(f: &Value) -> Option<&str> {
    f["digest"].as_str()?.strip_prefix("sha256:")
}
fn listed(f: &Asset, release: &Value, next: &Value) -> Value {
    let name = next["name"].as_str().unwrap_or_default();
    json!({"url":f.url,"state":"newer","tag":release["tag_name"],"published":release["published_at"],
        "add":sha256(next).is_some() && releases::filename(name),
        "next":{"url":next["browser_download_url"],"name":name,"size":next["size"],"digest":sha256(next)}})
}
// None: the newest release alone can't answer this. The list of releases can.
fn release_file(f: &Asset, latest: &Value, list: Option<&[&Value]>) -> Option<Value> {
    let same = json!({"url":f.url,"state":"same"});
    let from = origin(&f.url)?;
    let tag = latest["tag_name"].as_str()?;
    if from.tag == tag {
        return Some(same);
    }
    if let Some(next) = successor(&from, latest) {
        if sha256(next).is_some_and(|d| d.eq_ignore_ascii_case(&f.digest)) {
            return Some(same);
        }
        if order(&from.tag, tag) == Some(Ordering::Less) {
            return Some(listed(f, latest, next));
        }
    }
    let list = list?;
    let own = list.iter().position(|r| r["tag_name"] == from.tag);
    let since = &list[..own.unwrap_or(list.len())];
    // A normal release comes first, even when a test build is newer still.
    let (tests, normal): (Vec<&Value>, Vec<&Value>) =
        since.iter().partition(|r| r["prerelease"] == true);
    let count = normal.len();
    let mut trial = None;
    for (n, release) in normal.into_iter().chain(tests).enumerate() {
        let Some(next) = successor(&from, release) else {
            continue;
        };
        if sha256(next).is_some_and(|d| d.eq_ignore_ascii_case(&f.digest)) {
            return Some(same);
        }
        let ver = release["tag_name"].as_str().unwrap_or_default();
        if order(&from.tag, ver) == Some(Ordering::Greater) {
            continue;
        }
        if n < count {
            return Some(listed(f, release, next));
        }
        // A test build is only named. It never makes the saved file old.
        trial = Some(ver);
        break;
    }
    // Nothing newer offers this file. A later release may still exist without it.
    let later = since.iter().any(|r| r["tag_name"] == tag);
    Some(if own.is_none() && !later {
        // Neither is on the list, so only the date of the saved release can tell.
        json!({"url":f.url,"state":"unsure","ask":from.tag})
    } else if later && trial.is_some() {
        json!({"url":f.url,"state":"unsure","later":tag,"trial":trial})
    } else if own.is_some() {
        json!({"url":f.url,"state":"same","later":later.then_some(tag),"trial":trial})
    } else {
        json!({"url":f.url,"state":"without","tag":tag})
    })
}
/// The saved releases that a list of recent ones no longer shows.
pub(crate) fn undated(found: &Value) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in found["files"].as_array().into_iter().flatten() {
        if let Some(tag) = tag["ask"].as_str()
            && !tags.iter().any(|t| t == tag)
        {
            tags.push(tag.into());
        }
    }
    tags
}
/// Compare the known files of a GitHub project with its newest release. The
/// second value asks for the list of releases, which costs one more request.
pub(crate) fn github(files: &[&Asset], latest: &Value, list: Option<&Value>) -> (Value, bool) {
    let list = list.and_then(Value::as_array).map(|all| {
        let mut all: Vec<&Value> = all
            .iter()
            .filter(|r| r["draft"] != true && r["tag_name"].is_string())
            .collect();
        all.sort_by_key(|r| Reverse(r["published_at"].as_str().unwrap_or_default()));
        all
    });
    let mut open = false;
    let rows: Vec<Value> = files
        .iter()
        .map(|f| {
            release_file(f, latest, list.as_deref()).unwrap_or_else(|| {
                open = true;
                json!({"url":f.url,"state":"unsure"})
            })
        })
        .collect();
    (
        json!({"tag":latest["tag_name"],"published":latest["published_at"],"files":rows}),
        open,
    )
}
fn model_file(f: &Asset, page: &Value) -> Value {
    let state = |state: &str| json!({"url":f.url,"state":state});
    let (Some(from), Some(rev)) = (origin(&f.url), page["sha"].as_str()) else {
        return state("unsure");
    };
    if from.tag == rev {
        return state("same");
    }
    let Some(x) = page["siblings"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| x["rfilename"] == from.path)
    else {
        return state("gone");
    };
    let sha = x["lfs"]["sha256"].as_str();
    let size = x["size"].as_u64().or_else(|| x["lfs"]["size"].as_u64());
    // Large files are listed with a SHA-256, small ones with a Git checksum.
    let listed = if f.method == "sha256" {
        sha
    } else if sha.is_none() {
        x["blobId"].as_str()
    } else {
        None
    };
    match listed {
        Some(digest) if digest.eq_ignore_ascii_case(&f.digest) => return state("same"),
        None if size == Some(f.size) || size.is_none() => return state("unsure"),
        _ => {}
    }
    let open =
        page["private"] != true && matches!(&page["gated"], Value::Null | Value::Bool(false));
    let leaf = from.path.rsplit('/').next().unwrap_or(from.path);
    json!({"url":f.url,"state":"newer","tag":rev,"published":page["lastModified"],
        "add":open && sha.is_some() && leaf.to_ascii_lowercase().ends_with(".gguf"),
        "next":{"url":format!("https://huggingface.co/{}/resolve/{rev}/{}",from.repo,from.path),"name":leaf,"size":size,"digest":sha}})
}
/// Compare the known files of a model page by content, not by page revision.
pub(crate) fn models(files: &[&Asset], page: &Value) -> Value {
    json!({"tag":page["sha"],"published":page["lastModified"],"files":files.iter().map(|f|model_file(f,page)).collect::<Vec<_>>()})
}
/// Keep an earlier answer that needed the list of releases, while the newest
/// release is still the same one.
pub(crate) fn keep(old: &Value, mut new: Value) -> Value {
    if old["tag"] == new["tag"]
        && let (Some(old), Some(new)) = (old["files"].as_array(), new["files"].as_array_mut())
    {
        for row in new
            .iter_mut()
            .filter(|r| r["state"] == "unsure" && r["trial"].is_null())
        {
            if let Some(known) = old.iter().find(|x| x["url"] == row["url"]) {
                *row = known.clone();
            }
        }
    }
    new
}

struct Copy<'a> {
    id: &'a str,
    tag: String,
    file: &'a Asset,
}
// One file through its versions: the listed one and any newer copy added later.
struct Place<'a> {
    key: String,
    source: String,
    github: bool,
    copies: Vec<Copy<'a>>,
}
enum State<'a> {
    Same(&'a Copy<'a>, &'a Value),
    Newer(&'a Copy<'a>, &'a Value),
    Gone,
    Unsure(&'a Value),
    Unchecked,
}
// Version 0.46.32 saved a newer test build as a newer file.
fn only_test(x: &Value) -> bool {
    x["state"] == "newer" && x["test"] == true
}
impl<'a> Place<'a> {
    fn newest_copy(&'a self) -> &'a Copy<'a> {
        let mut best = &self.copies[0];
        for c in &self.copies[1..] {
            if !self.github || order(&best.tag, &c.tag) != Some(Ordering::Greater) {
                best = c;
            }
        }
        best
    }
    fn state(&'a self, found: &'a Value) -> State<'a> {
        if !found.is_object() {
            return State::Unchecked;
        }
        let row = |c: &Copy| {
            found["files"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|x| x["url"] == c.file.url)
                .unwrap_or(&Value::Null)
        };
        let mut rows = self.copies.iter().rev().map(|c| (c, row(c)));
        if let Some((c, x)) = rows
            .clone()
            .find(|(c, x)| found["tag"] == c.tag || x["state"] == "same" || only_test(x))
        {
            return State::Same(c, x);
        }
        if let Some((_, x)) = rows.clone().find(|(_, x)| x["state"] == "newer") {
            // The newer file may have been added after this check.
            let next = &x["next"];
            return match self
                .copies
                .iter()
                .find(|c| next["url"] == c.file.url || next["digest"] == c.file.digest)
            {
                // Its own answer still counts when the check knew it already.
                Some(c) if row(c)["state"] == "unsure" => State::Unsure(row(c)),
                Some(c) => State::Same(c, row(c)),
                None => State::Newer(self.newest_copy(), x),
            };
        }
        if let Some((_, x)) = rows.clone().find(|(_, x)| x["state"] == "unsure") {
            State::Unsure(x)
        } else if rows.any(|(_, x)| x["state"].is_string()) {
            State::Gone
        } else {
            State::Unchecked
        }
    }
}
struct Line<'a> {
    item: &'a Item,
    added: Vec<&'a str>,
    places: Vec<Place<'a>>,
}
impl<'a> Line<'a> {
    fn new(item: &'a Item) -> Option<Self> {
        let mut places: Vec<Place> = Vec::new();
        for file in &item.files {
            let Some(from) = checkable(&file.url) else {
                continue;
            };
            let github = from.kind == "github";
            let source = format!("{}:{}", from.kind, from.repo);
            let name = if github {
                shape(from.path, &from.tag)
            } else {
                from.path.to_owned()
            };
            places.push(Place {
                key: format!("{}/{name}", source.to_ascii_lowercase()),
                source,
                github,
                copies: vec![Copy {
                    id: &item.id,
                    tag: from.tag,
                    file,
                }],
            });
        }
        (!places.is_empty()).then_some(Self {
            item,
            added: vec![],
            places,
        })
    }
    // An addition that only has files of this title is another version of it.
    fn join(&mut self, it: &'a Item) -> bool {
        let Some(other) = Line::new(it) else {
            return false;
        };
        if !other
            .places
            .iter()
            .all(|p| self.places.iter().any(|q| q.key == p.key))
        {
            return false;
        }
        for place in other.places {
            if let Some(own) = self.places.iter_mut().find(|q| q.key == place.key) {
                own.copies.extend(place.copies);
            }
        }
        self.added.push(&it.id);
        true
    }
    fn result(&self, observations: &Value) -> Value {
        let mut sources: Vec<&str> = Vec::new();
        let (mut files, mut gone) = (Vec::new(), Vec::new());
        let (mut have, mut newest) = (Value::Null, Value::Null);
        // The newest version without this file, and a test build that has it.
        let (mut later, mut trial) = (Value::Null, Value::Null);
        let mut also = |x: &Value| {
            let test = &x[if only_test(x) { "tag" } else { "trial" }];
            for (kept, found) in [(&mut later, &x["later"]), (&mut trial, test)] {
                if !found.is_null() {
                    *kept = found.clone();
                }
            }
        };
        let (mut unchecked, mut unsure) = (false, false);
        let (mut at, mut failed) = (Value::Null, Value::Null);
        for place in &self.places {
            let seen = observations.as_array().into_iter().flatten().find(|x| {
                x["kind"]
                    .as_str()
                    .zip(x["repo"].as_str())
                    .is_some_and(|(kind, repo)| {
                        place
                            .source
                            .split_once(':')
                            .is_some_and(|(k, r)| k == kind && r.eq_ignore_ascii_case(repo))
                    })
            });
            let seen = seen.unwrap_or(&Value::Null);
            if !sources.contains(&place.source.as_str()) {
                sources.push(&place.source);
                if seen["available"] == false {
                    failed = json!(seen["why"].as_str().unwrap_or_default());
                }
                // The oldest answer counts for a title from several projects.
                if let Some(n) = seen["found"]["at"].as_u64() {
                    at = json!(at.as_u64().map_or(n, |old| old.min(n)));
                }
            }
            let copy = |c: &Copy| json!({"id":c.id,"tag":place.github.then_some(&c.tag)});
            match place.state(&seen["found"]) {
                State::Same(c, x) => {
                    if newest.is_null() || c.id != self.item.id {
                        newest = copy(c);
                    }
                    also(x);
                }
                State::Newer(c, x) => {
                    if have.is_null() {
                        have = copy(c);
                    }
                    files.push(json!({"source":place.source,"name":x["next"]["name"],"size":x["next"]["size"],"url":x["next"]["url"],
                        "tag":if place.github {x["tag"].clone()} else {Value::Null},"published":x["published"],"add":x["add"]}));
                }
                State::Gone => gone.push(place.copies[0].file.filename()),
                State::Unsure(x) => {
                    unsure = true;
                    also(x);
                }
                State::Unchecked => unchecked = true,
            }
        }
        let state = if !files.is_empty() {
            "newer"
        } else if unchecked {
            "unchecked"
        } else if unsure {
            "unsure"
        } else if !gone.is_empty() {
            "gone"
        } else {
            "same"
        };
        let mut row = json!({"id":self.item.id,"added":self.added,"sources":sources,"state":state,"at":at,"failed":failed,
            "have":have,"newest":newest,"later":later,"trial":trial,"files":files,"gone":gone});
        if self.item.group == "extras" {
            row["item"] = json!({"id":self.item.id,"name":self.item.name,"role":self.item.role,"link":self.item.link});
        }
        row
    }
}
/// One row for each title with files from GitHub or Hugging Face. A newer copy
/// the owner added belongs to the title it continues.
pub(crate) fn lines(catalog: &Catalog, extras: &[Item], observations: &Value) -> Vec<Value> {
    let mut lines: Vec<Line> = catalog.items.iter().filter_map(Line::new).collect();
    for it in extras {
        let mut joined = false;
        for line in &mut lines {
            joined |= line.join(it);
        }
        if !joined && let Some(line) = Line::new(it) {
            lines.push(line);
        }
    }
    lines.iter().map(|line| line.result(observations)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn asset(url: &str, digest: &str, size: u64) -> Asset {
        Asset {
            path: format!("Test/{}", url.rsplit('/').next().unwrap()),
            url: url.into(),
            size,
            method: if digest.len() == 40 {
                "git-blob-sha1".into()
            } else {
                "sha256".into()
            },
            digest: digest.into(),
        }
    }
    fn item(id: &str, group: &str, files: Vec<Asset>) -> Item {
        Item {
            id: id.into(),
            package: id.into(),
            group: group.into(),
            kind: String::new(),
            name: id.into(),
            role: "GitHub".into(),
            link: "https://github.com/org/tool".into(),
            note: String::new(),
            bytes: files.iter().map(|f| f.size).sum(),
            files,
        }
    }
    fn program(repo: &str, tag: &str, name: &str, digest: char) -> Asset {
        asset(
            &format!("https://github.com/{repo}/releases/download/{tag}/{name}"),
            &digest.to_string().repeat(64),
            10,
        )
    }
    // Every version has its own bytes.
    fn digest(tag: &str, name: &str) -> String {
        blake3::hash(format!("{tag}/{name}").as_bytes()).to_string()
    }
    fn release(repo: &str, tag: &str, day: &str, names: &[&str]) -> Value {
        json!({"tag_name":tag,"draft":false,"prerelease":false,"published_at":day,"assets":names.iter().map(|n|
            json!({"name":n,"state":"uploaded","size":20,"digest":format!("sha256:{}",digest(tag,n)),
                "browser_download_url":format!("https://github.com/{repo}/releases/download/{tag}/{n}")})).collect::<Vec<_>>()})
    }
    fn catalog(items: Vec<Item>) -> Catalog {
        let mut catalog = Catalog::open().unwrap();
        catalog.items = items;
        catalog
    }

    #[test]
    fn versions_compare_only_within_one_pattern() {
        for (old, new) in [
            ("v0.40.25", "v0.40.26"),
            ("v0.40.9", "v0.40.10"),
            ("b13368", "b13402"),
            ("26.06", "26.07"),
            ("1.9.9", "v2.0"),
            ("3.9", "3.9.1"),
            ("v2.56.1.windows.2", "v2.57.0.windows.1"),
            ("v2.56.1.windows.1", "v2.56.1.windows.2"),
            ("master-1281-b76a6c3", "master-1352-400a530"),
            ("model-files-v1.1", "model-files-v1.2"),
            ("9999999999999999999998", "9999999999999999999999"),
        ] {
            assert_eq!(order(old, new), Some(Ordering::Less), "{old} {new}");
            assert_eq!(order(new, old), Some(Ordering::Greater), "{new} {old}");
        }
        for (a, b) in [
            ("b5907", "v1.9.6"),
            ("model-files-v1.1", "v0.5.0"),
            ("v3.9", "v3.9-beta"),
            ("v2.56.1.windows.1", "v2.56.1.linux.2"),
            ("1.0-alpha2", "1.0-beta1"),
            ("v1.0", "1.0"),
            ("master-1281-b76a6c3", "master-1281-400a530"),
            ("nightly", "nightly"),
            ("", "v1"),
        ] {
            let expected = if a.is_empty() {
                Some(Ordering::Less)
            } else {
                None
            };
            assert_eq!(order(a, b), expected, "{a} {b}");
        }
    }

    // Every program Vault lists, with the names its next release would have.
    #[test]
    fn each_listed_program_finds_its_next_file() -> anyhow::Result<()> {
        let next: &[(&str, &str, &[&str])] = &[
            (
                "ggml-org/llama.cpp",
                "b13402",
                &[
                    "llama-b13402-bin-win-cpu-x64.zip",
                    "llama-b13402-bin-win-vulkan-x64.zip",
                    "llama-b13402-bin-win-cuda-13.5-x64.zip",
                    "llama-b13402-bin-ubuntu-vulkan-x64.tar.gz",
                    "llama-b13402-bin-ubuntu-x64.tar.gz",
                    "llama-b13402-bin-macos-arm64.tar.gz",
                    "llama-b13402-bin-macos-x64.tar.gz",
                    "llama-b13402-bin-ubuntu-arm64.tar.gz",
                    "llama-b13402-bin-win-cpu-arm64.zip",
                    "llama-b13402-bin-win-vulkan-arm64.zip",
                    "cudart-llama-bin-win-cuda-13.5-x64.zip",
                ],
            ),
            (
                "ggml-org/whisper.cpp",
                "b6010",
                &[
                    "whisper-bin-x64.zip",
                    "whisper-bin-Win32.zip",
                    "whisper-blas-bin-x64.zip",
                    "whisper-b6010-xcframework.zip",
                ],
            ),
            (
                "kiwix/kiwix-js-pwa",
                "v3.9.4",
                &[
                    "kiwix_js_windows-3.9.4-N-win-x64.zip",
                    "kiwix_js_windows-3.9.4-N-win-ia32.zip",
                ],
            ),
            (
                "LostRuins/koboldcpp",
                "v1.128",
                &[
                    "koboldcpp-nocuda.exe",
                    "koboldcpp.exe",
                    "koboldcpp-oldpc.exe",
                ],
            ),
            (
                "ollama/ollama",
                "v0.40.26",
                &[
                    "ollama-windows-amd64.zip",
                    "ollama-windows-amd64-rocm.zip",
                    "ollama-windows-amd64-mlx.zip",
                    "ollama-windows-arm64.zip",
                    "OllamaSetup.exe",
                ],
            ),
            (
                "ip7z/7zip",
                "26.07",
                &[
                    "7z2607-x64.exe",
                    "7z2607-arm64.exe",
                    "7z2607.exe",
                    "7z2607-x64.msi",
                ],
            ),
            (
                "restic/restic",
                "v0.20.1",
                &[
                    "restic_0.20.1_windows_amd64.zip",
                    "restic_0.20.1_windows_386.zip",
                ],
            ),
            (
                "pbatard/rufus",
                "v4.17",
                &["rufus-4.17p.exe", "rufus-4.17.exe", "rufus-4.17_x86.exe"],
            ),
            (
                "rescuezilla/rescuezilla",
                "2.6.3",
                &[
                    "rescuezilla-2.6.3-64bit.resolute.iso",
                    "rescuezilla-2.6.3-64bit.noble.iso",
                ],
            ),
            (
                "git-for-windows/git",
                "v2.57.0.windows.1",
                &[
                    "PortableGit-2.57.0-64-bit.7z.exe",
                    "Git-2.57.0-64-bit.exe",
                    "PortableGit-2.57.0-arm64.7z.exe",
                ],
            ),
            (
                "BurntSushi/ripgrep",
                "16.1.0",
                &[
                    "ripgrep-16.1.0-x86_64-pc-windows-msvc.zip",
                    "ripgrep-16.1.0-x86_64-pc-windows-gnu.zip",
                ],
            ),
            (
                "zealdocs/zeal",
                "v0.9.3",
                &[
                    "zeal-0.9.3-portable-windows-x64.zip",
                    "zeal-0.9.3-windows-x64.msi",
                ],
            ),
            (
                "jgm/pandoc",
                "3.15.1",
                &[
                    "pandoc-3.15.1-windows-x86_64.zip",
                    "pandoc-3.15.1-windows-x86_64.msi",
                ],
            ),
            (
                "cyanfish/naps2",
                "v8.6.2",
                &["naps2-8.6.2-win-x64.zip", "naps2-8.6.2-win-arm64.zip"],
            ),
            (
                "astral-sh/uv",
                "0.14.1",
                &[
                    "uv-x86_64-pc-windows-msvc.zip",
                    "uv-aarch64-pc-windows-msvc.zip",
                ],
            ),
            (
                "leejet/stable-diffusion.cpp",
                "master-1352-400a530",
                &[
                    "cudart-sd-bin-win-cu12-x64.zip",
                    "sd-master-400a530-bin-win-cpu-x64.zip",
                    "sd-master-400a530-bin-win-vulkan-x64.zip",
                    "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
                ],
            ),
        ];
        let catalog = Catalog::open()?;
        let mut checked = 0;
        for f in catalog
            .files()
            .filter(|f| f.url.starts_with("https://github.com/"))
        {
            let from = origin(&f.url).unwrap();
            let Some((repo, tag, names)) = next.iter().find(|(repo, ..)| *repo == from.repo) else {
                assert_eq!(from.repo, "thewh1teagle/kokoro-onnx");
                continue;
            };
            let newest = release(repo, tag, "2027-01-02", names);
            let (found, open) = github(&[f], &newest, None);
            assert_eq!(found["files"][0]["state"], "newer", "{}", f.url);
            assert!(!open);
            let name = found["files"][0]["next"]["name"].as_str().unwrap();
            let same = |s: &str| s.contains("arm64") || s.contains("aarch64");
            assert_eq!(same(from.path), same(name));
            // Without its version, the new name is the saved name.
            assert_eq!(shape(name, tag), shape(from.path, &from.tag));
            checked += 1;
        }
        assert_eq!(checked, 24);
        Ok(())
    }

    #[test]
    fn a_new_program_version_needs_a_matching_file() {
        let repo = "ollama/ollama";
        let own = program(repo, "v0.40.25", "ollama-windows-amd64.zip", 'a');
        let check = |latest: &Value, list: Option<&Value>| github(&[&own], latest, list);
        let names = ["ollama-windows-amd64.zip", "ollama-windows-arm64.zip"];
        let latest = release(repo, "v0.40.26", "2026-12-24", &names);
        let (found, open) = check(&latest, None);
        assert!(!open);
        assert_eq!(found["tag"], "v0.40.26");
        let row = &found["files"][0];
        assert_eq!(
            (&row["state"], &row["add"]),
            (&json!("newer"), &json!(true))
        );
        assert_eq!(row["next"]["name"], names[0]);
        assert_eq!(row["next"]["digest"], digest("v0.40.26", names[0]));
        // The same version, or the same bytes under another version, is nothing new.
        let same = release(repo, "v0.40.25", "2026-12-20", &names);
        assert_eq!(check(&same, None).0["files"][0]["state"], "same");
        let mut copy = own.clone();
        copy.digest = digest("v0.40.26", names[0]).to_ascii_uppercase();
        assert_eq!(
            github(&[&copy], &latest, None).0["files"][0]["state"],
            "same"
        );
        // A file without a published checksum is newer, but Vault can't add it.
        let mut bare = latest.clone();
        bare["assets"][0]["digest"] = Value::Null;
        let row = check(&bare, None).0["files"][0].clone();
        assert_eq!(
            (&row["state"], &row["add"]),
            (&json!("newer"), &json!(false))
        );
        // Links to another project or an unfinished upload never count.
        for (key, value) in [
            (
                "browser_download_url",
                json!(
                    "https://github.com/other/ollama/releases/download/v0.40.26/ollama-windows-amd64.zip"
                ),
            ),
            (
                "browser_download_url",
                json!("https://example.invalid/ollama-windows-amd64.zip"),
            ),
            ("state", json!("new")),
            ("size", json!(0)),
        ] {
            let mut odd = latest.clone();
            odd["assets"][0][key] = value;
            let (found, open) = check(&odd, None);
            assert!(open && found["files"][0]["state"] == "unsure", "{key}");
        }
        // Two files that differ only by a number leave the choice to the owner.
        let twin = release(
            repo,
            "v2",
            "2026-12-24",
            &["tool-v2-a.zip", "tool-v2-a.zip"],
        );
        let tool = program(repo, "v1", "tool-v1-a.zip", 'a');
        assert!(github(&[&tool], &twin, None).1);
    }

    // whisper.cpp marks a source-only version as its latest one. The programs
    // are in test builds that count differently.
    #[test]
    fn earlier_releases_settle_what_the_newest_one_cannot() {
        let repo = "ggml-org/whisper.cpp";
        let names = ["whisper-bin-x64.zip", "whisper-bin-Win32.zip"];
        let own = program(repo, "b5907", names[0], 'a');
        let build = |tag: &str, day: &str| {
            let mut r = release(repo, tag, day, &names);
            r["prerelease"] = json!(true);
            r
        };
        let latest = release(repo, "v1.9.6", "2026-11-23T17:51:11Z", &[]);
        assert!(github(&[&own], &latest, None).1);
        let (mine, before) = (
            build("b5907", "2026-11-20T15:48:53Z"),
            build("b5454", "2026-10-06T16:51:27Z"),
        );
        // The provider's order doesn't matter, only the dates do.
        let list = json!([
            before,
            latest,
            mine,
            release(repo, "v1.9.5", "2026-10-06T17:39:17Z", &[])
        ]);
        let (found, open) = github(&[&own], &latest, Some(&list));
        assert!(!open);
        assert_eq!(found["files"][0]["state"], "same");
        assert_eq!(found["files"][0]["later"], "v1.9.6");
        // A newer version is out, but only test builds have the file. No thumbs up.
        let list = json!([build("b6010", "2026-12-02T10:00:00Z"), latest, mine]);
        let row = github(&[&own], &latest, Some(&list)).0["files"][0].clone();
        assert_eq!(
            (&row["state"], &row["later"], &row["trial"]),
            (&json!("unsure"), &json!("v1.9.6"), &json!("b6010"))
        );
        // A normal version with the file wins over an even newer test build.
        let list = json!([
            build("b6010", "2026-12-02T10:00:00Z"),
            latest,
            release(repo, "b5950", "2026-11-22T10:00:00Z", &names),
            mine
        ]);
        let row = github(&[&own], &latest, Some(&list)).0["files"][0].clone();
        assert_eq!((&row["tag"], &row["add"]), (&json!("b5950"), &json!(true)));
        // Older than the whole list, and only a test build has the file.
        let list = json!([latest, build("b5907", "2026-11-20")]);
        let ancient = program(repo, "b100", names[0], 'a');
        let row = github(&[&ancient], &latest, Some(&list)).0["files"][0].clone();
        assert_eq!(
            (&row["state"], &row["trial"]),
            (&json!("unsure"), &json!("b5907"))
        );
        // A draft is not a release, and nothing here has the file.
        let mut draft = build("b7000", "2026-12-03");
        draft["draft"] = json!(true);
        let row = github(&[&ancient], &latest, Some(&json!([draft, latest]))).0["files"][0].clone();
        assert_eq!(
            (&row["state"], &row["tag"]),
            (&json!("without"), &json!("v1.9.6"))
        );
        // An older line that is still maintained is not newer.
        let ahead = program(repo, "v3.0.0", names[0], 'a');
        let old = release(repo, "v2.9.9", "2026-12-01", &names);
        let list = json!([old, release(repo, "v3.0.0", "2026-10-01", &names)]);
        assert_eq!(
            github(&[&ahead], &old, Some(&list)).0["files"][0]["state"],
            "same"
        );
    }

    // llama.cpp publishes many test builds a day. Its normal version has no
    // programs and names one of those builds, which is the saved one here.
    #[test]
    fn test_builds_never_make_a_saved_file_old() {
        let repo = "ggml-org/llama.cpp";
        let name = |tag: &str| format!("llama-{tag}-bin-win-cpu-x64.zip");
        let own = program(repo, "b13368", &name("b13368"), 'a');
        let build = |tag: &str, day: &str| {
            let mut r = release(repo, tag, day, &[&name(tag)]);
            r["prerelease"] = json!(true);
            r
        };
        let latest = release(repo, "v1.2.0", "2026-12-16T10:52:54Z", &[]);
        let recent = [
            build("b13805", "2026-12-29T16:46:01Z"),
            build("b13790", "2026-12-28T09:00:00Z"),
        ];
        let answer = |list: &[Value]| github(&[&own], &latest, Some(&json!(list))).0;
        // The saved build is not on the list any more. Nothing is claimed yet.
        let open = answer(&recent);
        assert_eq!(open["files"][0]["state"], "unsure");
        assert!(open["files"][0]["trial"].is_null());
        assert_eq!(undated(&open), ["b13368"]);
        let dated = |day: &str| {
            let mut all = recent.to_vec();
            all.extend([build("b13368", day), latest.clone()]);
            let found = answer(&all);
            assert!(undated(&found).is_empty());
            found["files"][0].clone()
        };
        let row = dated("2026-12-16T10:53:20Z");
        assert_eq!(
            (&row["state"], &row["later"], &row["trial"]),
            (&json!("same"), &Value::Null, &json!("b13805"))
        );
        // The same build is not current once a normal version came after it.
        let row = dated("2026-12-15T08:00:00Z");
        assert_eq!(
            (&row["state"], &row["later"], &row["trial"]),
            (&json!("unsure"), &json!("v1.2.0"), &json!("b13805"))
        );
        // The page gets both names. A lighter lookup keeps this answer.
        let catalog = catalog(vec![item("llama", "software", vec![own.clone()])]);
        let shown = |row: &Value| {
            let found = json!({"at":7,"tag":"v1.2.0","files":[row]});
            let seen = json!([{"kind":"github","repo":repo,"available":true,"found":found}]);
            lines(&catalog, &[], &seen)[0].clone()
        };
        let line = shown(&row);
        assert_eq!(
            (&line["state"], &line["later"], &line["trial"]),
            (&json!("unsure"), &json!("v1.2.0"), &json!("b13805"))
        );
        let old = json!({"tag":"v1.2.0","files":[{"url":own.url,"state":"same"}]});
        let new = |row: &Value| json!({"tag":"v1.2.0","files":[row]});
        assert_eq!(keep(&old, new(&row))["files"][0]["state"], "unsure");
        assert_eq!(keep(&old, open)["files"][0]["state"], "same");
        // An answer saved by 0.46.32 is read the new way, without another check.
        let line = shown(
            &json!({"url":own.url,"state":"newer","tag":"b13805","test":true,"add":false,
            "next":{"url":"https://github.com/x","name":name("b13805"),"size":9,"digest":"c"}}),
        );
        assert_eq!(
            (&line["state"], &line["trial"], &line["files"]),
            (&json!("same"), &json!("b13805"), &json!([]))
        );
        assert_eq!(line["newest"], json!({"id":"llama","tag":"b13368"}));
    }

    #[test]
    fn a_model_page_counts_only_when_its_files_change() {
        let base = "https://huggingface.co/rhasspy/piper-voices/resolve";
        let (old, rev) = ("9".repeat(40), "b".repeat(40));
        let voice = asset(&format!("{base}/{old}/en/voice.onnx"), &"5".repeat(64), 63);
        let config = asset(
            &format!("{base}/{old}/en/voice.onnx.json"),
            &"c".repeat(40),
            48,
        );
        let page = |sha: &str, blob: &str| {
            json!({"sha":rev,"lastModified":"2026-12-28T20:35:42.000Z","siblings":[
                {"rfilename":"README.md","size":9,"blobId":"0"},
                {"rfilename":"en/voice.onnx","size":63,"blobId":"1","lfs":{"sha256":sha,"size":63}},
                {"rfilename":"en/voice.onnx.json","size":48,"blobId":blob}]})
        };
        let files = [&voice, &config];
        let states = |v: &Value| -> Vec<String> {
            models(&files, v)["files"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["state"].as_str().unwrap().into())
                .collect()
        };
        assert_eq!(
            states(&page(&"5".repeat(64), &"c".repeat(40))),
            ["same", "same"]
        );
        assert_eq!(
            states(&page(&"6".repeat(64), &"c".repeat(40))),
            ["newer", "same"]
        );
        // Newer, but not a type that can be added from a model page.
        let voices = models(&files, &page(&"6".repeat(64), &"c".repeat(40)));
        assert_eq!(voices["files"][0]["add"], false);
        assert_eq!(
            states(&page(&"5".repeat(64), &"d".repeat(40))),
            ["same", "newer"]
        );
        let mut short = page(&"5".repeat(64), &"c".repeat(40));
        short["siblings"].as_array_mut().unwrap().pop();
        assert_eq!(states(&short), ["same", "gone"]);
        // A listing without checksums can't settle it, so nothing is claimed.
        let bare = json!({"sha":rev,"siblings":[{"rfilename":"en/voice.onnx"},{"rfilename":"en/voice.onnx.json"}]});
        assert_eq!(states(&bare), ["unsure", "unsure"]);
        // The page may say the same revision without repeating its files.
        assert_eq!(states(&json!({"sha":old})), ["same", "same"]);
        // Only GGUF files from open pages can be added.
        let gguf = asset(
            &format!("https://huggingface.co/org/m/resolve/{old}/m-Q4_K_M.gguf"),
            &"5".repeat(64),
            63,
        );
        let mut page = json!({"sha":rev,"siblings":[{"rfilename":"m-Q4_K_M.gguf","size":70,"lfs":{"sha256":"7".repeat(64),"size":70}}]});
        let row = models(&[&gguf], &page)["files"][0].clone();
        assert_eq!(
            (&row["state"], &row["add"], &row["next"]["size"]),
            (&json!("newer"), &json!(true), &json!(70))
        );
        assert_eq!(
            row["next"]["url"],
            format!("https://huggingface.co/org/m/resolve/{rev}/m-Q4_K_M.gguf")
        );
        // The review of the same page has to offer exactly this file.
        page["id"] = json!("org/m");
        let review = crate::releases::model("org/m", &page).unwrap();
        for key in ["url", "digest", "size"] {
            assert_eq!(review["options"][0]["files"][0][key], row["next"][key]);
        }
        page["gated"] = json!("manual");
        assert_eq!(models(&[&gguf], &page)["files"][0]["add"], false);
        for text in [
            "README.md",
            "LICENSE",
            "docs/license.txt",
            ".gitattributes",
            "en/MODEL_CARD",
        ] {
            assert!(page_text(text), "{text}");
        }
        for file in [
            "config.json",
            "merges.txt",
            "chat_template.jinja",
            "a.safetensors",
        ] {
            assert!(!page_text(file), "{file}");
        }
    }

    #[test]
    fn an_added_copy_continues_its_title() {
        let repo = "org/tool";
        let own =
            |tag: &str, digest| program(repo, tag, &format!("tool-{}-x64.zip", &tag[1..]), digest);
        let catalog = catalog(vec![
            item("tool", "software", vec![own("v1.0", 'a')]),
            item(
                "book",
                "read",
                vec![asset(
                    "https://download.kiwix.org/zim/a.zim",
                    &"a".repeat(64),
                    1,
                )],
            ),
        ]);
        let seen = |extras: &[Item], latest: &str| {
            let files = known(&catalog, extras, "github", "Org/Tool");
            let mut found = github(
                &files,
                &release(
                    repo,
                    latest,
                    "2026-12-24",
                    &[&format!("tool-{}-x64.zip", &latest[1..]), "tool-arm64.zip"],
                ),
                None,
            )
            .0;
            found["at"] = json!(7);
            json!([{"kind":"github","repo":repo,"available":true,"found":found}])
        };
        let row = |extras: &[Item], seen: &Value| {
            let rows = lines(&catalog, extras, seen);
            assert_eq!(rows.len(), 1, "books are not listed, copies are folded in");
            rows[0].clone()
        };
        assert_eq!(row(&[], &json!([]))["state"], "unchecked");
        let first = seen(&[], "v1.1");
        let open = row(&[], &first);
        assert_eq!((&open["state"], &open["at"]), (&json!("newer"), &json!(7)));
        assert_eq!(open["have"], json!({"id":"tool","tag":"v1.0"}));
        assert_eq!(open["files"][0]["tag"], "v1.1");
        assert_eq!(open["files"][0]["source"], "github:org/tool");
        // Adding the new file settles the title without another check.
        let mut next = own("v1.1", 'e');
        next.size = 20;
        let copy = item("extra-next", "extras", vec![next]);
        let done = row(std::slice::from_ref(&copy), &first);
        assert_eq!(
            (&done["state"], &done["added"]),
            (&json!("same"), &json!(["extra-next"]))
        );
        assert_eq!(done["newest"], json!({"id":"extra-next","tag":"v1.1"}));
        // Also when the newest release has no files and an earlier one gave the answer.
        let bare = release(repo, "v2.0", "2026-12-26", &[]);
        let list = json!([
            bare,
            release(repo, "v1.1", "2026-12-24", &["tool-1.1-x64.zip"])
        ]);
        let found = github(&known(&catalog, &[], "github", repo), &bare, Some(&list)).0;
        let listed = json!([{"kind":"github","repo":repo,"available":true,"found":found}]);
        assert_eq!(row(&[], &listed)["files"][0]["tag"], "v1.1");
        assert_eq!(row(std::slice::from_ref(&copy), &listed)["state"], "same");
        // The next version compares with the newest copy, in any order.
        let older = item("extra-old", "extras", vec![own("v0.9", 'b')]);
        for extras in [[copy.clone(), older.clone()], [older, copy]] {
            let later = row(&extras, &seen(&extras, "v1.2"));
            assert_eq!(later["state"], "newer");
            assert_eq!(later["have"]["tag"], "v1.1");
            assert_eq!(row(&extras, &seen(&extras, "v1.1"))["state"], "same");
        }
        // Another file of the project is its own title.
        let other = item(
            "extra-arm",
            "extras",
            vec![program(repo, "v1.1", "tool-arm64.zip", 'c')],
        );
        let rows = lines(&catalog, std::slice::from_ref(&other), &seen(&[], "v1.1"));
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (&rows[1]["state"], &rows[1]["item"]["id"]),
            (&json!("same"), &json!("extra-arm"))
        );
        // A failed check keeps the last answer and says so.
        let mut failed = first.clone();
        failed[0]["available"] = json!(false);
        failed[0]["why"] = json!("limit");
        assert_eq!(
            (&row(&[], &failed)["state"], &row(&[], &failed)["failed"]),
            (&json!("newer"), &json!("limit"))
        );
        assert!(row(&[], &first)["failed"].is_null());
    }

    #[test]
    fn titles_from_several_projects_need_every_answer() {
        let file = |repo: &str, name: &str| {
            asset(
                &format!(
                    "https://huggingface.co/{repo}/resolve/{}/{name}",
                    "9".repeat(40)
                ),
                &"5".repeat(64),
                63,
            )
        };
        let catalog = catalog(vec![item(
            "image",
            "ai",
            vec![
                file("a/main", "main.gguf"),
                file("b/text", "text.gguf"),
                file("b/text", "README.md"),
            ],
        )]);
        let found = |at: u64, state: Value| json!({"at":at,"tag":"b","files":[state]});
        let same = |f: &Asset| json!({"url":f.url,"state":"same"});
        let files = &catalog.items[0].files;
        let one = json!([{"kind":"models","repo":"a/main","found":found(9, same(&files[0]))}]);
        assert_eq!(lines(&catalog, &[], &one)[0]["state"], "unchecked");
        let both = |state: Value| json!([{"kind":"models","repo":"a/main","found":found(9, same(&files[0]))},{"kind":"models","repo":"b/text","found":found(4, state)}]);
        let row = |state: Value| lines(&catalog, &[], &both(state))[0].clone();
        assert_eq!(
            (&row(same(&files[1]))["state"], &row(same(&files[1]))["at"]),
            (&json!("same"), &json!(4))
        );
        assert_eq!(
            row(same(&files[1]))["sources"],
            json!(["models:a/main", "models:b/text"])
        );
        let gone = row(json!({"url":files[1].url,"state":"gone"}));
        assert_eq!(
            (&gone["state"], &gone["gone"]),
            (&json!("gone"), &json!(["text.gguf"]))
        );
        assert_eq!(
            row(json!({"url":files[1].url,"state":"unsure"}))["state"],
            "unsure"
        );
        // An answer that needed more requests survives a lighter lookup.
        let old = found(4, json!({"url":files[1].url,"state":"gone"}));
        let new = found(5, json!({"url":files[1].url,"state":"unsure"}));
        assert_eq!(keep(&old, new.clone())["files"][0]["state"], "gone");
        let mut moved = new;
        moved["tag"] = json!("c");
        assert_eq!(keep(&old, moved)["files"][0]["state"], "unsure");
    }
}
