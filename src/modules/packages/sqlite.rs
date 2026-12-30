#![allow(unsafe_code)]
//! Quarantined libsqlite3 query helper for the packages module, porting
//! ffSettingsGetSQLite3Int's read-only immutable open and single int result.

use std::ffi::{CString, c_char, c_int, c_void};

type OpenV2Fn =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type PrepareV2Fn =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *const c_char) -> c_int;
type StepFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type DataCountFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type ColumnIntFn = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FinalizeFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type CloseFn = unsafe extern "C" fn(*mut c_void) -> c_int;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x1;
const SQLITE_OPEN_URI: c_int = 0x40;
const SQLITE_OPEN_NOMUTEX: c_int = 0x8000;

fn sym(handle: *mut c_void, name: &str) -> *mut c_void {
    match CString::new(name) {
        Ok(name) => unsafe { libc::dlsym(handle, name.as_ptr()) },
        Err(_) => std::ptr::null_mut(),
    }
}

fn fntype<T>(ptr: *mut c_void) -> Option<T> {
    if ptr.is_null() || std::mem::size_of::<T>() != std::mem::size_of::<*mut c_void>() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
}

/// ffSettingsGetSQLite3Int: returns 0 when the database/library/query fails.
pub(super) fn query_int(db_path: &str, query: &str) -> i64 {
    if !std::path::Path::new(db_path).is_file() {
        return 0;
    }
    let mut handle = std::ptr::null_mut();
    for name in ["libsqlite3.so.0", "libsqlite3.so", "libsqlite3.so.1"] {
        if let Ok(cname) = CString::new(name) {
            handle = unsafe { libc::dlopen(cname.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            if !handle.is_null() {
                break;
            }
        }
    }
    if handle.is_null() {
        return 0;
    }
    let result = (|| -> i64 {
        let Some(open_v2) = fntype::<OpenV2Fn>(sym(handle, "sqlite3_open_v2")) else { return 0 };
        let Some(prepare_v2) = fntype::<PrepareV2Fn>(sym(handle, "sqlite3_prepare_v2")) else { return 0 };
        let Some(step) = fntype::<StepFn>(sym(handle, "sqlite3_step")) else { return 0 };
        let Some(data_count) = fntype::<DataCountFn>(sym(handle, "sqlite3_data_count")) else { return 0 };
        let Some(column_int) = fntype::<ColumnIntFn>(sym(handle, "sqlite3_column_int")) else { return 0 };
        let Some(finalize) = fntype::<FinalizeFn>(sym(handle, "sqlite3_finalize")) else { return 0 };
        let Some(close) = fntype::<CloseFn>(sym(handle, "sqlite3_close")) else { return 0 };

        let uri = format!("file:{db_path}?immutable=1");
        let Ok(uri) = CString::new(uri) else { return 0 };
        let Ok(query) = CString::new(query) else { return 0 };
        let mut db: *mut c_void = std::ptr::null_mut();
        let flags = SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX | SQLITE_OPEN_URI;
        if unsafe { open_v2(uri.as_ptr(), &mut db, flags, std::ptr::null()) } != SQLITE_OK {
            if !db.is_null() {
                unsafe { close(db) };
            }
            return 0;
        }
        let mut stmt: *mut c_void = std::ptr::null_mut();
        if unsafe { prepare_v2(db, query.as_ptr(), query.as_bytes().len() as c_int, &mut stmt, std::ptr::null()) }
            != SQLITE_OK
        {
            if !stmt.is_null() {
                unsafe { finalize(stmt) };
            }
            unsafe { close(db) };
            return 0;
        }
        let value = if unsafe { step(stmt) } == SQLITE_ROW && unsafe { data_count(stmt) } >= 1 {
            i64::from(unsafe { column_int(stmt, 0) })
        } else {
            0
        };
        unsafe { finalize(stmt) };
        unsafe { close(db) };
        value
    })();
    unsafe { libc::dlclose(handle) };
    result
}
