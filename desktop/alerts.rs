//! Desktop delivery is driven by the private child pipe, never by webpage text.
#[derive(Clone, Copy, Debug)]
pub struct Alert {
    seq: i64,
    verify: bool,
    pub error: bool,
    pub flash: bool,
    pub banner: bool,
    pub sound: bool,
}
impl Alert {
    pub fn parse(line: &str) -> Option<Self> {
        let mut words = line.split(' ');
        if words.next()? != "VAULT_ALERT" {
            return None;
        }
        let seq = words.next()?.parse::<i64>().ok()?;
        let verify = match words.next()? {
            "verify" => true,
            "download" => false,
            _ => return None,
        };
        let error = match words.next()? {
            "error" => true,
            "done" => false,
            _ => return None,
        };
        let flags = words.next()?.parse::<u8>().ok()?;
        if seq <= 0 || !(1..=7).contains(&flags) || words.next().is_some() {
            return None;
        }
        Some(Self {
            seq,
            verify,
            error,
            flash: flags & 1 != 0,
            banner: flags & 2 != 0,
            sound: flags & 4 != 0,
        })
    }
    pub fn should_show(&self, last: &mut i64, background: bool) -> bool {
        if self.seq <= *last {
            return false;
        }
        *last = self.seq;
        background
    }
    pub fn text(&self) -> &'static str {
        match (self.verify, self.error) {
            (true, true) => "Verification needs attention. Open the bell for details.",
            (true, false) => "Verification finished. Open the bell for the report.",
            (false, true) => "A download needs attention. Open the bell for details.",
            (false, false) => "Download finished. Open the bell for the report.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_private_signals_only() {
        for invalid in [
            "VAULT_FINISHED",
            "VAULT_ALERT 1 verify done 0",
            "VAULT_ALERT 0 verify done 3",
            "VAULT_ALERT 1 pause error 1",
            "VAULT_ALERT 1 verify error 8",
            "VAULT_ALERT 1 verify done 2 filename",
            "VAULT_ALERT 1 verify skipped 2",
        ] {
            assert!(Alert::parse(invalid).is_none())
        }
        let item = Alert::parse("VAULT_ALERT 5 download error 6").unwrap();
        assert!(!item.flash && item.banner && item.sound);
        assert_eq!(
            item.text(),
            "A download needs attention. Open the bell for details."
        );
    }
    #[test]
    fn no_duplicate_or_foreground_replay() {
        let mut last = 0;
        let event = Alert::parse("VAULT_ALERT 17 verify done 1").unwrap();
        assert!(!event.should_show(&mut last, false));
        assert!(!event.should_show(&mut last, true));
        let next = Alert::parse("VAULT_ALERT 18 download done 2").unwrap();
        assert!(next.should_show(&mut last, true));
        assert!(!next.should_show(&mut last, true));
        assert!(!event.should_show(&mut last, true));
    }
}
