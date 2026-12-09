use bilimusic_core::Engine;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn failure(message: &str) -> String {
    serde_json::json!({
        "ok": false,
        "error": {"code": "mobile_bridge", "message": message}
    })
    .to_string()
}

fn response(action: impl FnOnce() -> String) -> *mut c_char {
    let value =
        catch_unwind(AssertUnwindSafe(action)).unwrap_or_else(|_| failure("Rust 播放服务发生错误"));
    CString::new(value)
        .unwrap_or_else(|_| CString::new(failure("播放服务响应无效")).expect("valid JSON"))
        .into_raw()
}

fn decode(input: &*const c_char) -> Result<&str, String> {
    if input.is_null() {
        return Err(failure("播放服务请求为空"));
    }
    // Native callers keep the nul-terminated UTF-8 buffer alive for this call.
    unsafe { CStr::from_ptr(*input) }
        .to_str()
        .map_err(|_| failure("播放服务请求编码无效"))
}

/// # Safety
/// The directory pointer must refer to a live, nul-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bilimusic_open(data_dir: *const c_char) -> *mut c_char {
    response(|| {
        let data_dir = match decode(&data_dir) {
            Ok(value) => value,
            Err(error) => return error,
        };
        let Ok(mut engine) = ENGINE.lock() else {
            return failure("播放服务初始化失败");
        };
        if engine.is_none() {
            match Engine::open(data_dir) {
                Ok(opened) => *engine = Some(opened),
                Err(error) => return failure(&error.to_string()),
            }
        }
        String::from(r#"{"ok":true,"data":null}"#)
    })
}

/// # Safety
/// The request pointer must refer to a live, nul-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bilimusic_call(request: *const c_char) -> *mut c_char {
    response(|| {
        let request = match decode(&request) {
            Ok(value) => value,
            Err(error) => return error,
        };
        let engine = ENGINE.lock().ok().and_then(|locked| locked.clone());
        match engine {
            Some(engine) => engine.call(request),
            None => failure("播放服务尚未初始化"),
        }
    })
}

/// # Safety
/// The pointer must be null or a response allocated by this crate and freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bilimusic_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

/// Imports an opaque credential from the native Android account vault.
///
/// # Safety
/// `value` must refer to a live, nul-terminated UTF-8 string for this call.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bilimusic_restore_account(value: *const c_char) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(value) = decode(&value) else {
            return 0;
        };
        let engine = ENGINE.lock().ok().and_then(|locked| locked.clone());
        i32::from(engine.is_some_and(|engine| engine.restore_account(value).is_ok()))
    }))
    .unwrap_or(0)
}

/// Returns the credential only to JNI for immediate encryption in the Android vault.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn bilimusic_export_account() -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let engine = ENGINE.lock().ok().and_then(|locked| locked.clone())?;
        let credential = engine.export_account().ok().flatten()?;
        CString::new(credential).ok().map(CString::into_raw)
    }))
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// The pointer must be null or the result of `bilimusic_export_account`, freed once.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bilimusic_free_account(value: *mut c_char) {
    if !value.is_null() {
        let mut bytes = unsafe { CString::from_raw(value) }.into_bytes_with_nul();
        for byte in &mut bytes {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
    }
}
