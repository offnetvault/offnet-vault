use crate::rules::{navigation_allowed, resource_allowed, user_link};
use anyhow::{Context, Result, ensure};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{GetClientRect, SW_SHOWNORMAL},
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w},
};

pub struct Browser {
    pub controller: ICoreWebView2Controller,
    env: ICoreWebView2Environment,
    pub web: ICoreWebView2,
    pub profile: PathBuf,
    display_lost: Rc<Cell<bool>>,
    // What a test would have opened outside. It opens nothing.
    left: Rc<RefCell<Vec<String>>>,
}

fn display_exited(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> bool {
    matches!(
        kind,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
    )
}

fn nav_guard(base: String, frame: bool) -> ICoreWebView2NavigationStartingEventHandler {
    NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(a) = args {
            unsafe {
                let mut uri = PWSTR::null();
                a.SetCancel(true)?;
                a.Uri(&mut uri)?;
                if navigation_allowed(&base, &take_pwstr(uri), frame) {
                    a.SetCancel(false)?
                }
            }
        }
        Ok(())
    }))
}
impl Browser {
    pub fn create(hwnd: HWND, profile: &Path) -> Result<Self> {
        let path = HSTRING::from(profile.as_os_str());
        let settings: ICoreWebView2EnvironmentOptions =
            CoreWebView2EnvironmentOptions::default().into();
        unsafe {
            settings.SetAdditionalBrowserArguments(w!("--disable-background-networking --no-first-run --no-proxy-server --host-resolver-rules=\"MAP * ~NOTFOUND, EXCLUDE 127.0.0.1\""))?;
        }
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, &settings, &handler)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, env| {
                hr?;
                let _ = tx.send(env);
                Ok(())
            }),
        )
        .context(
            "Could not open Microsoft Edge WebView2. Use Open Vault.cmd for your regular library or Preview offline.cmd for preview.",
        )?;
        let env = rx.recv()?.context("WebView2 environment is unavailable")?;
        // The Vault database owns user settings. Request a private browsing
        // session and verify the actual profile before navigating to a library.
        const PRIVATE: &str = "Could not start a private WebView2 session. For the browser edition, use Open Vault.cmd for your regular library or Preview offline.cmd for preview. Your browser may remember activity.";
        let copy = env.cast::<ICoreWebView2Environment10>().context(PRIVATE)?;
        let options = unsafe {
            let options = copy
                .CreateCoreWebView2ControllerOptions()
                .context(PRIVATE)?;
            options.SetIsInPrivateModeEnabled(true).context(PRIVATE)?;
            options
        };
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                copy.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &handler)
                    .map_err(Into::into)
            }),
            Box::new(move |hr, controller| {
                hr?;
                let _ = tx.send(controller);
                Ok(())
            }),
        )
        .context(PRIVATE)?;
        let controller = rx.recv()?.context(PRIVATE)?;
        unsafe {
            let web = controller.CoreWebView2()?;
            let mut private = BOOL::default();
            web.cast::<ICoreWebView2_13>()
                .context(PRIVATE)?
                .Profile()
                .context(PRIVATE)?
                .IsInPrivateModeEnabled(&mut private)
                .context(PRIVATE)?;
            ensure!(private.as_bool(), PRIVATE);
            controller
                .cast::<ICoreWebView2Controller2>()?
                .SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255,
                    R: 5,
                    G: 6,
                    B: 7,
                })?;
            controller
                .cast::<ICoreWebView2Controller4>()?
                .SetAllowExternalDrop(false)?;
            let settings = web.Settings()?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.SetAreHostObjectsAllowed(false)?;
            settings.SetIsWebMessageEnabled(false)?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            settings.SetAreDevToolsEnabled(false)?;
            settings
                .cast::<ICoreWebView2Settings3>()?
                .SetAreBrowserAcceleratorKeysEnabled(false)?;
            let s4 = settings.cast::<ICoreWebView2Settings4>()?;
            s4.SetIsPasswordAutosaveEnabled(false)?;
            s4.SetIsGeneralAutofillEnabled(false)?;
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect)?;
            controller.SetBounds(rect)?;
            controller.SetIsVisible(true)?;
            // COM callbacks run on this window thread. Defer all teardown and
            // creation to the message loop, outside the failed controller.
            let display_lost = Rc::new(Cell::new(false));
            let lost = display_lost.clone();
            let mut token = 0;
            web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        args.ProcessFailedKind(&mut kind)?;
                        if display_exited(kind) {
                            lost.set(true);
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            Ok(Self {
                controller,
                env,
                web,
                profile: profile.to_owned(),
                display_lost,
                left: Rc::default(),
            })
        }
    }

    pub fn display_lost(&self) -> bool {
        self.display_lost.get()
    }

    #[cfg(test)]
    pub fn simulate_display_exit(&self) {
        self.display_lost.set(true);
    }

    pub fn open(&self, service: &crate::engine::Service, test: bool) -> Result<()> {
        let root = format!("{}/", service.origin);
        let key = HSTRING::from(service.window_key.as_str());
        let web = &self.web;
        let mut token = 0;
        unsafe {
            web.add_NavigationStarting(&nav_guard(root.clone(), false), &mut token)?;
            web.add_FrameNavigationStarting(&nav_guard(root.clone(), true), &mut token)?;
            let local = root.clone();
            let env = self.env.clone();
            web.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            web.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut uri = PWSTR::null();
                        let request = a.Request()?;
                        request.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        // Include the trailing slash when matching the exact service
                        // origin. Never attach credentials to blob/data or shell links.
                        if uri.starts_with(&local) {
                            request.Headers()?.SetHeader(w!("X-Vault-Window"), &key)?;
                        } else if !resource_allowed(&local, &uri) {
                            a.SetResponse(&env.CreateWebResourceResponse(
                                None,
                                403,
                                w!("OffNet Vault"),
                                w!("Content-Type: text/plain"),
                            )?)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            web.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                    if let Some(a) = args {
                        a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            let links = root.clone();
            let left = self.left.clone();
            web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        a.SetHandled(true)?;
                        let mut initiated = BOOL::default();
                        a.IsUserInitiated(&mut initiated)?;
                        let mut uri = PWSTR::null();
                        a.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        if !initiated.as_bool() || !user_link(&links, &uri) {
                            return Ok(());
                        }
                        if test {
                            left.borrow_mut().push(uri);
                        } else {
                            let _ = ShellExecuteW(
                                None,
                                w!("open"),
                                &HSTRING::from(uri),
                                PCWSTR::null(),
                                PCWSTR::null(),
                                SW_SHOWNORMAL,
                            );
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            web.Navigate(&HSTRING::from(root))?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn fixture_environment(&self) -> ICoreWebView2Environment {
        self.env.clone()
    }

    // Serve a blank page in memory at a stopped fixture's exact origin.
    // Never contact a replacement listener or let a new port hide site data.
    #[cfg(test)]
    pub fn storage_probe(&self, port: u16) -> Result<()> {
        use windows::Win32::UI::Shell::SHCreateMemStream;
        let env = self.env.clone();
        let mut token = 0;
        unsafe {
            self.web
                .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            self.web.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let body = SHCreateMemStream(Some(
                            b"<!doctype html><title>Offline test probe</title>",
                        ));
                        a.SetResponse(&env.CreateWebResourceResponse(
                            body.as_ref(),
                            200,
                            w!("OK"),
                            w!("Content-Type: text/html\r\nCache-Control: no-store"),
                        )?)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            self.web
                .Navigate(&HSTRING::from(format!("http://127.0.0.1:{port}/")))?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn take_left(&self) -> Vec<String> {
        self.left.take()
    }

    // For the page, test_screen() is always a click. This can be one or not.
    #[cfg(test)]
    pub fn play(&self, script: &str, click: bool) -> Result<()> {
        let web = self.web.clone();
        let call = HSTRING::from(
            serde_json::json!({"expression": script, "userGesture": click}).to_string(),
        );
        CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe {
                web.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &call, &cb)
                    .map_err(Into::into)
            }),
            Box::new(|hr, answer| {
                hr?;
                assert!(!answer.contains("exceptionDetails"), "{answer}");
                Ok(())
            }),
        )?;
        Ok(())
    }

    // This path is called only on an isolated self-test with a synthetic catalog root.
    pub fn test_screen(&self, script: &str) -> Result<serde_json::Value> {
        let web = self.web.clone();
        let text = HSTRING::from(script);
        let (tx, rx) = mpsc::channel();
        ExecuteScriptCompletedHandler::wait_for_async_operation(
            Box::new(move |cb| unsafe { web.ExecuteScript(&text, &cb).map_err(Into::into) }),
            Box::new(move |hr, json| {
                hr?;
                let _ = tx.send(json);
                Ok(())
            }),
        )?;
        Ok(serde_json::from_str(&rx.recv()?)?)
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        unsafe {
            let _ = self.controller.Close();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_rebuild_after_primary_process_exit() {
        assert!(display_exited(
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
        ));
        assert!(display_exited(
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
        ));
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
        ] {
            assert!(!display_exited(kind));
        }
    }
}
