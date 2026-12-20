//! FFI surface for `lucide_core`.
//!
//! UniFFI `LucideNode` (`start`, `account_id`, `health_check`) and the raw JNI
//! `nativePing()` entry used by `com.lucide.bridge.NativeBridge`.
//! Since Phase 3.1 `account_id()` is the real Ed25519 public key derived from
//! the BIP-39 mnemonic in `NodeConfig` (see `crate::identity`).
//! Since Phase 4.1 `start` also binds the live `iroh` QUIC transport
//! (`crate::network`) whose `EndpointId` equals the Account ID, and exposes
//! `ChatEventListener`, `send_text`, `on_network_changed` and `shutdown`.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use std::ffi::{c_char, c_void, CString};
use std::sync::Arc;
use zeroize::Zeroizing;

use crate::e2ee::{E2eeManager, GroupE2eeInfo};
use crate::service_node::UsernameRecordInfo;
use crate::network::{
    core_runtime, parse_topic_invite, ChatEventListener, LucideTransport, TopicInvite,
    TransportMode, BLOB_TIMEOUT, LOOKUP_TIMEOUT, SEND_TIMEOUT,
};

/// ChaCha20-Poly1305 nonce length in bytes (96-bit random nonce).
const LOCAL_NONCE_LEN: usize = 12;
/// Poly1305 authentication tag length in bytes.
const LOCAL_TAG_LEN: usize = 16;

/// Node configuration passed from Kotlin/Java via UniFFI.
#[derive(Debug, uniffi::Record)]
pub struct NodeConfig {
    /// Encrypted storage directory inside the app sandbox.
    pub data_dir: String,
    /// BIP-39 English recovery phrase (12/24 words) of the local identity.
    pub mnemonic: String,
    /// IP privacy / speed transport mode (Phase 4.1).
    pub transport_mode: TransportMode,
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
    /// Local ChaCha20-Poly1305 encryption, decryption or RNG failure.
    #[error("crypto error: {0}")]
    Crypto(String),
    /// Live P2P transport failure (peer unreachable, invalid id, timeout...).
    #[error("network error: {0}")]
    Network(String),
}

/// Node handle with the live `iroh` QUIC transport (Phase 4.1).
#[derive(uniffi::Object)]
pub struct LucideNode {
    _config: NodeConfig,
    account_id: String,
    /// 32-byte local storage key derived from the recovery phrase, zeroized on drop.
    db_key: Zeroizing<[u8; 32]>,
    /// Live P2P transport: endpoint, listener and stream tasks.
    transport: Arc<LucideTransport>,
}

impl std::fmt::Debug for LucideNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LucideNode")
            .field("account_id", &self.account_id)
            .finish_non_exhaustive()
    }
}

/// Builds the ChaCha20-Poly1305 cipher from the local database key.
fn local_cipher(db_key: &[u8; 32]) -> ChaCha20Poly1305 {
    ChaCha20Poly1305::new_from_slice(&db_key[..]).expect("db_key is exactly 32 bytes")
}

fn ping_message() -> String {
    "pong".to_string()
}

