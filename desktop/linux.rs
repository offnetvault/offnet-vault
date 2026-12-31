//! The Linux window. It keeps the rules of the Windows one. The page reaches
//! only its own service, links open in the normal browser after a click, no
//! browsing data is saved, and closing waits for unsaved changes.
use crate::{
    alerts::Alert,
    checks,
    engine::{Service, Signal},
    rules::{navigation_allowed, user_link},
};
use anyhow::{Context, Result, bail, ensure};
use library::{Area, Color, Flag, Gtk, Object, Text, WebKit, read, text};
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_int, c_void},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

mod library;
#[cfg(test)]
mod tests;

const LIMIT: Duration = Duration::from_secs(5);
const DARK: Color = Color(5.0 / 255.0, 6.0 / 255.0, 7.0 / 255.0, 1.0);
const WHITE: Color = Color(1.0, 1.0, 1.0, 1.0);
const NO_DESKTOP: &str = "OffNet Vault could not open a window here. For the browser edition, open a terminal in this folder and enter  ./offnet-vault --browser";
const MISSING: &str = "OffNet Vault needs WebKitGTK 4.1 for its window. This system does not have it yet. Enter one of these lines in a terminal, then open Vault again.\n\nUbuntu, Mint, Debian:  sudo apt install libwebkit2gtk-4.1-0\nFedora:  sudo dnf install webkit2gtk4.1\nArch:  sudo pacman -S webkit2gtk-4.1\nopenSUSE:  sudo zypper install libwebkit2gtk-4_1-0\n\nYou can also use the browser edition without it. Open a terminal in the Vault folder and enter  ./offnet-vault --browser";

struct Window {
    gtk: &'static Gtk,
    webkit: &'static WebKit,
    app: Object,
    window: Object,
    view: Object,
    root: String,
    key: String,
    title: &'static str,
    // Only a test has steps.
    steps: Option<Vec<String>>,
    phase: Cell<usize>,
    step: RefCell<Option<Receiver<String>>>,
    service: RefCell<Option<Service>>,
    check: RefCell<Option<Check>>,
    started: Cell<Instant>,
    closing: Cell<bool>,
    // A question on the screen runs its own loop. Everything else waits.
    talking: Cell<bool>,
    lost: Cell<bool>,
    recovered: Cell<bool>,
    flashing: Cell<bool>,
    last_alert: Cell<i64>,
    problem: RefCell<Option<anyhow::Error>>,
}
struct Check {
    started: Instant,
    reply: Receiver<String>,
}

fn window(data: Object) -> &'static Window {
    // SAFETY: show() never releases the window, and nothing else gets here.
    unsafe { &*data.cast::<Window>() }
}

