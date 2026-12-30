//! Native Android host bridge: JNI calls into the framework-only Kotlin UI and events back.
//!
//! Desktop builds get inert stubs so the shared app code compiles unchanged.

#![allow(unsafe_code)]

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use crate::i18n::Strings;

static FOREGROUND: AtomicBool = AtomicBool::new(false);
static BACKGROUNDED: AtomicBool = AtomicBool::new(false);
static EVENTS: Mutex<VecDeque<HostEvent>> = Mutex::new(VecDeque::new());
static WAKER: Mutex<Option<rune::Waker>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostEvent {
    LoginReady {
        request_id: i64,
        account_jar: String,
        sso: String,
        csrf: String,
        user_agent: String,
        replace_existing: bool,
    },
    LoginClosed {
        request_id: i64,
    },
    Scanned {
        request_id: i64,
        raw: String,
    },
    ScannerClosed {
        request_id: i64,
    },
}

pub fn set_waker(waker: rune::Waker) {
    if let Ok(mut slot) = WAKER.lock() {
        *slot = Some(waker);
    }
}

fn wake() {
    let waker = WAKER.lock().ok().and_then(|slot| slot.clone());
    if let Some(waker) = waker {
        waker();
    }
}

fn queue_event(event: HostEvent) {
    if let Ok(mut queue) = EVENTS.lock() {
        queue.push_back(event);
    }
    wake();
}

pub fn drain_events() -> Vec<HostEvent> {
    EVENTS
        .lock()
        .map(|mut queue| queue.drain(..).collect())
        .unwrap_or_default()
}

pub fn is_foreground() -> bool {
    FOREGROUND.load(Ordering::SeqCst)
}

pub fn take_backgrounded() -> bool {
    BACKGROUNDED.swap(false, Ordering::SeqCst)
}

pub fn open_web_login(request_id: i64, config: &str) {
    #[cfg(target_os = "android")]
    jni::call_ui(
        c"openWebLogin",
        c"(JLjava/lang/String;)V",
        &[jni::JniArg::Long(request_id), jni::JniArg::Str(config)],
    );
    #[cfg(not(target_os = "android"))]
    let _ = (request_id, config);
}

pub fn close_web_login(request_id: i64) {
    #[cfg(target_os = "android")]
    jni::call_ui(c"closeWebLogin", c"(J)V", &[jni::JniArg::Long(request_id)]);
    #[cfg(not(target_os = "android"))]
    let _ = request_id;
}

pub fn login_busy(request_id: i64, message: &str) {
    #[cfg(target_os = "android")]
    jni::call_ui(
        c"loginBusy",
        c"(JLjava/lang/String;)V",
        &[jni::JniArg::Long(request_id), jni::JniArg::Str(message)],
    );
    #[cfg(not(target_os = "android"))]
    let _ = (request_id, message);
}

pub fn login_failed(request_id: i64, message: &str) {
    #[cfg(target_os = "android")]
    jni::call_ui(
        c"loginFailed",
        c"(JLjava/lang/String;)V",
        &[jni::JniArg::Long(request_id), jni::JniArg::Str(message)],
    );
    #[cfg(not(target_os = "android"))]
    let _ = (request_id, message);
}

pub fn login_needs_replace(request_id: i64) {
    #[cfg(target_os = "android")]
    jni::call_ui(
        c"loginNeedsReplace",
        c"(J)V",
        &[jni::JniArg::Long(request_id)],
    );
    #[cfg(not(target_os = "android"))]
    let _ = request_id;
}

pub fn keystore_wrap(alias: &str, plain_base64: &str) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni::call_ui_string(
            c"wrapDeviceKey",
            c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[
                jni::JniArg::Str(alias),
                jni::JniArg::Str(plain_base64),
            ],
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (alias, plain_base64);
        None
    }
}

pub fn keystore_unwrap(alias: &str, blob_base64: &str) -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni::call_ui_string(
            c"unwrapDeviceKey",
            c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[
                jni::JniArg::Str(alias),
                jni::JniArg::Str(blob_base64),
            ],
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (alias, blob_base64);
        None
    }
}

pub fn legacy_vault() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni::call_ui_string(c"legacyVault", c"()Ljava/lang/String;", &[])
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

pub fn legacy_backup_info() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni::call_ui_string(c"legacyBackupInfo", c"()Ljava/lang/String;", &[])
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

