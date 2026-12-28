//! Compare model name generations separately from revisions of one repository.
//! Only parse a few explicit naming patterns. No remote requests here.
use crate::{catalog::Catalog, discover};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    sync::LazyLock,
};

static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
 r"(?i)^(qwen|gemma|(?:meta-)?llama|glm|mistral-small|devstral-small)[-_]?([1-9][0-9]?(?:\.[0-9]{1,3}){0,2})",
 r"(?:[-_](coder|embedding))?",
 r"((?:[-_](?:[0-9]{1,3}(?:\.[0-9]+)?b|a[0-9]+b|gguf|instruct|it|base|chat|bf16|fp8|awq|gptq|[0-9]{4}|next|flash|scout|maverick|[0-9]+e))*)$"
)).unwrap()
});

struct Model {
    family: &'static str,
    publisher: &'static str,
    version: String,
    rank: u32,
    conversion: bool,
}
fn identify(repo: &str) -> Option<Model> {
    if !discover::repo(repo) {
        return None;
    }
    let (owner, name) = repo.split_once('/')?;
    let lower = name.to_ascii_lowercase();
    let m = NAME.captures(&lower)?;
    let role = m.get(3).map_or("", |x| x.as_str());
    let (family, publisher) = match (&m[1], role) {
        ("qwen", "") => ("Qwen", "Qwen"),
        ("qwen", "coder") => ("Qwen Coder", "Qwen"),
        ("qwen", "embedding") => ("Qwen Embedding", "Qwen"),
        ("gemma", "") => ("Gemma", "google"),
        ("llama" | "meta-llama", "") => ("Llama", "meta-llama"),
        ("glm", "") => ("GLM", "zai-org"),
        ("mistral-small", "") => ("Mistral Small", "mistralai"),
        ("devstral-small", "") => ("Devstral Small", "mistralai"),
        _ => return None,
    };
    let conversion = !owner.eq_ignore_ascii_case(publisher);
    if conversion
        && !["unsloth", "ggml-org"]
            .iter()
            .any(|s| owner.eq_ignore_ascii_case(s))
    {
        return None;
    }
    // Keep model size, active parameters, file format and date suffixes out of the rank.
    let version = m[2].to_owned();
    let mut digits = [0u32; 3];
    for (slot, n) in digits.iter_mut().zip(version.split('.')) {
        *slot = n.parse().ok()?;
    }
    let rank = digits[0] * 1_000_000 + digits[1] * 1000 + digits[2];
    Some(Model {
        family,
        publisher,
        version,
        rank,
        conversion,
    })
}

#[derive(Default)]
struct Line {
    publisher: &'static str,
    entries: Vec<Value>,
}