unsafe extern "C" fn tick(data: Object) -> Flag {
    let w = window(data);
    if w.talking.get() {
        return 1;
    }
    match w.tick() {
        Ok(true) => return 1,
        Ok(false) => {}
        Err(e) => *w.problem.borrow_mut() = Some(e),
    }
    unsafe { (w.gtk.g_application_quit)(w.app) };
    0
}
unsafe extern "C" fn activate(_: Object, data: Object) {
    let w = window(data);
    unsafe { (w.gtk.gtk_window_present)(w.window) };
}
unsafe extern "C" fn close(_: Object, _: Object, data: Object) -> Flag {
    window(data).ask_to_close();
    // Keep the window until the service has saved everything.
    1
}
unsafe extern "C" fn no_menu(_: Object, _: Object, _: Object, _: Object, _: Object) -> Flag {
    1
}
unsafe extern "C" fn permission(_: Object, request: Object, data: Object) -> Flag {
    unsafe { (window(data).webkit.webkit_permission_request_deny)(request) };
    1
}
unsafe extern "C" fn stopped(_: Object, _: c_int, data: Object) {
    window(data).lost.set(true);
}
// The service asks who is calling. Only this window knows the answer.
unsafe extern "C" fn sign_in(_: Object, request: Object, data: Object) -> Flag {
    let w = window(data);
    let kit = w.webkit;
    unsafe {
        let host = read((kit.webkit_authentication_request_get_host)(request));
        let port = (kit.webkit_authentication_request_get_port)(request);
        let own = w.root == format!("http://{host}:{port}/")
            && (kit.webkit_authentication_request_is_for_proxy)(request) == 0
            && (kit.webkit_authentication_request_is_retry)(request) == 0;
        if own {
            let key = text(&w.key);
            // 1 keeps it until the window closes, only in memory.
            let answer = (kit.webkit_credential_new)(c"vault".as_ptr(), key.as_ptr(), 1);
            (kit.webkit_authentication_request_authenticate)(request, answer);
            (kit.webkit_credential_free)(answer);
        } else {
            (kit.webkit_authentication_request_cancel)(request);
        }
    }
    1
}
// 0 is a page or a frame, 1 a new window. The rest stays with WebKit.
unsafe extern "C" fn decide(_: Object, decision: Object, kind: c_int, data: Object) -> Flag {
    let w = window(data);
    let kit = w.webkit;
    if !matches!(kind, 0 | 1) {
        return 0;
    }
    unsafe {
        let action = (kit.webkit_navigation_policy_decision_get_navigation_action)(decision);
        let request = (kit.webkit_navigation_action_get_request)(action);
        let uri = read((kit.webkit_uri_request_get_uri)(request));
        let click = (kit.webkit_navigation_action_is_user_gesture)(action) != 0;
        if kind == 0 && w.may_open(&uri) {
            return 0;
        }
        (kit.webkit_policy_decision_ignore)(decision);
        if kind == 1 && click && user_link(&w.root, &uri) {
            #[cfg(test)]
            tests::LEFT.with_borrow_mut(|left| left.push(uri.clone()));
            if w.steps.is_none() {
                let uri = text(&uri);
                (w.gtk.gtk_show_uri_on_window)(w.window, uri.as_ptr(), 0, null_mut());
            }
        }
    }
    1
}
// WebKit does not say above whether a book opens in its frame. It never
// replaces the app itself.
unsafe extern "C" fn loading(view: Object, step: c_int, data: Object) {
    let w = window(data);
    // 3 is WEBKIT_LOAD_FINISHED. The app has painted itself now. Many books
    // have black text and no color behind it, so from here on that is white.
    if step == 3 {
        w.paper(&WHITE);
    }
    let uri = read(unsafe { (w.webkit.webkit_web_view_get_uri)(view) });
    if !uri.is_empty() && !navigation_allowed(&w.root, &uri, false) {
        let root = text(&w.root);
        unsafe {
            (w.webkit.webkit_web_view_stop_loading)(view);
            (w.webkit.webkit_web_view_load_uri)(view, root.as_ptr());
        }
    }
}
// Only a text file that the page itself has made, never a file from an address.
unsafe extern "C" fn download(_: Object, item: Object, data: Object) {
    let w = window(data);
    let kit = w.webkit;
    unsafe {
        let request = (kit.webkit_download_get_request)(item);
        if w.own_file(&read((kit.webkit_uri_request_get_uri)(request))) {
            w.connect(item, c"decide-destination", save as *const c_void);
        } else {
            (kit.webkit_download_cancel)(item);
        }
    }
}
unsafe extern "C" fn save(item: Object, name: Text, data: Object) -> Flag {
    let w = window(data);
    let place = if w.steps.is_some() {
        None
    } else {
        w.choose_file(name)
    };
    unsafe {
        match place {
            Some(uri) => {
                let uri = text(&uri);
                // The dialog has already asked before replacing a file.
                (w.webkit.webkit_download_set_allow_overwrite)(item, 1);
                (w.webkit.webkit_download_set_destination)(item, uri.as_ptr());
            }
            None => (w.webkit.webkit_download_cancel)(item),
        }
    }
    1
}
unsafe extern "C" fn answered(view: Object, result: Object, data: Object) {
    // SAFETY: Window::run() handed over this box. WebKit calls back once.
    let send = unsafe { Box::from_raw(data.cast::<mpsc::Sender<String>>()) };
    let (Some(gtk), Some(kit)) = (library::gtk(), library::webkit()) else {
        return;
    };
    unsafe {
        let mut error = null_mut();
        let result = (kit.webkit_web_view_run_javascript_finish)(view, result, &mut error);
        if !error.is_null() {
            (gtk.g_error_free)(error);
        }
        if result.is_null() {
            return;
        }
        let value = (kit.webkit_javascript_result_get_js_value)(result);
        let json = (kit.jsc_value_to_json)(value, 0);
        if !json.is_null() {
            let _ = send.send(read(json));
            (gtk.g_free)(json.cast());
        }
        (kit.webkit_javascript_result_unref)(result);
    }
}