pub fn legacy_prefs() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        jni::call_ui_string(c"legacyPrefs", c"()Ljava/lang/String;", &[])
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

pub fn open_scanner(request_id: i64, config: &str) {
    #[cfg(target_os = "android")]
    jni::call_ui(
        c"openScanner",
        c"(JLjava/lang/String;)V",
        &[jni::JniArg::Long(request_id), jni::JniArg::Str(config)],
    );
    #[cfg(not(target_os = "android"))]
    let _ = (request_id, config);
}

pub fn close_scanner(request_id: i64) {
    #[cfg(target_os = "android")]
    jni::call_ui(c"closeScanner", c"(J)V", &[jni::JniArg::Long(request_id)]);
    #[cfg(not(target_os = "android"))]
    let _ = request_id;
}

pub fn login_config(st: &Strings, enrolling: bool, account_label: Option<&str>) -> String {
    let loading_pct = st.loading_page_pct(0).replace("0%", "%d%");
    let page_load_failed = st.page_load_failed("%s");
    let page_http_error = st.page_http_error(0).replace("0", "%d");
    let subtitle = account_label
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(st.enroll_account_label);
    let value = json!({
        "enrolling": enrolling,
        "title": if enrolling { st.link_title_enroll } else { st.link_title_existing },
        "subtitle": subtitle,
        "loadingPage": st.loading_page,
        "loadingPagePct": loading_pct,
        "signInPrompt": st.sign_in_prompt,
        "enrollPrompt": st.enroll_prompt,
        "replacePrompt": st.replace_riot_mobile_prompt,
        "replaceTitle": st.replace_riot_mobile_title,
        "replaceText": st.replace_riot_mobile_text,
        "replaceConfirm": st.replace_riot_mobile_confirm,
        "linkingStatus": st.linking_status,
        "enrollingStatus": st.enrolling_status,
        "linkFailed": st.link_failed,
        "pageTooSlow": st.page_too_slow,
        "pageLoadFailed": page_load_failed,
        "pageHttpError": page_http_error,
        "errAlreadyEnabled": st.err_riot_mobile_already_enabled,
        "back": st.back,
        "reload": st.reload,
        "reloadPage": st.reload_page,
        "retry": st.retry,
        "cancel": st.cancel,
        "webFooter": st.web_footer,
    });
    serde_json::to_string(&value).unwrap_or_else(|_| "{}".into())
}

pub fn scanner_config(st: &Strings) -> String {
    let value = json!({
        "title": st.scan_title_sign_in,
        "hint": st.scan_hint_sign_in,
        "invalid": st.scan_invalid_sign_in,
        "defaultInvalid": st.scanner_default_invalid,
        "zoomHint": st.scanner_zoom_hint,
        "torchOn": st.scanner_torch_on,
        "torchOff": st.scanner_torch_off,
        "permissionTitle": st.scanner_permission_title,
        "permissionBody": st.scanner_permission_body,
        "allowCamera": st.scanner_allow_camera,
        "back": st.back,
    });
    serde_json::to_string(&value).unwrap_or_else(|_| "{}".into())
}

#[cfg(target_os = "android")]
mod jni {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr;

    use rune_core::android_ffi::{
        JNIEnv, JNIInvokeInterface_, JNINativeInterface_, JNI_FALSE, JNI_TRUE, JavaVM,
        JavaVMAttachArgs, jboolean, jbyte, jbyteArray, jclass, jint, jlong, jsize, jstring,
        jvalue,
    };
    use rune_core::android_jni::{JniAttachArgs, JniInvokeOps, with_attached_env};

    use super::{HostEvent, queue_event, set_foreground, wake};

    #[derive(Clone, Copy)]
    struct HostJniOps;

    unsafe fn vm_table<'a>(vm: *mut JavaVM) -> Option<&'a JNIInvokeInterface_> {
        if vm.is_null() {
            return None;
        }
        unsafe { (*vm).as_ref() }
    }

    unsafe impl JniInvokeOps for HostJniOps {
        unsafe fn get_env(vm: *mut c_void, penv: *mut *mut c_void, version: i32) -> Option<i32> {
            let vm = vm.cast::<JavaVM>();
            unsafe {
                let get_env = vm_table(vm)?.GetEnv?;
                Some(get_env(vm, penv, version))
            }
        }

