//! One window, one question. Each answer is a button that says what it does
//! and the rest waits behind Show details. Closing a window never means yes.
use super::*;
use std::mem::size_of;
use windows::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{
            TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TASKDIALOGCONFIG_1,
            TD_ERROR_ICON, TD_INFORMATION_ICON, TD_WARNING_ICON, TDCBF_CANCEL_BUTTON,
            TDCBF_CLOSE_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_COMMAND_LINKS,
            TaskDialogIndirect,
        },
        WindowsAndMessaging::{FindWindowW, IDCANCEL, IDCLOSE, SetForegroundWindow},
    },
};

const FIRST: i32 = 100; // clear of every standard Windows button number

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Go,
    Copy(usize), // the settings of this older version in the list
    Open,
    Remove,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    Vault,
    Warning,
    Error,
}

pub(super) struct Page {
    pub(super) look: Look,
    pub(super) title: String,
    pub(super) text: String,
    pub(super) details: String,
    pub(super) note: &'static str,
    // A label with a second line becomes a large button with a hint.
    pub(super) buttons: Vec<(Choice, String)>,
    // The button Enter presses. Stop is Cancel, or Close when nothing is asked.
    pub(super) start: Choice,
    pub(super) asks: bool,
}

fn caption() -> HSTRING {
    HSTRING::from(format!("{NAME} Setup"))
}

// Opening the same Setup twice shows the window that is already waiting.
pub(super) fn waiting() -> bool {
    // SAFETY: both names are terminated and outlive the calls.
    unsafe {
        let Ok(window) = FindWindowW(w!("#32770"), &caption()) else {
            return false;
        };
        let _ = SetForegroundWindow(window);
    }
    true
}

pub(super) fn show(page: &Page) -> Result<Choice> {
    let caption = caption();
    let title = HSTRING::from(&page.title);
    let text = HSTRING::from(&page.text);
    let details = HSTRING::from(&page.details);
    let note = HSTRING::from(page.note);
    let labels: Vec<_> = page.buttons.iter().map(|(_, s)| HSTRING::from(s)).collect();
    let buttons: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| TASKDIALOG_BUTTON {
            nButtonID: FIRST + i as i32,
            pszButtonText: PCWSTR(s.as_ptr()),
        })
        .collect();
    let (standard, leave) = if page.asks {
        (TDCBF_CANCEL_BUTTON, IDCANCEL.0)
    } else {
        (TDCBF_CLOSE_BUTTON, IDCLOSE.0)
    };
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION;
    if page.buttons.iter().any(|(_, s)| s.contains('\n')) {
        flags |= TDF_USE_COMMAND_LINKS;
    }
    let optional = |s: &HSTRING| {
        if s.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(s.as_ptr())
        }
    };
    let mut pressed = 0;
    // SAFETY: every borrowed string and button outlives this blocking call.
    // Icon 1 is the Vault mark that build.rs puts in this program.
    unsafe {
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: GetModuleHandleW(None)?.into(),
            dwFlags: flags,
            dwCommonButtons: standard,
            pszWindowTitle: PCWSTR(caption.as_ptr()),
            Anonymous1: TASKDIALOGCONFIG_0 {
                pszMainIcon: match page.look {
                    Look::Vault => PCWSTR(std::ptr::without_provenance(1)),
                    Look::Warning => TD_WARNING_ICON,
                    Look::Error => TD_ERROR_ICON,
                },
            },
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(text.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: page
                .buttons
                .iter()
                .position(|(c, _)| *c == page.start)
                .map_or(leave, |i| FIRST + i as i32),
            pszExpandedInformation: optional(&details),
            pszExpandedControlText: w!("Hide details"),
            pszCollapsedControlText: w!("Show details"),
            Anonymous2: TASKDIALOGCONFIG_1 {
                pszFooterIcon: TD_INFORMATION_ICON,
            },
            pszFooter: optional(&note),
            cxWidth: 300, // wide enough for a normal folder path on one line
            ..Default::default()
        };
        TaskDialogIndirect(&config, Some(&mut pressed), None, None)?;
    }
    Ok(usize::try_from(pressed - FIRST)
        .ok()
        .and_then(|i| page.buttons.get(i))
        .map_or(Choice::Stop, |(choice, _)| *choice))
}

impl Page {
    // Shared by the self-tests. Yes and No were easy to misread.
    pub(super) fn check(&self, buttons: &[Choice], start: Choice) -> Result<()> {
        ensure!(
            self.buttons
                .iter()
                .map(|(c, _)| *c)
                .eq(buttons.iter().copied())
                && self.start == start
                && (start == Choice::Stop || buttons.contains(&start))
                && self.title.contains("Offline Vault ")
                && !self.text.is_empty(),
            "Unexpected window: {}",
            self.title
        );
        for (_, label) in &self.buttons {
            let label = label.replace('&', "");
            ensure!(!["Yes", "No", "OK"].contains(&label.as_str()) && !label.is_empty());
        }
        Ok(())
    }
}
