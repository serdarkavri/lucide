//! FFI surface for `lucide_core`.
//!
//! Phase 1: UniFFI `LucideNode` (`start`, `account_id`, `health_check`) and the
//! raw JNI `nativePing()` entry used by `com.lucide.bridge.NativeBridge`.
//! Identity is a deterministic non-cryptographic stub until Phase 3 (BIP-39 +
//! Ed25519). No network or crypto code yet.

use std::ffi::{c_char, c_void, CString};
use std::sync::Arc;

/// Node configuration passed from Kotlin/Java via UniFFI.
#[derive(Debug, uniffi::Record)]
pub struct NodeConfig {
    /// Encrypted storage directory inside the app sandbox.
    pub data_dir: String,
    /// 32-byte database key hex string supplied by `HardwareKeyStore.java`.
    pub db_key_hex: String,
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

/// Temporary deterministic account id stub (64 lowercase hex chars).
///
/// Non-cryptographic FNV-1a expansion over `data_dir` + `db_key_hex`.
/// Replaced by BIP-39 + Ed25519 public key derivation in Phase 3.
fn derive_account_id_stub(data_dir: &str, db_key_hex: &str) -> String {
    const SEEDS: [u64; 4] = [
        0xcbf2_9ce4_8422_2325,
        0x9e37_79b9_7f4a_7c15,
        0xbf58_476d_1ce4_e5b9,
        0x94d0_49bb_1331_11eb,
    ];
    let mut out = String::with_capacity(64);
    for seed in SEEDS {
        let mut hash = seed;
        for byte in data_dir
            .as_bytes()
            .iter()
            .copied()
            .chain(std::iter::once(b':'))
            .chain(db_key_hex.as_bytes().iter().copied())
        {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        out.push_str(&format!("{hash:016x}"));
    }
    out
}

#[uniffi::export]
impl LucideNode {
    /// Validates config and creates a node handle.
    #[uniffi::constructor]
    pub fn start(config: NodeConfig) -> Result<Arc<Self>, CoreError> {
        if config.data_dir.trim().is_empty() {
            return Err(CoreError::InvalidConfig(
                "data_dir must not be empty".to_string(),
            ));
        }
        if config.db_key_hex.trim().is_empty() {
            return Err(CoreError::InvalidConfig(
                "db_key_hex must not be empty".to_string(),
            ));
        }
        let account_id = derive_account_id_stub(&config.data_dir, &config.db_key_hex);
        Ok(Arc::new(Self {
            _config: config,
            account_id,
        }))
    }

    /// Returns the temporary deterministic account id (Phase 3: Ed25519).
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

    fn test_config(data_dir: &str) -> NodeConfig {
        NodeConfig {
            data_dir: data_dir.to_string(),
            db_key_hex: "00".repeat(32),
            custom_relays: vec![],
        }
    }

    #[test]
    fn start_and_health_check() {
        let node = LucideNode::start(test_config("/tmp/lucide")).expect("start");
        assert_eq!(node.health_check(), "pong");
    }

    #[test]
    fn account_id_is_deterministic_hex() {
        let a = LucideNode::start(test_config("/tmp/lucide")).expect("start a");
        let b = LucideNode::start(test_config("/tmp/lucide")).expect("start b");
        let c = LucideNode::start(test_config("/tmp/other")).expect("start c");

        assert_eq!(a.account_id(), b.account_id());
        assert_ne!(a.account_id(), c.account_id());
        assert_eq!(a.account_id().len(), 64);
        assert!(a.account_id().chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    #[test]
    fn rejects_empty_config() {
        let empty_dir = test_config("");
        assert!(matches!(
            LucideNode::start(empty_dir),
            Err(CoreError::InvalidConfig(_))
        ));
        let mut empty_key = test_config("/tmp/lucide");
        empty_key.db_key_hex.clear();
        assert!(matches!(
            LucideNode::start(empty_key),
            Err(CoreError::InvalidConfig(_))
        ));
    }
}