        unsafe fn attach_daemon(
            vm: *mut c_void,
            penv: *mut *mut c_void,
            args: &JniAttachArgs,
        ) -> Option<i32> {
            let vm = vm.cast::<JavaVM>();
            let mut raw = JavaVMAttachArgs {
                version: args.version,
                name: args.name,
                group: args.group.cast(),
            };
            unsafe {
                let attach = vm_table(vm)?.AttachCurrentThreadAsDaemon?;
                Some(attach(vm, penv, ptr::from_mut(&mut raw).cast::<c_void>()))
            }
        }

        unsafe fn attach(
            vm: *mut c_void,
            penv: *mut *mut c_void,
            args: &JniAttachArgs,
        ) -> Option<i32> {
            let vm = vm.cast::<JavaVM>();
            let mut raw = JavaVMAttachArgs {
                version: args.version,
                name: args.name,
                group: args.group.cast(),
            };
            unsafe {
                let attach = vm_table(vm)?.AttachCurrentThread?;
                Some(attach(vm, penv, ptr::from_mut(&mut raw).cast::<c_void>()))
            }
        }

        unsafe fn detach(vm: *mut c_void) {
            let vm = vm.cast::<JavaVM>();
            unsafe {
                if let Some(detach) = vm_table(vm).and_then(|table| table.DetachCurrentThread) {
                    let _ = detach(vm);
                }
            }
        }
    }

    pub enum JniArg<'a> {
        Long(i64),
        Str(&'a str),
    }

    fn with_env<R>(f: impl FnOnce(*mut JNIEnv) -> R) -> Option<R> {
        let vm = rune::android::java_vm()?;
        // SAFETY: `java_vm` returns the process-lifetime `JavaVM*` captured by Rune.
        unsafe {
            with_attached_env::<HostJniOps, _>(vm.as_ptr(), |env| f(env.cast::<JNIEnv>()))
        }
    }

    unsafe fn clear_exception(env: *mut JNIEnv, table: &JNINativeInterface_) {
        if let Some(check) = table.ExceptionCheck
            && unsafe { check(env) } != JNI_FALSE
            && let Some(clear) = table.ExceptionClear
        {
            unsafe { clear(env) };
        }
    }

    unsafe fn delete_local_ref(env: *mut JNIEnv, table: &JNINativeInterface_, obj: jclass) {
        if !obj.is_null()
            && let Some(delete) = table.DeleteLocalRef
        {
            unsafe { delete(env, obj.cast()) };
        }
    }

