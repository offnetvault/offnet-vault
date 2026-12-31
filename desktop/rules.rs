//! Which addresses the app window may open. The same on every system.

pub fn navigation_allowed(root: &str, uri: &str, frame: bool) -> bool {
    if frame {
        uri == "about:blank"
            || uri
                .strip_prefix(root)
                .is_some_and(|s| s.starts_with("book/"))
    } else {
        uri == root || uri.strip_prefix(root).is_some_and(|s| s.starts_with('#'))
    }
}

#[cfg(any(windows, test))]
pub fn resource_allowed(root: &str, uri: &str) -> bool {
    uri.starts_with(root)
        || uri.starts_with("data:")
        || uri == "about:blank"
        || uri
            .strip_prefix("blob:")
            .is_some_and(|s| s.starts_with(root))
}

pub fn user_link(root: &str, uri: &str) -> bool {
    if uri.strip_prefix(root) == Some("guide") {
        return true;
    }
    uri.strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .is_some_and(|(host, _)| {
            !host.is_empty()
                && host.contains('.')
                && host
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOT: &str = "http://127.0.0.1:45678/";
    #[test]
    fn keeps_the_reader_separate_from_the_main_document() {
        assert!(navigation_allowed(ROOT, ROOT, false));
        assert!(navigation_allowed(
            ROOT,
            &format!("{ROOT}book/wiki/A/Test"),
            true
        ));
        assert!(!navigation_allowed(
            ROOT,
            &format!("{ROOT}book/wiki/A/Test"),
            false
        ));
        assert!(!navigation_allowed(
            ROOT,
            &format!("{ROOT}api/catalog"),
            true
        ));
        assert!(resource_allowed(ROOT, &format!("blob:{ROOT}example")));
        for url in [
            "https://example.org/",
            "file:///some.txt",
            "http://127.0.0.1:45678@other/",
            "http://127.0.0.1:12345/",
            "javascript:void(0)",
        ] {
            assert!(
                !navigation_allowed(ROOT, url, false)
                    && !navigation_allowed(ROOT, url, true)
                    && !resource_allowed(ROOT, url)
            )
        }
    }
    #[test]
    fn permits_only_expected_link_protocols() {
        assert!(user_link(ROOT, "https://huggingface.co/Qwen"));
        assert!(user_link(ROOT, &format!("{ROOT}guide")));
        for url in [
            "file:///readme.txt",
            "https://other@elsewhere.com/path",
            "shell:open",
            "http://127.0.0.1:8888/guide",
        ] {
            assert!(!user_link(ROOT, url))
        }
    }
}
