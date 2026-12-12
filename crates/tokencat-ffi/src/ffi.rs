//! C ABI only. All exported names are unique in the tokencat_ namespace.
//! Non-null inputs must obey the lifetime and ownership rules in tokencat.h.

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut};

use tokencat_core::{APP_VERSION, HubSnapshot};
use tokencat_daemon::{CollectorSet, ConfigSource, RuntimeOptions, UpdateSource};

use crate::{Result, TokenCatHandle, json, require_host_thread, runtime, updates};

type Output = *mut *mut c_char;
type SnapshotCallback = unsafe extern "C" fn(*const c_char, *mut c_void);

pub(super) struct Callback {
    function: SnapshotCallback,
    data: *mut c_void,
}

// SAFETY: The host permits background invocation and keeps both pointers
// valid until the previous task is joined. Only that task owns this pair.
unsafe impl Send for Callback {}

impl Callback {
    pub(super) fn deliver(&self, payload: &CStr) {
        // SAFETY: Registration guarantees the callback's ABI and lifetime.
        // The payload remains borrowed until the synchronous call returns.
        unsafe { (self.function)(payload.as_ptr(), self.data) };
    }
}

// SAFETY: out must be null or point to a writable, possibly uninitialized
// pointer slot. Write it without reading the caller's previous value.
unsafe fn boundary<T>(failure: T, out: Output, body: impl FnOnce() -> Result<T>) -> T {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if !out.is_null() {
            // SAFETY: The caller supplied a writable output slot.
            unsafe { out.write(null_mut()) };
        }
        body().map_err(|error| error.to_string())
    }));
    let message = match result {
        Ok(Ok(value)) => return value,
        Ok(Err(message)) => message,
        Err(_) => "internal TokenCat panic".to_owned(),
    };
    if !out.is_null() {
        let text = CString::new(message.replace('\0', "\\0")).unwrap_or_default();
        // SAFETY: The same slot receives sole ownership of the diagnostic.
        unsafe { out.write(text.into_raw()) };
    }
    failure
}

// SAFETY: ptr is null or borrows a live handle for the enclosing ABI call.
unsafe fn handle<'a>(ptr: *const TokenCatHandle) -> Result<&'a TokenCatHandle> {
    // SAFETY: No exclusive references are taken until shutdown.
    unsafe { ptr.as_ref() }.ok_or_else(|| "null TokenCat handle".into())
}

