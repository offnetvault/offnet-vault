//! The functions of GTK 3 and WebKitGTK that the window needs. Both belong to
//! the Linux system. They are loaded when the window opens, so the app can say
//! what is missing instead of not starting at all.
use anyhow::{Context, Result};
use std::{
    ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_ulong, c_void},
    ptr::{null, null_mut},
    sync::OnceLock,
};

pub type Object = *mut c_void;
pub type Text = *const c_char;
/// Zero is false, as in C.
pub type Flag = c_int;
pub type Tick = unsafe extern "C" fn(Object) -> Flag;
pub type Ready = unsafe extern "C" fn(Object, Object, Object);

#[repr(C)]
pub struct Color(pub c_double, pub c_double, pub c_double, pub c_double);
#[repr(C)]
#[derive(Default)]
pub struct Area {
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
}

macro_rules! library {
    ($title:ident: $($name:ident: $kind:ty;)*) => {
        pub struct $title { $(pub $name: $kind,)* }
        impl $title {
            // SAFETY: the types below are copied from the C headers of GTK 3
            // and WebKitGTK 4.1. The library stays loaded until the app ends.
            unsafe fn find(library: Object) -> Option<Self> {
                Some(Self { $($name: {
                    let name = concat!(stringify!($name), "\0");
                    let found = unsafe { libc::dlsym(library, name.as_ptr().cast()) };
                    if found.is_null() {
                        return None;
                    }
                    unsafe { std::mem::transmute::<*mut c_void, $kind>(found) }
                },)* })
            }
        }
    };
}
library! { Gtk:
    g_application_get_dbus_connection: unsafe extern "C" fn(Object) -> Object;
    g_application_get_is_remote: unsafe extern "C" fn(Object) -> Flag;
    g_application_quit: unsafe extern "C" fn(Object);
    g_application_register: unsafe extern "C" fn(Object, Object, *mut Object) -> Flag;
    g_application_run: unsafe extern "C" fn(Object, c_int, *mut *mut c_char) -> c_int;
    g_dbus_connection_call: unsafe extern "C" fn(
        Object, Text, Text, Text, Text, Object, Object, c_uint, c_int, Object, Option<Ready>, Object,
    );
    g_error_free: unsafe extern "C" fn(Object);
    g_free: unsafe extern "C" fn(Object);
    g_object_set: unsafe extern "C" fn(Object, Text, ...);
    g_object_unref: unsafe extern "C" fn(Object);
    g_set_application_name: unsafe extern "C" fn(Text);
    g_set_prgname: unsafe extern "C" fn(Text);
    g_signal_connect_data: unsafe extern "C" fn(
        Object, Text, *const c_void, Object, *const c_void, c_uint,
    ) -> c_ulong;
    g_timeout_add: unsafe extern "C" fn(c_uint, Tick, Object) -> c_uint;
    g_variant_parse: unsafe extern "C" fn(Object, Text, Text, *mut Text, *mut Object) -> Object;
    gdk_display_beep: unsafe extern "C" fn(Object);
    gdk_display_get_default: unsafe extern "C" fn() -> Object;
    gdk_display_get_monitor: unsafe extern "C" fn(Object, c_int) -> Object;
    gdk_display_get_primary_monitor: unsafe extern "C" fn(Object) -> Object;
    gdk_monitor_get_workarea: unsafe extern "C" fn(Object, *mut Area);
    gdk_pixbuf_new_from_data: unsafe extern "C" fn(
        *const u8, c_int, Flag, c_int, c_int, c_int, c_int, *const c_void, Object,
    ) -> Object;
    gdk_set_program_class: unsafe extern "C" fn(Text);
    gtk_application_new: unsafe extern "C" fn(Text, c_uint) -> Object;
    gtk_application_window_new: unsafe extern "C" fn(Object) -> Object;
    gtk_container_add: unsafe extern "C" fn(Object, Object);
    gtk_dialog_run: unsafe extern "C" fn(Object) -> c_int;
    gtk_dialog_set_default_response: unsafe extern "C" fn(Object, c_int);
    gtk_file_chooser_get_uri: unsafe extern "C" fn(Object) -> *mut c_char;
    gtk_file_chooser_native_new: unsafe extern "C" fn(Text, Object, c_int, Text, Text) -> Object;
    gtk_file_chooser_set_current_name: unsafe extern "C" fn(Object, Text);
    gtk_file_chooser_set_do_overwrite_confirmation: unsafe extern "C" fn(Object, Flag);
    gtk_init_check: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char) -> Flag;
    gtk_message_dialog_new: unsafe extern "C" fn(Object, c_uint, c_int, c_int, Text, ...) -> Object;
    gtk_native_dialog_run: unsafe extern "C" fn(Object) -> c_int;
    gtk_settings_get_default: unsafe extern "C" fn() -> Object;
    gtk_show_uri_on_window: unsafe extern "C" fn(Object, Text, u32, *mut Object) -> Flag;
    gtk_widget_destroy: unsafe extern "C" fn(Object);
    gtk_widget_grab_focus: unsafe extern "C" fn(Object);
    gtk_widget_set_sensitive: unsafe extern "C" fn(Object, Flag);
    gtk_widget_set_size_request: unsafe extern "C" fn(Object, c_int, c_int);
    gtk_widget_show: unsafe extern "C" fn(Object);
    gtk_window_is_active: unsafe extern "C" fn(Object) -> Flag;
    gtk_window_present: unsafe extern "C" fn(Object);
    gtk_window_set_default_size: unsafe extern "C" fn(Object, c_int, c_int);
    gtk_window_set_icon: unsafe extern "C" fn(Object, Object);
    gtk_window_set_title: unsafe extern "C" fn(Object, Text);
    gtk_window_set_urgency_hint: unsafe extern "C" fn(Object, Flag);
}
library! { WebKit:
    jsc_value_to_json: unsafe extern "C" fn(Object, c_uint) -> *mut c_char;
    webkit_authentication_request_authenticate: unsafe extern "C" fn(Object, Object);
    webkit_authentication_request_cancel: unsafe extern "C" fn(Object);
    webkit_authentication_request_get_host: unsafe extern "C" fn(Object) -> Text;
    webkit_authentication_request_get_port: unsafe extern "C" fn(Object) -> c_uint;
    webkit_authentication_request_is_for_proxy: unsafe extern "C" fn(Object) -> Flag;
    webkit_authentication_request_is_retry: unsafe extern "C" fn(Object) -> Flag;
    webkit_credential_free: unsafe extern "C" fn(Object);
    webkit_credential_new: unsafe extern "C" fn(Text, Text, c_int) -> Object;
    webkit_download_cancel: unsafe extern "C" fn(Object);
    webkit_download_get_request: unsafe extern "C" fn(Object) -> Object;
    webkit_download_set_allow_overwrite: unsafe extern "C" fn(Object, Flag);
    webkit_download_set_destination: unsafe extern "C" fn(Object, Text);
    webkit_javascript_result_get_js_value: unsafe extern "C" fn(Object) -> Object;
    webkit_javascript_result_unref: unsafe extern "C" fn(Object);
    webkit_navigation_action_get_request: unsafe extern "C" fn(Object) -> Object;
    webkit_navigation_action_is_user_gesture: unsafe extern "C" fn(Object) -> Flag;
    webkit_navigation_policy_decision_get_navigation_action: unsafe extern "C" fn(Object) -> Object;
    webkit_network_proxy_settings_free: unsafe extern "C" fn(Object);
    webkit_network_proxy_settings_new: unsafe extern "C" fn(Text, *const Text) -> Object;
    webkit_permission_request_deny: unsafe extern "C" fn(Object);
    webkit_policy_decision_ignore: unsafe extern "C" fn(Object);
    webkit_settings_set_enable_back_forward_navigation_gestures: unsafe extern "C" fn(Object, Flag);
    webkit_settings_set_enable_developer_extras: unsafe extern "C" fn(Object, Flag);
    webkit_settings_set_enable_dns_prefetching: unsafe extern "C" fn(Object, Flag);
    webkit_settings_set_enable_page_cache: unsafe extern "C" fn(Object, Flag);
    webkit_settings_set_hardware_acceleration_policy: unsafe extern "C" fn(Object, c_int);
    webkit_settings_set_javascript_can_open_windows_automatically: unsafe extern "C" fn(Object, Flag);
    webkit_uri_request_get_uri: unsafe extern "C" fn(Object) -> Text;
    webkit_web_context_get_website_data_manager: unsafe extern "C" fn(Object) -> Object;
    webkit_web_context_new_ephemeral: unsafe extern "C" fn() -> Object;
    webkit_web_context_set_sandbox_enabled: unsafe extern "C" fn(Object, Flag);
    webkit_web_view_get_settings: unsafe extern "C" fn(Object) -> Object;
    webkit_web_view_get_uri: unsafe extern "C" fn(Object) -> Text;
    webkit_web_view_is_ephemeral: unsafe extern "C" fn(Object) -> Flag;
    webkit_web_view_load_uri: unsafe extern "C" fn(Object, Text);
    webkit_web_view_new_with_context: unsafe extern "C" fn(Object) -> Object;
    webkit_web_view_run_javascript: unsafe extern "C" fn(Object, Text, Object, Option<Ready>, Object);
    webkit_web_view_run_javascript_finish: unsafe extern "C" fn(Object, Object, *mut Object) -> Object;
    webkit_web_view_set_background_color: unsafe extern "C" fn(Object, *const Color);
    webkit_web_view_stop_loading: unsafe extern "C" fn(Object);
    webkit_website_data_manager_set_network_proxy_settings: unsafe extern "C" fn(Object, c_int, Object);
    webkit_website_data_manager_set_persistent_credential_storage_enabled: unsafe extern "C" fn(Object, Flag);
}