#[uniffi::export]
impl LucideNode {
    /// Validates config, derives the Ed25519 identity from the mnemonic, binds
    /// the live `iroh` QUIC transport (`EndpointId` == Account ID) and creates
    /// a node handle. The mnemonic is wiped and not retained by the node.
    #[uniffi::constructor]
    pub fn start(mut config: NodeConfig) -> Result<Arc<Self>, CoreError> {
        if config.data_dir.trim().is_empty() {
            return Err(CoreError::InvalidConfig(
                "data_dir must not be empty".to_string(),
            ));
        }
        let mnemonic = Zeroizing::new(std::mem::take(&mut config.mnemonic));
        let identity = crate::identity::derive_identity_material(mnemonic.as_str())?;
        // Ed25519 signing seed doubles as the iroh secret key: iroh::EndpointId
        // is therefore identical to the Lucide Account ID.
        let e2ee = Arc::new(E2eeManager::new(Some(&config.data_dir), &identity)?);
        let signer = iroh::SecretKey::from_bytes(&identity.signing_seed);
        let transport = core_runtime().block_on(LucideTransport::bind(
            signer,
            e2ee,
            Some(std::path::PathBuf::from(&config.data_dir)),
            config.transport_mode,
            &config.custom_relays,
        ))?;
        debug_assert_eq!(transport.endpoint_id().to_string(), identity.account_id);
        Ok(Arc::new(Self {
            _config: config,
            account_id: identity.account_id,
            db_key: identity.db_key,
            transport,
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

    /// Attaches the live event listener. Events arrive on core worker threads;
    /// the Kotlin implementation must dispatch to the main dispatcher itself.
    pub fn attach_listener(&self, listener: Box<dyn ChatEventListener>) {
        self.transport.set_listener(listener);
    }

    /// Sets the local zero-server display name carried inside Ed25519-signed messages.
    pub fn set_display_name(&self, name: Option<String>) -> Result<(), CoreError> {
        self.transport.set_display_name(name)
    }

    /// Queries a peer's signed display name live over `/lucide/dm/1` when adding a contact.
    pub fn lookup_peer_name(&self, peer_id: String) -> Result<Option<String>, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(LOOKUP_TIMEOUT, transport.fetch_peer_profile(&peer_id)).await
            })
            .map_err(|_| CoreError::Network("peer lookup timed out".to_string()))?
    }

    /// Faz 4.2: Eş ile 60 haneli PQ-Hibrit (Ed25519 + X25519 + ML-KEM-768) SAS
    /// Güvenlik Numarasını döndürür. Eşin PQ anahtarı önbellekte yoksa canlı sorgular.
    pub fn safety_number(&self, peer_id: String) -> Result<String, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(LOOKUP_TIMEOUT, transport.safety_number(&peer_id)).await
            })
            .map_err(|_| CoreError::Network("safety number lookup timed out".to_string()))?
    }

    /// Faz 4.2: Eş için PQ-Hibrit E2EE oturum durumunu döndürür.
    pub fn e2ee_status(&self, peer_id: String) -> String {
        self.transport.e2ee_status(&peer_id)
    }

    /// Opens a live QUIC connection to `peer_id` (64 hex Account ID), sends the
    /// padded + Ed25519-signed text envelope and waits for `DeliveryAck`.
    /// Returns the 32-hex message id on success. If the peer is offline this
    /// fails with `CoreError::Network`; Kotlin keeps the message `QUEUED`.
    pub fn send_text(
        &self,
        peer_id: String,
        text: String,
        reply_to: Option<String>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let reply_to = match reply_to {
            None => None,
            Some(hex) => {
                let bytes = crate::identity::hex_decode::<16>(hex.trim()).ok_or_else(|| {
                    CoreError::Network(format!("invalid reply_to message id: {hex}"))
                })?;
                Some(bytes)
            }
        };
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.send_text(&peer_id, text, reply_to, ttl_sec),
                )
                .await
            })
            .map_err(|_| CoreError::Network("send timed out; peer may be offline".to_string()))?
    }

    /// Faz 5.2b: Dosyayı ChaCha20-Poly1305 ile şifreler, BLAKE3 özetini yerel blob deposuna
    /// kaydeder, anahtar/özeti PQ-Hibrit DM içinden gönderir ve alıcının `/lucide/blobs/1`
    /// üzerinden indirip `DeliveryAck` dönmesini bekler.
    #[allow(clippy::too_many_arguments)]
    pub fn send_blob(
        &self,
        peer_id: String,
        file_path: String,
        file_name: String,
        mime: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<String>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let reply_to = match reply_to {
            None => None,
            Some(hex) => {
                let bytes = crate::identity::hex_decode::<16>(hex.trim()).ok_or_else(|| {
                    CoreError::Network(format!("invalid reply_to message id: {hex}"))
                })?;
                Some(bytes)
            }
        };
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    BLOB_TIMEOUT,
                    transport.send_blob(
                        &peer_id,
                        &file_path,
                        file_name,
                        mime,
                        duration_ms,
                        waveform,
                        caption,
                        reply_to,
                        ttl_sec,
                    ),
                )
                .await
            })
            .map_err(|_| CoreError::Network("media transfer timed out; peer may be offline".to_string()))?
    }

    /// Sends a real P2P read receipt for `msg_id` (32 hex) to `peer_id` (64 hex).
    pub fn send_read_receipt(&self, peer_id: String, msg_id: String) -> Result<(), CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.send_read_receipt(&peer_id, &msg_id),
                )
                .await
            })
            .map_err(|_| CoreError::Network("read receipt timed out".to_string()))?
    }

    /// Notifies iroh of a potential network change (Wi-Fi <-> mobile switch).
    pub fn on_network_changed(&self) {
        core_runtime().block_on(self.transport.network_change());
    }

    /// Faz 5.1: Yeni Grup/Kanal topic'i oluşturur ve paylaşılabilir davet
    /// kodunu döndürür. Oluşturan otomatik owner olur.
    pub fn create_topic(&self, name: String, is_channel: bool) -> Result<TopicInvite, CoreError> {
        core_runtime().block_on(self.transport.create_topic(name, is_channel))
    }

    /// Faz 5.1: `lucide-topic://...` davet kodunu doğrular ve çözümler.
    /// Ağ erişimi gerektirmez; yalnızca kod içeriğini doğrular.
    pub fn parse_topic_invite(&self, code: String) -> Result<TopicInvite, CoreError> {
        parse_topic_invite(&code)
    }

    /// Faz 5.1: Davet kodundan çözümlenen topic'e katılır (idempotent).
    /// `bootstrap_peers` en azından owner'ın Account ID'sini içermelidir.
    pub fn join_topic(
        &self,
        topic_id: String,
        bootstrap_peers: Vec<String>,
        owner_id: String,
        is_channel: bool,
    ) -> Result<(), CoreError> {
        core_runtime().block_on(
            self.transport
                .join_topic(&topic_id, bootstrap_peers, &owner_id, is_channel),
        )
    }

    /// Faz 5.1: Topic'e imzalı/doldurulmuş metin yayını gönderir. Kanallarda
    /// yalnızca owner yayın yapabilir. Başarıda 32 hex `msg_id` döner.
    pub fn send_topic_text(
        &self,
        topic_id: String,
        text: String,
        reply_to: Option<String>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let reply_to = match reply_to {
            None => None,
            Some(hex) => {
                let bytes = crate::identity::hex_decode::<16>(hex.trim()).ok_or_else(|| {
                    CoreError::Network(format!("invalid reply_to message id: {hex}"))
                })?;
                Some(bytes)
            }
        };
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.send_topic_text(&topic_id, text, reply_to, ttl_sec),
                )
                .await
            })
            .map_err(|_| CoreError::Network("topic broadcast timed out".to_string()))?
    }

    /// Faz 5.2c: Grup için Gönderici Anahtarını (Sender Key) yeniler ve bilinen eşlere dağıtır.
    pub fn rotate_group_key(&self, topic_id: String) -> Result<u32, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(SEND_TIMEOUT, transport.rotate_group_key(&topic_id)).await
            })
            .map_err(|_| CoreError::Network("group key rotation timed out".to_string()))?
    }

    /// Faz 5.2c: Belirli bir grup için yerel Sender Key dönemi ve eş anahtar sayısını döndürür.
    pub fn group_e2ee_info(&self, topic_id: String) -> Result<GroupE2eeInfo, CoreError> {
        self.transport.group_e2ee_info(&topic_id)
    }

    /// Faz 6.1: Topluluk `lucide-node` servis düğümlerini yapılandırır.
    pub fn set_service_nodes(&self, nodes: Vec<String>) -> Result<(), CoreError> {
        self.transport.set_service_nodes(nodes)
    }

    /// Faz 6.1: Benzersiz `@kullanıcıadı` kaydını PoW + Ed25519 ile tescil eder.
    pub fn register_username(&self, name: String) -> Result<UsernameRecordInfo, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(SEND_TIMEOUT, transport.register_username(name)).await
            })
            .map_err(|_| CoreError::Network("username registration timed out".to_string()))?
    }

    /// Faz 6.1: `@kullanıcıadı` kaydını topluluk servis düğümlerinden sorgular ve yerel doğrular.
    pub fn resolve_username(&self, name: String) -> Result<Option<UsernameRecordInfo>, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(LOOKUP_TIMEOUT, transport.resolve_username(name)).await
            })
            .map_err(|_| CoreError::Network("username resolution timed out".to_string()))?
    }

    /// Faz 6.1: Çevrimdışı şifreli posta kutusundaki bekleyen mesajları çeker ve çözer.
    pub fn sync_mailbox(&self) -> Result<u32, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(SEND_TIMEOUT, transport.sync_mailbox()).await
            })
            .map_err(|_| CoreError::Network("mailbox sync timed out".to_string()))?
    }

    /// Faz 7.1: 1-1 DM veya E2EE gruba şifreli emoji tepkisi gönderir/kaldırır.
    pub fn send_reaction(
        &self,
        target_id: String,
        is_topic: bool,
        target_msg_id: String,
        emoji: String,
        remove: bool,
    ) -> Result<(), CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.send_reaction(&target_id, is_topic, &target_msg_id, emoji, remove),
                )
                .await
            })
            .map_err(|_| CoreError::Network("reaction send timed out".to_string()))?
    }

    /// Faz 7.1: Gönderenin kendi mesajını 1-1 DM veya E2EE grupta şifreli düzenler.
    pub fn edit_message(
        &self,
        target_id: String,
        is_topic: bool,
        target_msg_id: String,
        new_body: String,
    ) -> Result<(), CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.edit_message(&target_id, is_topic, &target_msg_id, new_body),
                )
                .await
            })
            .map_err(|_| CoreError::Network("message edit timed out".to_string()))?
    }

    /// Faz 7.1: Gönderenin kendi mesajını 1-1 DM veya E2EE grupta herkesten siler.
    pub fn delete_message_for_everyone(
        &self,
        target_id: String,
        is_topic: bool,
        target_msg_id: String,
    ) -> Result<(), CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    SEND_TIMEOUT,
                    transport.delete_message_for_everyone(&target_id, is_topic, &target_msg_id),
                )
                .await
            })
            .map_err(|_| CoreError::Network("message delete timed out".to_string()))?
    }

    /// Faz 7.2: 1-1 sohbette şifreli canlı "yazıyor…" durumu gönderir.
    pub fn send_typing(&self, peer_id: String, active: bool) -> Result<(), CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    transport.send_typing(&peer_id, active),
                )
                .await
            })
            .map_err(|_| CoreError::Network("typing send timed out".to_string()))?
    }

    /// Faz 7.2: 1-1 eşin canlı çevrimiçi durumunu yoklar.
    pub fn probe_peer_presence(&self, peer_id: String) -> Result<bool, CoreError> {
        let transport = self.transport.clone();
        core_runtime()
            .block_on(async move {
                tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    transport.probe_peer_presence(&peer_id),
                )
                .await
            })
            .map_err(|_| CoreError::Network("presence probe timed out".to_string()))?
    }

    /// Gracefully closes the QUIC endpoint and stops all transport tasks.
    pub fn shutdown(&self) {
        core_runtime().block_on(self.transport.shutdown());
    }

    /// Human-readable transport status for the settings screen.
    pub fn p2p_status(&self) -> String {
        self.transport.status()
    }

    /// Active transport mode.
    pub fn transport_mode(&self) -> TransportMode {
        self.transport.mode()
    }

    /// Encrypts local app state with `db_key` using ChaCha20-Poly1305.
    ///
    /// Output layout: 12-byte random nonce || ciphertext || 16-byte Poly1305 tag.
    pub fn encrypt_local_data(&self, plaintext: Vec<u8>) -> Result<Vec<u8>, CoreError> {
        let plaintext = Zeroizing::new(plaintext);
        let mut nonce_bytes = [0u8; LOCAL_NONCE_LEN];
        getrandom::fill(&mut nonce_bytes)
            .map_err(|error| CoreError::Crypto(format!("nonce generation failed: {error}")))?;
        let nonce = Nonce::from(nonce_bytes);
        let cipher = local_cipher(&self.db_key);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_slice())
            .map_err(|error| CoreError::Crypto(format!("local encryption failed: {error}")))?;
        let mut sealed = Vec::with_capacity(LOCAL_NONCE_LEN + ciphertext.len());
        sealed.extend_from_slice(&nonce_bytes);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    /// Decrypts data produced by `encrypt_local_data`.
    /// Rejects truncated, tampered or wrong-key input with `CoreError::Crypto`.
    pub fn decrypt_local_data(&self, ciphertext: Vec<u8>) -> Result<Vec<u8>, CoreError> {
        if ciphertext.len() < LOCAL_NONCE_LEN + LOCAL_TAG_LEN {
            return Err(CoreError::Crypto("ciphertext is too short".to_string()));
        }
        let (nonce_bytes, body) = ciphertext.split_at(LOCAL_NONCE_LEN);
        let mut nonce_array = [0u8; LOCAL_NONCE_LEN];
        nonce_array.copy_from_slice(nonce_bytes);
        let nonce = Nonce::from(nonce_array);
        let cipher = local_cipher(&self.db_key);
        cipher
            .decrypt(&nonce, body)
            .map_err(|_| CoreError::Crypto("authentication failed".to_string()))
    }
}

