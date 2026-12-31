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

/// A report as a draft in the person's own email app. Only to this address, and
/// only with a subject and a text: no other recipient and no attached file.
fn report_draft(uri: &str) -> bool {
    let encoded = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"%-._~".contains(&c))
    };
    // Windows takes up to 2,083 characters.
    uri.len() <= 2000
        && uri
            .strip_prefix("mailto:support@offnetvault.com?subject=")
            .and_then(|s| s.split_once("&body="))
            .is_some_and(|(subject, body)| {
                encoded(subject) && !subject.contains("%0") && encoded(body)
            })
}

/// What may leave the window after a click, for the browser or the email app.
pub fn user_link(root: &str, uri: &str) -> bool {
    if uri.strip_prefix(root) == Some("guide") || report_draft(uri) {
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
    #[test]
    fn emails_only_a_report_to_the_project() {
        let draft = "mailto:support@offnetvault.com?subject=OffNet%20Vault&body=One%0D%0Atwo";
        assert!(user_link(ROOT, draft));
        assert!(user_link(ROOT, &format!("{draft}{}", "x".repeat(1900))));
        for url in [
            &format!("{draft}{}", "x".repeat(2000)),
            &format!("{draft}&cc=someone%40example.org"),
            &format!("{draft}&attach=C%3A%5Cfile.txt"),
            &format!("{draft}\" /x"),
            &format!("{draft} x"),
            "mailto:support@offnetvault.com",
            "mailto:support@offnetvault.com?subject=&body=x",
            "mailto:support@offnetvault.com?subject=x&body=",
            "mailto:support@offnetvault.com?subject=a%0D%0ABcc%3Ax&body=x",
            "mailto:support@offnetvault.com,b@example.org?subject=x&body=x",
            "mailto:other@example.org?subject=x&body=x",
            "MAILTO:support@offnetvault.com?subject=x&body=x",
        ] {
            assert!(!user_link(ROOT, url), "{url}")
        }
    }
}