static GTK: OnceLock<Option<Gtk>> = OnceLock::new();
static WEBKIT: OnceLock<Option<WebKit>> = OnceLock::new();

fn open(name: &CStr) -> Object {
    // SAFETY: a fixed library name. The system decides where it is.
    unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) }
}
/// None without a desktop, or on a system without GTK 3.
pub fn gtk() -> Option<&'static Gtk> {
    GTK.get_or_init(|| {
        let library = open(c"libgtk-3.so.0");
        if library.is_null() {
            return None;
        }
        let gtk = unsafe { Gtk::find(library) }?;
        // SAFETY: the first GTK call, on the thread that keeps the window.
        (unsafe { (gtk.gtk_init_check)(null_mut(), null_mut()) } != 0).then_some(gtk)
    })
    .as_ref()
}
pub fn webkit() -> Option<&'static WebKit> {
    WEBKIT
        .get_or_init(|| {
            let library = open(c"libwebkit2gtk-4.1.so.0");
            (!library.is_null())
                .then(|| unsafe { WebKit::find(library) })
                .flatten()
        })
        .as_ref()
}

/// Text for C. Page text never gets here, so a zero byte means a mistake.
pub fn text(value: &str) -> CString {
    CString::new(value.replace('\0', " ")).expect("no zero byte")
}
/// Copy text that C keeps.
pub fn read(value: Text) -> String {
    if value.is_null() {
        return String::new();
    }
    // SAFETY: GTK and WebKit return zero-terminated text that stays for the call.
    unsafe { CStr::from_ptr(value) }
        .to_string_lossy()
        .into_owned()
}
/// Notifications go to the desktop itself, so they need no extra library.
pub fn notify(gtk: &Gtk, app: Object, message: &str, urgent: bool) -> Result<()> {
    let level = if urgent { 2 } else { 1 };
    // The two texts are fixed parts of this app.
    let body = text(&format!(
        "('OffNet Vault', uint32 0, 'offnet-vault', 'OffNet Vault', '{message}', @as [], \
         {{'urgency': <byte {level}>, 'desktop-entry': <'offnet-vault'>}}, 45000)"
    ));
    // SAFETY: the call takes over the new variant. Nobody waits for an answer.
    unsafe {
        let bus = (gtk.g_application_get_dbus_connection)(app);
        anyhow::ensure!(!bus.is_null(), "No desktop bus");
        let body = (gtk.g_variant_parse)(null_mut(), body.as_ptr(), null(), null_mut(), null_mut());
        let body = std::ptr::NonNull::new(body).context("Invalid notification")?;
        (gtk.g_dbus_connection_call)(
            bus,
            c"org.freedesktop.Notifications".as_ptr(),
            c"/org/freedesktop/Notifications".as_ptr(),
            c"org.freedesktop.Notifications".as_ptr(),
            c"Notify".as_ptr(),
            body.as_ptr(),
            null_mut(),
            0,
            -1,
            null_mut(),
            None,
            null_mut(),
        );
    }
    Ok(())
}
