//! FFI surface for `lucide_core`.
//!
//! UniFFI `LucideNode` (`start`, `account_id`, `health_check`) and the raw JNI
//! `nativePing()` entry used by `com.lucide.bridge.NativeBridge`.
//! Since Phase 3.1 `account_id()` is the real Ed25519 public key derived from
//! the BIP-39 mnemonic in `NodeConfig` (see `crate::identity`).

use std::ffi::{c_char, c_void, CString};
use std::sync::Arc;

/// Node configuration passed from Kotlin/Java via UniFFI.
#[derive(Debug, uniffi::Record)]
pub struct NodeConfig {
    /// Encrypted storage directory inside the app sandbox.
    pub data_dir: String,
    /// BIP-39 English recovery phrase (12/24 words) of the local identity.
    pub mnemonic: String,
    /// Optional self-hosted or community relay URLs.
    pub custom_relays: Vec<String>,
}

/// Errors returned by the core FFI surface.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CoreError {
    /// Configuration validation failed.
    #[error("invalid config: {0}")]
    InvalidConfig(String),
    /// The recovery phrase is not a valid BIP-39 mnemonic.
    #[error("invalid mnemonic: {0}")]
    InvalidMnemonic(String),
}

/// Minimal node handle. Real P2P state will be added in later phases.
#[derive(Debug, uniffi::Object)]
pub struct LucideNode {
    _config: NodeConfig,
    account_id: String,
}

fn ping_message() -> String {
    "pong".to_string()
}

#[uniffi::export]
impl LucideNode {
    /// Validates config, derives the Ed25519 identity from the mnemonic and
    /// creates a node handle.
    #[uniffi::constructor]
    pub fn start(config: NodeConfig) -> Result<Arc<Self>, CoreError> {
        if config.data_dir.trim().is_empty() {
            return Err(CoreError::InvalidConfig(
                "data_dir must not be empty".to_string(),
            ));
        }
        let identity = crate::identity::identity_from_mnemonic(config.mnemonic.clone())?;
        Ok(Arc::new(Self {
            _config: config,
            account_id: identity.account_id,
        }))
    }

    /// Returns the Ed25519-derived Lucide Account ID (64 lowercase hex chars).
    pub fn account_id(&self) -> String {
        self.account_id.clone()
    }

    /// Returns a static health string proving the core is loaded and callable.
    pub fn health_check(&self) -> String {
        ping_message()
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

    let message = ping_message();
    let c_message = match CString::new(message) {
        Ok(value) => value,
        Err(_) => return std::ptr::null_mut(),
    };
    unsafe { new_string_utf(env, c_message.as_ptr()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::generate_mnemonic;

    fn test_config(mnemonic: &str) -> NodeConfig {
        NodeConfig {
            data_dir: "/tmp/lucide".to_string(),
            mnemonic: mnemonic.to_string(),
            custom_relays: vec![],
        }
    }

    #[test]
    fn start_and_health_check() {
        let node = LucideNode::start(test_config(&generate_mnemonic())).expect("start");
        assert_eq!(node.health_check(), "pong");
    }

    #[test]
    fn account_id_is_deterministic_hex() {
        let mnemonic = generate_mnemonic();
        let a = LucideNode::start(test_config(&mnemonic)).expect("start a");
        let b = LucideNode::start(test_config(&mnemonic)).expect("start b");
        let other = generate_mnemonic();
        let c = LucideNode::start(test_config(&other)).expect("start c");

        assert_eq!(a.account_id(), b.account_id());
        assert_ne!(a.account_id(), c.account_id());
        assert_eq!(a.account_id().len(), 64);
        assert!(a.account_id().chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn rejects_empty_config() {
        let empty_dir = NodeConfig {
            data_dir: String::new(),
            ..test_config(&generate_mnemonic())
        };
        assert!(matches!(
            LucideNode::start(empty_dir),
            Err(CoreError::InvalidConfig(_))
        ));
    }

    #[test]
    fn rejects_invalid_mnemonic() {
        let config = test_config("not a real phrase");
        assert!(matches!(
            LucideNode::start(config),
            Err(CoreError::InvalidMnemonic(_))
        ));
    }
}