impl Window {
    fn connect(&self, object: Object, signal: &CStr, call: *const c_void) {
        let data = std::ptr::from_ref(self).cast_mut().cast();
        // SAFETY: each function above has the arguments of its signal.
        unsafe {
            (self.gtk.g_signal_connect_data)(object, signal.as_ptr(), call, data, null(), 0);
        }
    }
    fn own_file(&self, uri: &str) -> bool {
        uri.strip_prefix("blob:")
            .is_some_and(|s| s.starts_with(&self.root))
    }
    fn may_open(&self, uri: &str) -> bool {
        navigation_allowed(&self.root, uri, false)
            || navigation_allowed(&self.root, uri, true)
            || self.own_file(uri)
    }
    fn set_title(&self, title: &str) {
        let title = text(title);
        unsafe { (self.gtk.gtk_window_set_title)(self.window, title.as_ptr()) };
    }
    fn allow_input(&self, on: bool) {
        unsafe { (self.gtk.gtk_widget_set_sensitive)(self.view, on.into()) };
    }
    fn run(&self, script: &str) -> Receiver<String> {
        let (send, reply) = mpsc::channel();
        let script = text(script);
        // A failed script drops the sender. The caller sees that no answer came.
        unsafe {
            (self.webkit.webkit_web_view_run_javascript)(
                self.view,
                script.as_ptr(),
                null_mut(),
                Some(answered),
                Box::into_raw(Box::new(send)).cast(),
            );
        }
        reply
    }
    fn ask_to_close(&self) {
        if self.closing.get() || self.talking.get() || self.check.borrow().is_some() {
            return;
        }
        // Block new edits until the service has decided.
        self.allow_input(false);
        *self.check.borrow_mut() = Some(Check {
            started: Instant::now(),
            reply: self.run(checks::CLOSE_STATUS),
        });
    }
    fn stay_open(&self) {
        *self.check.borrow_mut() = None;
        self.closing.set(false);
        self.set_title(self.title);
        self.allow_input(true);
        unsafe { (self.gtk.gtk_widget_grab_focus)(self.view) };
    }
    fn follow_check(&self) -> Result<()> {
        let mut slot = self.check.borrow_mut();
        let Some(check) = slot.as_mut().filter(|_| !self.closing.get()) else {
            return Ok(());
        };
        let late = check.started.elapsed() >= LIMIT;
        let warning = match check.reply.try_recv().as_deref() {
            Ok(r#""ready""#) => None,
            Ok(r#""failed""#) => Some(checks::SAVE_FAILED),
            Ok(r#""waiting""#) if !late => {
                check.reply = self.run(checks::CLOSE_STATUS);
                self.set_title("Saving changes before closing OffNet Vault…");
                return Ok(());
            }
            Ok(r#""waiting""#) => Some(checks::SAVE_SLOW),
            Err(TryRecvError::Empty) if !late => return Ok(()),
            _ => Some(checks::SAVE_UNKNOWN),
        };
        drop(slot);
        if let Some(reason) = warning {
            ensure!(
                self.steps.is_none(),
                "Unexpected save warning during desktop test: {reason}"
            );
            if !self.ask(&checks::close_question(reason)) {
                self.stay_open();
                return Ok(());
            }
        }
        if let Some(service) = self.service.borrow_mut().as_mut() {
            service.request_close()?;
        }
        self.closing.set(true);
        Ok(())
    }
    // False when the service has ended and the window can go.
    fn tick(&self) -> Result<bool> {
        let Some(signal) = self.service.borrow_mut().as_mut().map(Service::poll) else {
            return Ok(false);
        };
        let active = unsafe { (self.gtk.gtk_window_is_active)(self.window) } != 0;
        if active && self.flashing.replace(false) {
            unsafe { (self.gtk.gtk_window_set_urgency_hint)(self.window, 0) };
        }
        match signal? {
            Signal::Done => return Ok(false),
            Signal::RequestClose => self.ask_to_close(),
            Signal::Finished(alert) => {
                let mut last = self.last_alert.get();
                let away = !active && self.steps.is_none() && !self.closing.get();
                if alert.should_show(&mut last, away) {
                    self.deliver(&alert);
                }
                self.last_alert.set(last);
            }
            Signal::Busy => {
                ensure!(
                    self.steps.is_none(),
                    "Unexpected active work during preview"
                );
                self.stay_open();
                self.talk(checks::BUSY, false);
            }
            Signal::Closing => self.set_title("Closing OffNet Vault…"),
            Signal::Running => {}
        }
        if self.lost.replace(false) && !self.closing.get() {
            ensure!(!self.recovered.replace(true), checks::DISPLAY_TWICE);
            self.stay_open();
            if let Some(service) = self.service.borrow_mut().as_mut() {
                service.ensure_running()?;
            }
            // The service and its records stay. Nothing is sent again.
            self.open();
            self.set_title(&format!(
                "{}  ·  Display restored. Check unsaved changes.",
                self.title
            ));
            return Ok(true);
        }
        self.follow_check()?;
        self.follow_test()?;
        Ok(true)
    }
    fn follow_test(&self) -> Result<()> {
        let phase = self.phase.get();
        let Some(script) = self.steps.as_ref().and_then(|steps| steps.get(phase)) else {
            return Ok(());
        };
        let mut step = self.step.borrow_mut();
        let answer = match step.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => None,
            answer => Some(answer),
        };
        if let Some(Some(Ok(answer))) = &answer
            && answer == "true"
        {
            *step = None;
            // Some steps wait for a page, so each has its own time.
            self.started.set(Instant::now());
            self.phase.set(phase + 1);
            if Some(phase + 1) == self.steps.as_ref().map(Vec::len) {
                drop(step);
                self.ask_to_close();
            }
            return Ok(());
        }
        // A step can answer with the problem it found.
        if let Some(Some(Ok(problem))) = &answer
            && problem.len() > 2
            && problem.starts_with('"')
        {
            bail!("Window self-test failed at step {phase}: {problem}")
        }
        if self.started.get().elapsed() > Duration::from_secs(60) {
            bail!("Window self-test timed out at step {phase}: {script}")
        }
        if answer.is_some() {
            *step = Some(self.run(script));
        }
        Ok(())
    }
    // What a page without a background of its own is painted on.
    fn paper(&self, color: &Color) {
        unsafe { (self.webkit.webkit_web_view_set_background_color)(self.view, color) };
    }
    fn open(&self) {
        // No white flash while the app loads.
        self.paper(&DARK);
        let root = text(&self.root);
        unsafe { (self.webkit.webkit_web_view_load_uri)(self.view, root.as_ptr()) };
    }
    fn deliver(&self, alert: &Alert) {
        unsafe {
            if alert.flash {
                self.flashing.set(true);
                (self.gtk.gtk_window_set_urgency_hint)(self.window, 1);
            }
            if alert.sound {
                (self.gtk.gdk_display_beep)((self.gtk.gdk_display_get_default)());
            }
        }
        if alert.banner {
            // Some desktops show no notifications. The bell in Vault has them all.
            let _ = library::notify(self.gtk, self.app, alert.text(), alert.error);
        }
    }
    fn talk(&self, message: &str, question: bool) -> bool {
        self.talking.set(true);
        let yes = dialog(self.gtk, self.window, message, question);
        self.talking.set(false);
        yes
    }
    fn ask(&self, message: &str) -> bool {
        self.talk(message, true)
    }
    fn choose_file(&self, name: Text) -> Option<String> {
        self.talking.set(true);
        let gtk = self.gtk;
        // SAFETY: the dialog is closed and released here. The text is copied.
        let place = unsafe {
            let title = c"Save file".as_ptr();
            let chooser = (gtk.gtk_file_chooser_native_new)(title, self.window, 1, null(), null());
            (gtk.gtk_file_chooser_set_do_overwrite_confirmation)(chooser, 1);
            (gtk.gtk_file_chooser_set_current_name)(chooser, name);
            // -3 is GTK_RESPONSE_ACCEPT.
            let uri = if (gtk.gtk_native_dialog_run)(chooser) == -3 {
                (gtk.gtk_file_chooser_get_uri)(chooser)
            } else {
                null_mut()
            };
            let place = (!uri.is_null()).then(|| read(uri));
            (gtk.g_free)(uri.cast());
            (gtk.g_object_unref)(chooser);
            place
        };
        self.talking.set(false);
        place
    }
}

/// One message, or a question that means no unless someone chooses yes.
fn dialog(gtk: &Gtk, parent: Object, message: &str, question: bool) -> bool {
    let message = text(message);
    // A warning with Yes and No, or a note with OK. 3 is modal and closes with
    // the window behind it. -8 is GTK_RESPONSE_YES, -9 GTK_RESPONSE_NO.
    let (kind, buttons) = if question { (1, 4) } else { (0, 1) };
    // SAFETY: "%s" takes exactly one text, which stays until the dialog is gone.
    unsafe {
        let format = c"%s".as_ptr();
        let shown =
            (gtk.gtk_message_dialog_new)(parent, 3, kind, buttons, format, message.as_ptr());
        (gtk.gtk_window_set_title)(shown, c"OffNet Vault".as_ptr());
        if question {
            (gtk.gtk_dialog_set_default_response)(shown, -9);
        }
        let answer = (gtk.gtk_dialog_run)(shown);
        (gtk.gtk_widget_destroy)(shown);
        answer == -8
    }
}

/// Say why Vault could not start or had to stop.
pub fn explain(e: &anyhow::Error) {
    let message = format!("{e:#}");
    if let Some(gtk) = library::gtk() {
        dialog(gtk, null_mut(), &message, false);
        return;
    }
    // Without GTK, use the message program of the desktop if there is one.
    let tools: [&[&str]; 3] = [
        &["kdialog", "--sorry"],
        &["zenity", "--info", "--no-markup", "--text"],
        &["xmessage"],
    ];
    for tool in tools {
        let shown = Command::new(tool[0])
            .args(&tool[1..])
            .arg(&message)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if shown.is_ok_and(|s| s.success()) {
            return;
        }
    }
}

// WebKit can lock its page process into a sandbox. Some systems do not let
// programs do that, and then WebKit would only stop. Try a harmless one first,
// with the device folders that WebKit needs in it.
fn sandbox() -> bool {
    let devices = ["block", "bus", "class", "dev", "devices"].map(|name| format!("/sys/{name}"));
    std::env::var("DISPLAY").map_or(true, |name| screen_file(&name).is_some_and(|f| f.exists()))
        && Path::new("/usr/bin/xdg-dbus-proxy").is_file()
        && Command::new("/usr/bin/bwrap")
            .args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"])
            .args(devices.iter().flat_map(|path| ["--ro-bind", path, path]))
            .args(["--unshare-all", "--die-with-parent", "/usr/bin/true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

// From inside, the page can reach a screen of X11 only through this file. A
// screen on another computer has none.
fn screen_file(display: &str) -> Option<PathBuf> {
    let number = display.strip_prefix(':')?.split('.').next()?;
    let valid = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| Path::new("/tmp/.X11-unix").join(format!("X{number}")))
}

/// A private WebKit session with its page. Nothing of it reaches the disk.
unsafe fn create_view(gtk: &Gtk, kit: &WebKit) -> Result<(Object, Object)> {
    const PRIVATE: &str = "Could not start a private WebKitGTK session.";
    unsafe {
        let context = (kit.webkit_web_context_new_ephemeral)();
        ensure!(!context.is_null(), PRIVATE);
        (kit.webkit_web_context_set_sandbox_enabled)(context, sandbox().into());
        let data = (kit.webkit_web_context_get_website_data_manager)(context);
        // Never ask the password store of the desktop.
        (kit.webkit_website_data_manager_set_persistent_credential_storage_enabled)(data, 0);
        // Everything except this PC goes to a port where nobody answers. So a
        // page cannot reach a website, not even to look up its address.
        let local = [c"127.0.0.1".as_ptr(), null()];
        let nobody = c"http://127.0.0.1:9".as_ptr();
        let proxy = (kit.webkit_network_proxy_settings_new)(nobody, local.as_ptr());
        (kit.webkit_website_data_manager_set_network_proxy_settings)(data, 2, proxy);
        (kit.webkit_network_proxy_settings_free)(proxy);
        let view = (kit.webkit_web_view_new_with_context)(context);
        ensure!(
            !view.is_null() && (kit.webkit_web_view_is_ephemeral)(view) != 0,
            PRIVATE
        );
        let settings = (kit.webkit_web_view_get_settings)(view);
        (kit.webkit_settings_set_enable_back_forward_navigation_gestures)(settings, 0);
        (kit.webkit_settings_set_enable_developer_extras)(settings, 0);
        (kit.webkit_settings_set_enable_dns_prefetching)(settings, 0);
        (kit.webkit_settings_set_enable_page_cache)(settings, 0);
        (kit.webkit_settings_set_javascript_can_open_windows_automatically)(settings, 0);
        // Graphics drivers are the usual reason for an empty WebKit window on
        // Linux. The app has no 3D or video, so it draws without them.
        (kit.webkit_settings_set_hardware_acceleration_policy)(settings, 2);
        (gtk.gtk_widget_set_size_request)(view, 400, 440);
        Ok((context, view))
    }
}
unsafe fn create_window(gtk: &Gtk, app: Object, view: Object, title: &str) -> Object {
    const SIDE: c_int = 128;
    const POINTS: usize = (SIDE * SIDE * 4) as usize;
    static ICON: &[u8; POINTS] = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba"));
    unsafe {
        let look = (gtk.gtk_settings_get_default)();
        let name = c"gtk-application-prefer-dark-theme".as_ptr();
        (gtk.g_object_set)(look, name, 1 as c_int, null::<c_void>());
        let window = (gtk.gtk_application_window_new)(app);
        let title = text(title);
        (gtk.gtk_window_set_title)(window, title.as_ptr());
        let display = (gtk.gdk_display_get_default)();
        let mut monitor = (gtk.gdk_display_get_primary_monitor)(display);
        if monitor.is_null() {
            monitor = (gtk.gdk_display_get_monitor)(display, 0);
        }
        let mut area = Area::default();
        if !monitor.is_null() {
            (gtk.gdk_monitor_get_workarea)(monitor, &mut area);
        }
        let fit = |size: c_int, room: c_int| if room > 0 { size.min(room) } else { size };
        (gtk.gtk_window_set_default_size)(
            window,
            fit(1350, area.width * 94 / 100),
            fit(930, area.height * 90 / 100),
        );
        let icon = (gtk.gdk_pixbuf_new_from_data)(
            ICON.as_ptr(),
            0,
            1,
            8,
            SIDE,
            SIDE,
            SIDE * 4,
            null(),
            null_mut(),
        );
        if !icon.is_null() {
            (gtk.gtk_window_set_icon)(window, icon);
            (gtk.g_object_unref)(icon);
        }
        (gtk.gtk_container_add)(window, view);
        window
    }
}

pub fn launch(preview: bool, test: bool, reader: bool) -> Result<()> {
    let scratch = test
        .then(|| tempfile::Builder::new().prefix("ov-window-").tempdir())
        .transpose()?;
    if reader && let Some(dir) = &scratch {
        crate::engine::copy_sample(dir.path())?;
    }
    let steps = test.then(|| {
        let steps = checks::steps(reader).iter();
        steps.copied().map(str::to_owned).collect()
    });
    show(preview, steps, || {
        Service::launch(preview, scratch.as_ref().map(|d| d.path()))
    })?;
    if test {
        checks::passed(reader);
    }
    Ok(())
}

/// Open the window and stay until it has closed.
fn show(
    preview: bool,
    steps: Option<Vec<String>>,
    start: impl FnOnce() -> Result<Service>,
) -> Result<()> {
    // SAFETY: reads the user number of this process.
    ensure!(
        unsafe { libc::geteuid() } != 0,
        "Start OffNet Vault as a normal user, without sudo. It never needs administrator rights."
    );
    let gtk = library::gtk().context(NO_DESKTOP)?;
    let webkit = library::webkit().context(MISSING)?;
    let (name, title) = if preview {
        (
            c"com.offnetvault.Preview",
            "OffNet Vault  ·  Offline preview",
        )
    } else {
        (c"com.offnetvault.App", "OffNet Vault")
    };
    // SAFETY: GTK is ready and everything stays on this thread. The window is
    // never released, so even a very late callback finds it.
    unsafe {
        (gtk.g_set_prgname)(c"offnet-vault".as_ptr());
        (gtk.g_set_application_name)(c"OffNet Vault".as_ptr());
        (gtk.gdk_set_program_class)(c"offnet-vault".as_ptr());
        // 32 allows more than one. A test never disturbs an open Vault.
        const SEVERAL: u32 = 32;
        let flags = if steps.is_some() { SEVERAL } else { 0 };
        let mut app = (gtk.gtk_application_new)(name.as_ptr(), flags);
        if (gtk.g_application_register)(app, null_mut(), null_mut()) == 0 {
            // The desktop refused the name. Open anyway.
            app = (gtk.gtk_application_new)(name.as_ptr(), SEVERAL);
        } else if (gtk.g_application_get_is_remote)(app) != 0 {
            // Vault is open already. This brings its window to the front.
            (gtk.g_application_run)(app, 0, null_mut());
            return Ok(());
        }
        let (context, view) = create_view(gtk, webkit)?;
        let window = create_window(gtk, app, view, title);
        let service = start()?;
        let w: &'static Window = Box::leak(Box::new(Window {
            gtk,
            webkit,
            app,
            window,
            view,
            root: format!("{}/", service.origin),
            key: service.window_key.clone(),
            title,
            steps,
            phase: Cell::new(0),
            step: RefCell::new(None),
            service: RefCell::new(Some(service)),
            check: RefCell::new(None),
            started: Cell::new(Instant::now()),
            closing: Cell::new(false),
            talking: Cell::new(false),
            lost: Cell::new(false),
            recovered: Cell::new(false),
            flashing: Cell::new(false),
            last_alert: Cell::new(0),
            problem: RefCell::new(None),
        }));
        w.connect(app, c"activate", activate as *const c_void);
        w.connect(window, c"delete-event", close as *const c_void);
        w.connect(view, c"authenticate", sign_in as *const c_void);
        w.connect(view, c"context-menu", no_menu as *const c_void);
        w.connect(view, c"decide-policy", decide as *const c_void);
        w.connect(view, c"load-changed", loading as *const c_void);
        w.connect(view, c"permission-request", permission as *const c_void);
        w.connect(view, c"web-process-terminated", stopped as *const c_void);
        w.connect(context, c"download-started", download as *const c_void);
        w.open();
        (gtk.gtk_widget_show)(view);
        (gtk.gtk_widget_grab_focus)(view);
        let data = std::ptr::from_ref(w).cast_mut().cast();
        (gtk.g_timeout_add)(200, tick, data);
        (gtk.g_application_run)(app, 0, null_mut());
        // The window goes first, then the service. A problem is shown last.
        (gtk.gtk_widget_destroy)(window);
        drop(w.service.take());
        if let Some(e) = w.problem.take() {
            return Err(e);
        }
        if let Some(steps) = &w.steps {
            ensure!(
                w.phase.get() == steps.len() && w.closing.get(),
                "Self-test ended before clean shutdown"
            );
        }
    }
    Ok(())
}