pub fn compare(catalog: &Catalog, feed: &Value) -> Value {
    let mut lines = BTreeMap::<&str, Line>::new();
    let mut seen = HashSet::new();
    for item in &catalog.items {
        let Some(repo) = item
            .files
            .first()
            .and_then(|x| x.url.strip_prefix("https://huggingface.co/"))
            .and_then(|p| p.split_once("/resolve/"))
            .map(|t| t.0)
        else {
            continue;
        };
        let Some(m) = identify(repo) else { continue };
        let line = lines.entry(m.family).or_default();
        line.publisher = m.publisher;
        line.entries
            .push(json!({"id":item.id,"version":m.version,"rank":m.rank,"repo":repo}));
        seen.insert(repo.to_ascii_lowercase());
    }
    let mut saved: Vec<_> = feed["searches"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(std::iter::once(&feed["models"]))
        .filter(|s| s["kind"] == "models")
        .collect();
    saved.sort_by_key(|v| std::cmp::Reverse(v["at"].as_u64().unwrap_or_default()));
    for snapshot in &saved {
        for row in snapshot["items"].as_array().into_iter().flatten() {
            let Some(repo) = row["repo"].as_str() else {
                continue;
            };
            if !seen.insert(repo.to_ascii_lowercase()) {
                continue;
            }
            let Some(m) = identify(repo) else { continue };
            let Some(line) = lines.get_mut(m.family) else {
                continue;
            };
            line.entries
                .push(json!({"repo":repo,"version":m.version,"rank":m.rank,
                "at":snapshot["at"],"conversion":m.conversion}));
        }
    }
    Value::Array(
        lines
            .into_iter()
            .map(|(name, mut l)| {
                l.entries.sort_by_key(|r| {
                    (
                        std::cmp::Reverse(r["rank"].as_u64()),
                        r["conversion"].as_bool(),
                    )
                });
                json!({"name":name,"publisher":l.publisher,"entries":l.entries})
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_generation_size_release_and_use() {
        let model = |id: &str| identify(id).unwrap();
        let rank = |id: &str| model(id).rank;
        assert!(rank("Qwen/Qwen3.10-4B") > rank("unsloth/Qwen3.8-27B-GGUF"));
        assert!(rank("Qwen/Qwen3.8.1-4B") > rank("Qwen/Qwen3.8-4B"));
        assert_eq!(
            rank("Qwen/Qwen3.8-4B"),
            rank("ggml-org/Qwen3.8.0-35B-A3B-2507-GGUF")
        );
        assert_eq!(
            model("Qwen/Qwen3-Embedding-0.6B-GGUF").family,
            "Qwen Embedding"
        );
        assert_eq!(model("unsloth/Qwen3-Coder-Next-GGUF").family, "Qwen Coder");
        assert!(model("unsloth/gemma-4-26B-A4B-it-GGUF").conversion);
        assert_eq!(
            model("meta-llama/Meta-Llama-3.1-8B-Instruct").version,
            "3.1"
        );
        for id in [
            "QwenClone/Qwen7-8B",
            "Qwen/Qwen-27B",
            "Qwen/Qwen3.8-VL-8B",
            "Qwen/Qwen4.1-test",
            "google/gemma-5-lora",
            "unsloth/TranslateGemma-5-12b",
            "Qwen/Qwen2027-4B",
            "Qwen/Qwen3.8-4B-Distill",
            "Qwen/Qwen3.8-4B-Q8_0",
            "Qwen/gemma-7-4B",
        ] {
            assert!(identify(id).is_none(), "{id}");
        }
    }
    #[test]
    fn publisher_samples_keep_conversions_and_specialized_variants_separate() {
        // Public names from the December 2026 discovery check. No network needed.
        let original = identify("Qwen/Qwen4-35B-A3B-FP8").unwrap();
        assert!(!original.conversion);
        assert_eq!(original.version, "4");
        for repo in ["ggml-org/Qwen4-35B-A3B-GGUF", "unsloth/Qwen4-35B-A3B"] {
            let model = identify(repo).unwrap();
            assert!(model.conversion);
            assert_eq!(model.publisher, original.publisher);
            assert_eq!(model.rank, original.rank);
        }
        for (repo, family, version) in [
            ("Qwen/Qwen3.8-Flash-Next-FP8", "Qwen", "3.8"),
            ("zai-org/GLM-5.4-BF16", "GLM", "5.4"),
            ("meta-llama/Llama-4-Scout-17B-16E-Instruct", "Llama", "4"),
            ("mistralai/Mistral-Small-4-119B-2603", "Mistral Small", "4"),
            (
                "mistralai/Devstral-Small-2-24B-Instruct-2512",
                "Devstral Small",
                "2",
            ),
        ] {
            let model = identify(repo).unwrap();
            assert_eq!((model.family, model.version.as_str()), (family, version));
            assert!(!model.conversion);
        }
        for repo in [
            "google/medgemma-2-26B-A4B-it",
            "ggml-org/embeddinggemma-biomed-GGUF",
            "Qwen/Qwen-Image-2.1-Turbo",
            "zai-org/GLM-OCR",
            "meta-llama/Llama-Guard-4-12B",
            "mistralai/Mistral-Large-4-1T-A52B",
        ] {
            assert!(identify(repo).is_none(), "{repo}");
        }
    }

    #[test]
    fn compares_only_model_snapshots_and_preserves_catalog_choices() {
        let c = Catalog::open().unwrap();
        let data = json!({"searches":[
            {"kind":"models","at":1,"items":[{"repo":"Qwen/Qwen5.6-27B"},{"repo":"Qwen/Qwen4-35B-A3B"}]},
            {"kind":"github","at":2,"items":[{"repo":"Qwen/Qwen9-4B"}]},
            {"kind":"models","at":3,"items":[{"repo":"Qwen/Qwen5.6-27B"},{"repo":"Qwen/Qwen6-Coder-12B"}]}]});
        let list = compare(&c, &data);
        let rows = list.as_array().unwrap();
        assert_eq!(rows.len(), 8);
        let line = |name: &str| {
            rows.iter().find(|x| x["name"] == name).unwrap()["entries"]
                .as_array()
                .unwrap()
        };
        assert_eq!(line("Qwen")[0]["at"], 3);
        assert_eq!(line("Qwen")[0]["repo"], "Qwen/Qwen5.6-27B");
        assert_eq!(line("Qwen").iter().filter(|r| r["id"].is_null()).count(), 1);
        assert_eq!(
            line("Qwen")
                .iter()
                .filter(|r| r["version"] == "3.8")
                .count(),
            3
        );
        assert_eq!(line("Qwen Coder")[0]["version"], "6");
    }
}