// SAFETY: A non-null input must be a C string valid for the enclosing call.
unsafe fn input<'a>(ptr: *const c_char) -> Result<&'a str> {
    if ptr.is_null() {
        return Err("null string argument".into());
    }
    // SAFETY: The caller guarantees termination and readability.
    Ok(unsafe { CStr::from_ptr(ptr) }.to_str()?)
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_string_free(ptr: *mut c_char) {
    // SAFETY: Non-null ptr must be the original, unmodified into_raw result
    // from this library, relinquished exactly once by the host.
    unsafe {
        boundary((), null_mut(), || {
            if !ptr.is_null() {
                drop(CString::from_raw(ptr));
            }
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) extern "C" fn tokencat_version() -> *const c_char {
    // SAFETY: No output slot. The pointer refers to static NUL-terminated data.
    unsafe {
        boundary(null(), null_mut(), || {
            Ok(concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_start(out_error: Output) -> *mut TokenCatHandle {
    // SAFETY: The optional output slot is writable for this call.
    unsafe {
        boundary(null_mut(), out_error, || {
            // The daemon's default selects ConfigSource::Standard and all collectors.
            let service = TokenCatHandle::start(RuntimeOptions::default())?;
            Ok(Box::into_raw(Box::new(service)))
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_shutdown(ptr: *mut TokenCatHandle) {
    // SAFETY: The host has finished all calls. Drain callbacks that could
    // still be reading the handle before reclaiming exclusive Box ownership.
    unsafe {
        boundary((), null_mut(), || {
            if let Some(service) = ptr.as_ref() {
                require_host_thread()?;
                service.subscribe(None);
                Box::from_raw(ptr).shutdown();
            }
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_snapshot_json(ptr: *const TokenCatHandle) -> *mut c_char {
    // SAFETY: Non-null ptr borrows a live handle throughout the read.
    unsafe {
        boundary(null_mut(), null_mut(), || {
            Ok(json(&handle(ptr)?.daemon.snapshot())?.into_raw())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_metrics_json(ptr: *const TokenCatHandle) -> *mut c_char {
    // SAFETY: Non-null ptr borrows a live handle throughout the read.
    unsafe {
        boundary(null_mut(), null_mut(), || {
            Ok(json(&handle(ptr)?.metrics.read())?.into_raw())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_set_snapshot_callback(
    ptr: *mut TokenCatHandle,
    cb: Option<SnapshotCallback>,
    user_data: *mut c_void,
) {
    // SAFETY: The host pins the callback and its context through unregistration.
    // Rust passes user_data through without dereferencing it.
    unsafe {
        boundary((), null_mut(), || {
            require_host_thread()?;
            handle(ptr)?.subscribe(cb.map(|function| Callback {
                function,
                data: user_data,
            }));
            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_config_json(ptr: *const TokenCatHandle) -> *mut c_char {
    // SAFETY: Non-null ptr borrows a live handle throughout the read.
    unsafe {
        boundary(null_mut(), null_mut(), || {
            let config = handle(ptr)?
                .config
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            Ok(json(&*config)?.into_raw())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_save_config_json(
    ptr: *mut TokenCatHandle,
    config_json: *const c_char,
    out_error: Output,
) -> i32 {
    // SAFETY: Non-null inputs are borrowed and the output slot is writable.
    unsafe {
        boundary(1, out_error, || {
            handle(ptr)?.save(input(config_json)?)?;
            Ok(0)
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_check_update_json(
    ptr: *const TokenCatHandle,
    out_error: Output,
) -> *mut c_char {
    // SAFETY: The handle stays live and the output slot writable through the check.
    unsafe {
        boundary(null_mut(), out_error, || {
            let service = handle(ptr)?;
            require_host_thread()?;
            let info = service
                .runtime
                .block_on(service.daemon.check_update_now())?;
            Ok(json(&info)?.into_raw())
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_apply_update(
    ptr: *const TokenCatHandle,
    target_exe_utf8: *const c_char,
    current_version_utf8: *const c_char,
    out_error: Output,
) -> i32 {
    // SAFETY: Non-null inputs are borrowed and the output slot is writable.
    unsafe {
        boundary(1, out_error, || {
            handle(ptr)?;
            updates::apply(input(target_exe_utf8)?, input(current_version_utf8)?)?;
            Ok(0)
        })
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_handle_startup_args(
    argc: i32,
    argv: *const *const c_char,
    target_exe_utf8: *const c_char,
) {
    // SAFETY: For a positive count, non-null argv addresses argc borrowed
    // string pointers. A missing target still permits waiting for the old PID.
    unsafe {
        boundary((), null_mut(), || {
            if argc <= 0 || argv.is_null() {
                return Ok(());
            }
            let args = std::slice::from_raw_parts(argv, argc as usize)
                .iter()
                .map(|&arg| input(arg))
                .collect::<Result<Vec<_>>>()?;
            updates::startup(&args, input(target_exe_utf8).ok())
        })
    }
}

// Exercise the actual getter and deallocator against a separate, offline hub.
fn round_trip() -> Result<()> {
    let service = TokenCatHandle::start(RuntimeOptions {
        config: ConfigSource::InMemory(Default::default()),
        collectors: CollectorSet::NONE,
        update_source: UpdateSource::Disabled,
        ..RuntimeOptions::default()
    })?;
    // SAFETY: The service lives through the synchronous getter. Parse to an
    // owned snapshot before freeing the returned string, including on error.
    let snapshot = unsafe {
        let raw = tokencat_snapshot_json(&service);
        let result = input(raw).and_then(|s| Ok(serde_json::from_str::<HubSnapshot>(s)?));
        tokencat_string_free(raw);
        result
    };
    service.shutdown();
    if snapshot?.app_version != APP_VERSION {
        return Err("FFI snapshot version mismatch".into());
    }
    Ok(())
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn tokencat_run_self_test(out_report: Output) -> i32 {
    // SAFETY: The optional report slot receives exactly one owned string on
    // either success or failure. The daemon test uses its own temporary config.
    unsafe {
        boundary(1, out_report, || {
            let mut report = runtime()?.block_on(tokencat_daemon::run_self_test())?;
            round_trip()?;
            report
                .checks
                .push("FFI snapshot JSON round-trip and free".into());
            if !out_report.is_null() {
                let text = format!("PASS\n{}", report.checks.join("\n"));
                out_report.write(CString::new(text)?.into_raw());
            }
            Ok(0)
        })
    }
}

#[cfg(test)]
#[test]
fn boundary_contains_panics_and_returns_owned_diagnostics() {
    let mut error = null_mut();
    // SAFETY: The test passes a writable output and frees it after the read.
    unsafe {
        let status = boundary(1, &mut error, || panic!("injected failure"));
        assert_eq!(status, 1);
        assert!(input(error).unwrap().contains("panic"));
        tokencat_string_free(error);
    }
}
