//! Ask the top-level view about preference writes before sending CLOSE.
//! Never wait for JavaScript on the window thread. A late callback belongs
//! only to its original attempt, even if the user cancels and closes again.
use crate::browser::Browser;
use anyhow::{Result, ensure};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use webview2_com::ExecuteScriptCompletedHandler;
use windows::{
    Win32::{
        Foundation::HWND,
        UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

const LIMIT: Duration = Duration::from_secs(5);
const FAILED: &str = "Vault could not save all your changes.";
const SLOW: &str = "Vault is still waiting for your changes to be saved.";
const UNKNOWN: &str = "Vault could not check whether your changes were saved.";

#[derive(Debug, PartialEq)]
pub(super) enum Decision {
    Wait,
    Stay,
    Close,
}

pub(super) struct Check {
    hwnd: HWND,
    title: HSTRING,
    started: Instant,
    reply: Receiver<String>,
}

fn query(browser: &Browser) -> Receiver<String> {
    // Setup has no library preference queue. Its writes are guarded separately
    // by the service session lock. Never expose a web message or host object.
    let script = w!("typeof vaultCloseStatus === 'function' ? vaultCloseStatus() : 'ready'");
    let (send, reply) = mpsc::channel();
    let callback = ExecuteScriptCompletedHandler::create(Box::new(move |hr, json| {
        if hr.is_ok() {
            let _ = send.send(json);
        }
        Ok(())
    }));
    // An immediate error drops the sole sender and is treated as unconfirmed.
    unsafe {
        let _ = browser.web.ExecuteScript(script, &callback);
    }
    reply
}

impl Check {
    pub(super) fn start(hwnd: HWND, browser: &Browser) -> Self {
        let mut text = [0u16; 256];
        let title = unsafe {
            let len = GetWindowTextW(hwnd, &mut text) as usize;
            // Block new edits through the service's busy/close decision.
            let _ = EnableWindow(hwnd, false);
            HSTRING::from_wide(&text[..len])
        };
        Self {
            hwnd,
            title,
            started: Instant::now(),
            reply: query(browser),
        }
    }

    pub(super) fn poll(&mut self, browser: &Browser, test: bool) -> Result<Decision> {
        self.advance(browser, |hwnd, reason| {
            ensure!(!test, "Unexpected save warning during desktop test: {reason}");
            let message = HSTRING::from(format!(
                "{reason}\n\nClose anyway? Unsaved bookmarks or settings may be lost.\n\nChoose No to return to Vault."
            ));
            unsafe {
                let _ = EnableWindow(hwnd, true);
                let answer = MessageBoxW(
                    Some(hwnd), &message, w!("Offline Vault"),
                    MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2,
                );
                let _ = EnableWindow(hwnd, false);
                Ok(answer == IDYES)
            }
        })
    }

    pub(super) fn advance(
        &mut self,
        browser: &Browser,
        confirm: impl FnOnce(HWND, &str) -> Result<bool>,
    ) -> Result<Decision> {
        let warning = match self.reply.try_recv() {
            Ok(json) if json == r#""ready""# => return Ok(Decision::Close),
            Ok(json) if json == r#""failed""# => FAILED,
            Ok(json) if json == r#""waiting""# => {
                if self.started.elapsed() < LIMIT {
                    self.reply = query(browser);
                    return Ok(self.wait());
                }
                SLOW
            }
            Err(TryRecvError::Empty) if self.started.elapsed() < LIMIT => return Ok(self.wait()),
            _ => UNKNOWN,
        };
        Ok(if confirm(self.hwnd, warning)? {
            Decision::Close
        } else {
            Decision::Stay
        })
    }

    fn wait(&self) -> Decision {
        unsafe {
            let _ = SetWindowTextW(
                self.hwnd,
                w!("Saving changes before closing Offline Vault…"),
            );
        }
        Decision::Wait
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &self.title);
            let _ = EnableWindow(self.hwnd, true);
        }
    }
}
