//! Android: the barcode scanner and the camera, run by the Kotlin side (`app.loser.LoserBridge`).
//!
//! Requests go out through a queue that a Kotlin thread waits on (`nativeNextRequest`), so Rust
//! never calls into Java. Results come back through `nativeBarcode` / `nativePhoto` /
//! `nativeCancelled`, which hand them to the function [`on_result`] registered.

use std::collections::VecDeque;
use std::ffi::CString;
use std::ptr;
use std::sync::{Condvar, Mutex};

use jni_sys::{JNIEnv, jclass, jint, jlong, jstring};

/// What the camera side brought back.
pub enum Capture {
    /// A barcode's digits.
    Barcode(String),
    /// The path of a downscaled JPEG of the label.
    Photo(String),
    /// The person backed out, or the scanner isn't available (with a message).
    Cancelled(String),
    /// Health Connect access: 0 granted, 1 not granted, 2 Health Connect missing or unsupported.
    StepsAccess(i32),
    /// A diary day's steps (`YYYY-MM-DD`), or -1 when they couldn't be read.
    Steps(String, i64),
    /// Installing an update failed or was cancelled.
    InstallFailed(String),
}

type ResultFn = Box<dyn Fn(Capture) + Send>;
static RESULT: Mutex<Option<ResultFn>> = Mutex::new(None);

pub fn on_result(f: impl Fn(Capture) + Send + 'static) {
    *RESULT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(f));
}

fn deliver(c: Capture) {
    if let Some(f) = &*RESULT.lock().unwrap_or_else(|e| e.into_inner()) {
        f(c);
    }
}

static REQUEST: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static REQUEST_READY: Condvar = Condvar::new();

fn request(what: &str) {
    let mut q = REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    // Step reads repeat: one waiting is enough.
    if !q.iter().any(|w| w == what) {
        q.push_back(what.to_owned());
    }
    REQUEST_READY.notify_all();
}

/// Opens Google's barcode scanner.
pub fn scan_barcode() {
    request("barcode");
}

/// Opens the camera for a photo of the nutrition table or plate.
pub fn take_photo() {
    request("photo");
}

/// Opens the system photo picker to upload an existing photo.
pub fn pick_photo() {
    request("pick-photo");
}

/// Asks for Health Connect's step permission (shows its dialog when not yet granted).
pub fn steps_access() {
    request("steps-access");
}

/// Reads the steps between two moments (Unix ms) for a diary day.
pub fn read_steps(day: &str, start_ms: i64, end_ms: i64) {
    request(&format!("steps:{day}:{start_ms}:{end_ms}"));
}

/// Redraws the home-screen widget from `widget.json`.
pub fn update_widget() {
    request("widget");
}

/// Hands a downloaded update's APK to the system installer (`LoserUpdate`).
pub fn install(path: &str) {
    request(&format!("install:{path}"));
}

/// Opens the share sheet for a file in the app's files directory.
pub fn share_file(path: &str) {
    request(&format!("share:{path}"));
}

/// `LoserBridge.nativeNextRequest()`: blocks the bridge thread until there's something to do.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeNextRequest(env: *mut JNIEnv, _class: jclass) -> jstring {
    let mut slot = REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    let what = loop {
        if let Some(w) = slot.pop_front() {
            break w;
        }
        slot = REQUEST_READY.wait(slot).unwrap_or_else(|e| e.into_inner());
    };
    drop(slot);
    let Ok(c) = CString::new(what) else { return ptr::null_mut() };
    // SAFETY: called by ART with a valid env; `c` is NUL-terminated ASCII (valid modified UTF-8).
    unsafe { ((**env).NewStringUTF.unwrap())(env, c.as_ptr()) }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeBarcode(env: *mut JNIEnv, _class: jclass, code: jstring) {
    // SAFETY: called by ART with a valid env and a live (or null) string reference.
    match unsafe { rust_string(env, code) } {
        Some(code) if !code.is_empty() => deliver(Capture::Barcode(code)),
        _ => deliver(Capture::Cancelled(String::new())),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativePhoto(env: *mut JNIEnv, _class: jclass, path: jstring) {
    // SAFETY: called by ART with a valid env and a live (or null) string reference.
    match unsafe { rust_string(env, path) } {
        Some(p) if !p.is_empty() => deliver(Capture::Photo(p)),
        _ => deliver(Capture::Cancelled(String::new())),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeCancelled(env: *mut JNIEnv, _class: jclass, message: jstring) {
    // SAFETY: called by ART with a valid env and a live (or null) string reference.
    let m = unsafe { rust_string(env, message) }.unwrap_or_default();
    deliver(Capture::Cancelled(m));
}

/// A Rust string from a Java one.
///
/// # Safety
/// `env` must be a valid JNI environment for this thread and `s` a live string reference or null.
unsafe fn rust_string(env: *mut JNIEnv, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: per the caller, `env` and `s` are valid.
    unsafe {
        let f = &**env;
        let chars = (f.GetStringUTFChars.unwrap())(env, s, ptr::null_mut());
        if chars.is_null() {
            return None;
        }
        let out = std::ffi::CStr::from_ptr(chars).to_string_lossy().into_owned();
        (f.ReleaseStringUTFChars.unwrap())(env, s, chars);
        Some(out)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeStepsAccess(_env: *mut JNIEnv, _class: jclass, status: jint) {
    deliver(Capture::StepsAccess(status));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeSteps(env: *mut JNIEnv, _class: jclass, day: jstring, count: jlong) {
    // SAFETY: called by ART with a valid env and a live (or null) string reference.
    if let Some(day) = unsafe { rust_string(env, day) } {
        deliver(Capture::Steps(day, count));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_loser_LoserBridge_nativeInstallFailed(env: *mut JNIEnv, _class: jclass, message: jstring) {
    // SAFETY: called by ART with a valid env and a live (or null) string reference.
    let m = unsafe { rust_string(env, message) }.unwrap_or_default();
    deliver(Capture::InstallFailed(m));
}
