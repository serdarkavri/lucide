//! FFI surface for `lucide_core`.
//!
//! Phase 1 skeleton: `LucideNode::health_check()` and the JNI `nativePing()`
//! entry used by `com.lucide.bridge.NativeBridge`. No network or crypto code yet.

use std::ffi::{c_char, c_void, CString};

/// Minimal node handle. Real P2P state will be added in later phases.
#[derive(Debug, Default, Clone, Copy)]
pub struct LucideNode;

impl LucideNode {
    /// Creates a new node handle.
    pub fn new() -> Self {
        Self
    }

    /// Returns a static health string proving the core is loaded and callable.
    pub fn health_check(&self) -> String {
        "pong".to_string()
    }
}

/// Raw JNI environment pointer (`JNIEnv*`).
type JniEnvPtr = *mut *const *const c_void;
/// Raw JNI object reference (`jstring` / `jclass`).
type JObjectPtr = *mut c_void;

/// JNI table index of `NewStringUTF` in `JNINativeInterface`.
const JNI_NEW_STRING_UTF_INDEX: usize = 167;

/// JNI entry point for `com.lucide.bridge.NativeBridge.nativePing()`.
///
/// # Safety
/// Called only by the JVM with a valid `JNIEnv*` and class reference.
#[no_mangle]
pub extern "C" fn Java_com_lucide_bridge_NativeBridge_nativePing(
    env: JniEnvPtr,
    _class: JObjectPtr,
) -> JObjectPtr {
    if env.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: `env` is non-null and provided by the JVM; `table` is the
    // JNINativeInterface function table.
    let table = unsafe { *env };
    if table.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Index 167 (`NewStringUTF`) is within the JNI function table.
    let new_string_utf_ptr = unsafe { *table.add(JNI_NEW_STRING_UTF_INDEX) };
    if new_string_utf_ptr.is_null() {
        return std::ptr::null_mut();
    }
    let new_string_utf: unsafe extern "C" fn(JniEnvPtr, *const c_char) -> JObjectPtr =
        unsafe { std::mem::transmute(new_string_utf_ptr) };

    let message = LucideNode::new().health_check();
    let c_message = match CString::new(message) {
        Ok(value) => value,
        Err(_) => return std::ptr::null_mut(),
    };
    unsafe { new_string_utf(env, c_message.as_ptr()) }
}