    unsafe fn new_string(
        env: *mut JNIEnv,
        table: &JNINativeInterface_,
        text: &str,
    ) -> Option<jstring> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let empty = [0u16; 1];
        let ptr = if units.is_empty() {
            empty.as_ptr()
        } else {
            units.as_ptr()
        };
        let new_string = table.NewString?;
        let out = unsafe { new_string(env, ptr, units.len() as jsize) };
        if out.is_null() || unsafe { table.ExceptionCheck.map(|f| f(env)) } == Some(JNI_TRUE) {
            if let Some(clear) = table.ExceptionClear {
                unsafe { clear(env) };
            }
            return None;
        }
        Some(out)
    }

    unsafe fn read_string(
        env: *mut JNIEnv,
        table: &JNINativeInterface_,
        value: jstring,
    ) -> Option<String> {
        if value.is_null() {
            return None;
        }
        let get_len = table.GetStringLength?;
        let get_chars = table.GetStringChars?;
        let release = table.ReleaseStringChars?;
        let len = unsafe { get_len(env, value) };
        if len < 0 {
            return None;
        }
        let chars = unsafe { get_chars(env, value, ptr::null_mut()) };
        if chars.is_null() {
            return None;
        }
        let units = unsafe { std::slice::from_raw_parts(chars, len as usize) };
        let text: String = char::decode_utf16(units.iter().copied())
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        unsafe { release(env, value, chars) };
        Some(text)
    }

    /// Calls a static `void(String...)` method on `moe.mja.tobira.TobiraUi`.
    pub fn call_ui(method: &CStr, sig: &CStr, args: &[JniArg<'_>]) -> bool {
        with_env(|env| unsafe {
            let Some(table) = (*env).as_ref() else {
                return false;
            };
            let Some(find_class) = table.FindClass else {
                return false;
            };
            let class = find_class(env, c"moe/mja/tobira/TobiraUi".as_ptr());
            if class.is_null() {
                clear_exception(env, table);
                return false;
            }
            let Some(get_method) = table.GetStaticMethodID else {
                delete_local_ref(env, table, class);
                return false;
            };
            let method_id = get_method(env, class, method.as_ptr(), sig.as_ptr());
            if method_id.is_null() {
                clear_exception(env, table);
                delete_local_ref(env, table, class);
                return false;
            }
            let mut locals: Vec<jstring> = Vec::new();
            let mut values: Vec<jvalue> = Vec::with_capacity(args.len());
            let mut ok = true;
            for arg in args {
                match arg {
                    JniArg::Long(v) => values.push(jvalue { j: *v }),
                    JniArg::Str(text) => match new_string(env, table, text) {
                        Some(js) => {
                            locals.push(js);
                            values.push(jvalue { l: js.cast() });
                        }
                        None => {
                            ok = false;
                            break;
                        }
                    },
                }
            }
            if ok {
                if let Some(call) = table.CallStaticVoidMethodA {
                    let ptr = if values.is_empty() {
                        ptr::null()
                    } else {
                        values.as_ptr()
                    };
                    call(env, class, method_id, ptr);
                    clear_exception(env, table);
                } else {
                    ok = false;
                }
            }
            for local in locals {
                delete_local_ref(env, table, local);
            }
            delete_local_ref(env, table, class);
            ok
        })
        .unwrap_or(false)
    }

    /// Calls a static `String`-returning method on `moe.mja.tobira.TobiraUi`.
    pub fn call_ui_string(method: &CStr, sig: &CStr, args: &[JniArg<'_>]) -> Option<String> {
        with_env(|env| unsafe {
            let table = (*env).as_ref()?;
            let find_class = table.FindClass?;
            let class = find_class(env, c"moe/mja/tobira/TobiraUi".as_ptr());
            if class.is_null() {
                clear_exception(env, table);
                return None;
            }
            let Some(get_method) = table.GetStaticMethodID else {
                delete_local_ref(env, table, class);
                return None;
            };
            let method_id = get_method(env, class, method.as_ptr(), sig.as_ptr());
            if method_id.is_null() {
                clear_exception(env, table);
                delete_local_ref(env, table, class);
                return None;
            }
            let mut locals: Vec<jstring> = Vec::new();
            let mut values: Vec<jvalue> = Vec::with_capacity(args.len());
            let mut ok = true;
            for arg in args {
                match arg {
                    JniArg::Long(v) => values.push(jvalue { j: *v }),
                    JniArg::Str(text) => match new_string(env, table, text) {
                        Some(js) => {
                            locals.push(js);
                            values.push(jvalue { l: js.cast() });
                        }
                        None => {
                            ok = false;
                            break;
                        }
                    },
                }
            }
            let result = if ok {
                table.CallStaticObjectMethodA.and_then(|call| {
                    let ptr = if values.is_empty() {
                        ptr::null()
                    } else {
                        values.as_ptr()
                    };
                    let out = call(env, class, method_id, ptr);
                    let failed = out.is_null()
                        || table.ExceptionCheck.map(|f| f(env)) == Some(JNI_TRUE);
                    if failed {
                        if let Some(clear) = table.ExceptionClear {
                            clear(env);
                        }
                        delete_local_ref(env, table, out);
                        None
                    } else {
                        let text = read_string(env, table, out);
                        delete_local_ref(env, table, out);
                        text
                    }
                })
            } else {
                None
            };
            for local in locals {
                delete_local_ref(env, table, local);
            }
            delete_local_ref(env, table, class);
            result
        })
        .flatten()
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_setForeground(
        _env: *mut JNIEnv,
        _class: jclass,
        foreground: jboolean,
    ) {
        let changed = set_foreground(foreground != JNI_FALSE);
        if changed {
            wake();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_onLoginReady(
        env: *mut JNIEnv,
        _class: jclass,
        request_id: jlong,
        account_jar: jstring,
        sso: jstring,
        csrf: jstring,
        user_agent: jstring,
        replace_existing: jboolean,
    ) {
        unsafe {
            let Some(table) = (*env).as_ref() else {
                return;
            };
            let (Some(account_jar), Some(sso), Some(csrf), Some(user_agent)) = (
                read_string(env, table, account_jar),
                read_string(env, table, sso),
                read_string(env, table, csrf),
                read_string(env, table, user_agent),
            ) else {
                return;
            };
            queue_event(HostEvent::LoginReady {
                request_id,
                account_jar,
                sso,
                csrf,
                user_agent,
                replace_existing: replace_existing != JNI_FALSE,
            });
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_onLoginClosed(
        _env: *mut JNIEnv,
        _class: jclass,
        request_id: jlong,
    ) {
        queue_event(HostEvent::LoginClosed { request_id });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_onScannerClosed(
        _env: *mut JNIEnv,
        _class: jclass,
        request_id: jlong,
    ) {
        queue_event(HostEvent::ScannerClosed { request_id });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_onScanned(
        env: *mut JNIEnv,
        _class: jclass,
        request_id: jlong,
        raw: jstring,
    ) -> jboolean {
        unsafe {
            let Some(table) = (*env).as_ref() else {
                return JNI_FALSE;
            };
            let Some(raw) = read_string(env, table, raw) else {
                return JNI_FALSE;
            };
            if crate::core::qr::parse_sign_in(&raw).is_none() {
                return JNI_FALSE;
            }
            queue_event(HostEvent::Scanned { request_id, raw });
            JNI_TRUE
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_moe_mja_tobira_TobiraNative_decodeQr(
        env: *mut JNIEnv,
        _class: jclass,
        plane: jbyteArray,
        width: jint,
        height: jint,
        row_stride: jint,
        pixel_stride: jint,
        rotation: jint,
    ) -> jstring {
        unsafe {
            let Some(table) = (*env).as_ref() else {
                return ptr::null_mut();
            };
            if plane.is_null() || width <= 0 || height <= 0 || row_stride <= 0 || pixel_stride <= 0 {
                return ptr::null_mut();
            }
            let (Some(get_len), Some(get_region)) =
                (table.GetArrayLength, table.GetByteArrayRegion)
            else {
                return ptr::null_mut();
            };
            let len = get_len(env, plane);
            if len <= 0 || len > 64 * 1024 * 1024 {
                return ptr::null_mut();
            }
            let mut buf = vec![0i8; len as usize];
            get_region(env, plane, 0, len, buf.as_mut_ptr());
            if let Some(check) = table.ExceptionCheck
                && check(env) != JNI_FALSE
            {
                if let Some(clear) = table.ExceptionClear {
                    clear(env);
                }
                return ptr::null_mut();
            }
            let bytes = std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len());
            let Some(text) = crate::core::scan::decode_qr_y(
                bytes,
                width as usize,
                height as usize,
                row_stride as usize,
                pixel_stride as usize,
                rotation,
            ) else {
                return ptr::null_mut();
            };
            match new_string(env, table, &text) {
                Some(js) => js,
                None => ptr::null_mut(),
            }
        }
    }

    // Keep the unused c_char import meaningful across toolchains.
    const _: Option<*const c_char> = None;
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn set_foreground(value: bool) -> bool {
    let changed = FOREGROUND.swap(value, Ordering::SeqCst) != value;
    if changed && !value {
        BACKGROUNDED.store(true, Ordering::SeqCst);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{AppLang, strings_for};

    #[test]
    fn login_config_carries_templates() {
        let st = strings_for(AppLang::EnUs);
        let raw = login_config(&st, true, None);
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["enrolling"], true);
        assert_eq!(value["title"], st.link_title_enroll);
        assert_eq!(value["subtitle"], st.enroll_account_label);
        assert_eq!(value["loadingPagePct"], "Loading Riot page... %d%");
        assert_eq!(value["pageLoadFailed"], "Failed to load Riot page: %s");
        assert_eq!(value["pageHttpError"], "Riot page returned HTTP %d.");
        assert_eq!(value["errAlreadyEnabled"], st.err_riot_mobile_already_enabled);

        let link = login_config(&st, false, Some("Main#EUW"));
        let link_value: serde_json::Value = serde_json::from_str(&link).unwrap();
        assert_eq!(link_value["enrolling"], false);
        assert_eq!(link_value["title"], st.link_title_existing);
        assert_eq!(link_value["subtitle"], "Main#EUW");
    }

    #[test]
    fn scanner_config_has_strings() {
        let st = strings_for(AppLang::IdId);
        let raw = scanner_config(&st);
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["title"], st.scan_title_sign_in);
        assert_eq!(value["hint"], st.scan_hint_sign_in);
        assert_eq!(value["invalid"], st.scan_invalid_sign_in);
        assert_eq!(value["torchOn"], st.scanner_torch_on);
        assert_eq!(value["torchOff"], st.scanner_torch_off);
    }
}