impl Drop for LucideNode {
    fn drop(&mut self) {
        // UniFFI's `close()` (Kotlin) lands here; ensure the endpoint is
        // always closed even if the app never called `shutdown()`.
        let _ = core_runtime().block_on(self.transport.shutdown());
    }
}

/// Raw JNI environment pointer (`JNIEnv*`).
type JniEnvPtr = *mut *const *const c_void;
/// Raw JNI object reference (`jstring` / `jclass`).
type JObjectPtr = *mut c_void;

/// Android: `System.loadLibrary` sırasında JVM tarafından çağrılır.
///
/// `iroh::dns::install_android_jni_context` ile JVM ve uygulama bağlamını
/// kaydeder; iroh böylece sistem DNS adlarını (ConnectivityManager) JNI
/// üzerinden okuyabilir. Bu çağrı olmadan Android'de `ndk-context` paniğe
/// gider ve relay/DNS bağlantısı kurulamaz (bkz. `network.rs`).
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn JNI_OnLoad(
    vm: *mut c_void,
    reserved: *mut c_void,
) -> std::os::raw::c_int {
    // SAFETY: `vm` ve `reserved` JVM tarafından sağlanır ve süreç ömrünce geçerlidir.
    unsafe { iroh::dns::install_android_jni_context(vm, reserved) };
    // JNI_VERSION_1_6 (0x00010006)
    0x0001_0006
}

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
            transport_mode: TransportMode::DirectP2p,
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

    #[test]
    fn start_wipes_and_does_not_retain_mnemonic() {
        let mnemonic = generate_mnemonic();
        let node = LucideNode::start(test_config(&mnemonic)).expect("start");
        assert!(node._config.mnemonic.is_empty());
    }

    #[test]
    fn encrypt_decrypt_roundtrip_uses_random_nonce() {
        let node = LucideNode::start(test_config(&generate_mnemonic())).expect("start");
        let plaintext = br#"{"chats":[],"messages":["merhaba lucide"]}"#.to_vec();
        let first = node.encrypt_local_data(plaintext.clone()).expect("encrypt");
        let second = node.encrypt_local_data(plaintext.clone()).expect("encrypt again");

        assert_eq!(first.len(), LOCAL_NONCE_LEN + plaintext.len() + LOCAL_TAG_LEN);
        assert_ne!(first, second);
        assert_ne!(&first[..LOCAL_NONCE_LEN], &second[..LOCAL_NONCE_LEN]);
        assert_ne!(&first[LOCAL_NONCE_LEN..LOCAL_NONCE_LEN + plaintext.len()], plaintext.as_slice());

        let decrypted = node.decrypt_local_data(first).expect("decrypt");
        assert_eq!(decrypted, plaintext);

        let empty = node.encrypt_local_data(Vec::new()).expect("encrypt empty");
        assert_eq!(empty.len(), LOCAL_NONCE_LEN + LOCAL_TAG_LEN);
        assert_eq!(node.decrypt_local_data(empty).expect("decrypt empty"), Vec::<u8>::new());
    }

    #[test]
    fn decrypt_rejects_tampered_and_truncated_ciphertext() {
        let node = LucideNode::start(test_config(&generate_mnemonic())).expect("start");
        let sealed = node
            .encrypt_local_data(b"secret local state".to_vec())
            .expect("encrypt");

        let mut tampered_tag = sealed.clone();
        let last = tampered_tag.len() - 1;
        tampered_tag[last] ^= 0x01;
        assert!(matches!(
            node.decrypt_local_data(tampered_tag),
            Err(CoreError::Crypto(_))
        ));

        let mut tampered_nonce = sealed.clone();
        tampered_nonce[0] ^= 0x01;
        assert!(matches!(
            node.decrypt_local_data(tampered_nonce),
            Err(CoreError::Crypto(_))
        ));

        let mut tampered_body = sealed.clone();
        tampered_body[LOCAL_NONCE_LEN] ^= 0x80;
        assert!(matches!(
            node.decrypt_local_data(tampered_body),
            Err(CoreError::Crypto(_))
        ));

        assert!(matches!(
            node.decrypt_local_data(Vec::new()),
            Err(CoreError::Crypto(_))
        ));
        assert!(matches!(
            node.decrypt_local_data(sealed[..LOCAL_NONCE_LEN + LOCAL_TAG_LEN - 1].to_vec()),
            Err(CoreError::Crypto(_))
        ));
    }

    #[test]
    fn decrypt_with_wrong_identity_key_fails() {
        let alice = LucideNode::start(test_config(&generate_mnemonic())).expect("alice");
        let bob = LucideNode::start(test_config(&generate_mnemonic())).expect("bob");
        let sealed = alice
            .encrypt_local_data(b"alice local state".to_vec())
            .expect("encrypt");
        assert!(matches!(
            bob.decrypt_local_data(sealed),
            Err(CoreError::Crypto(_))
        ));
    }

    #[test]
    fn same_mnemonic_nodes_share_local_key() {
        let mnemonic = generate_mnemonic();
        let first = LucideNode::start(test_config(&mnemonic)).expect("first");
        let second = LucideNode::start(test_config(&mnemonic)).expect("second");
        let sealed = first
            .encrypt_local_data(b"shared key state".to_vec())
            .expect("encrypt");
        assert_eq!(
            second.decrypt_local_data(sealed).expect("decrypt"),
            b"shared key state".to_vec()
        );
    }
}
