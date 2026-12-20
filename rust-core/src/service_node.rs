//! Faz 6.1: Merkeziyetsiz Topluluk Servis Düğümü (`lucide-node`) protokolleri.
//!
//! Sıfır merkezi otorite, sıfır telefon numarası, sıfır gaz ücreti:
//! - `/lucide/names/1`: Ed25519 imzalı + BLAKE3 Proof-of-Work korumalı benzersiz
//!   `@kullanıcıadı` kayıt defteri. Bir kullanıcı adını kaydeden `owner_id` (Account ID)
//!   uygulamayı silse dahi 1 yıllık yenilenebilir kira süresince başka hiç kimse o adı
//!   alamaz; 12 kelimeyle geri dönen sahip kendi anahtarıyla yönetmeye devam eder.
//! - `/lucide/mailbox/1`: Sıfır-bilgi (zero-knowledge) çevrimdışı şifreli posta kutusu.
//!   Servis düğümü yalnızca opak şifreli zarfları geçici olarak saklar (`TTL`, varsayılan
//!   14 gün); alıcı çevrimiçi olduğunda zaman damgalı Ed25519 imzalı `Fetch` isteğiyle
//!   mesajlarını çekip kendi cihazında çözer.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use iroh::endpoint::presets;
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, PublicKey, SecretKey, Signature};
use serde::{Deserialize, Serialize};

use crate::ffi::CoreError;
use crate::identity::hex_encode;

/// Merkeziyetsiz benzersiz `@kullanıcıadı` kayıt defteri ALPN'i.
pub const NAMES_ALPN: &[u8] = b"/lucide/names/1";
/// Sıfır-bilgi çevrimdışı şifreli posta kutusu ALPN'i.
pub const MAILBOX_ALPN: &[u8] = b"/lucide/mailbox/1";

/// Anti-squatting BLAKE3 Proof-of-Work zorluğu (16 bit ≈ 65.536 özet; telefonda hızlı, botlara pahalı).
pub const NAME_POW_DIFFICULTY_BITS: u32 = 16;
/// Kullanıcı adı kira süresi (365 gün; yalnızca sahip Ed25519 imzasıyla ücretsiz yenileyebilir).
pub const NAME_LEASE_MS: u64 = 365 * 24 * 60 * 60 * 1000;
/// Çevrimdışı şifreli posta kutusu varsayılan saklama süresi (14 gün).
pub const MAILBOX_DEFAULT_TTL_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// Tek bir `Account ID` için posta kutusunda tutulabilecek azami opak zarf sayısı.
pub const MAX_MAILBOX_PER_RECIPIENT: usize = 256;
/// Tek bir posta kutusu veya isim RPC isteğinin azami bayt boyutu.
pub const MAX_SERVICE_RPC_BYTES: usize = 128 * 1024;
/// Tek bir şifreli posta kutusu zarfının azami boyutu (64 KiB).
pub const MAX_MAILBOX_FRAME_BYTES: usize = 64 * 1024;
/// `Fetch` isteği için zaman damgası kayma toleransı (5 dakika, replay koruması).
pub const FETCH_SKEW_MS: u64 = 5 * 60 * 1000;

/// UniFFI üzerinden Android'e dönen doğrulanmış `@kullanıcıadı` kaydı.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UsernameRecordInfo {
    /// Normalize edilmiş benzersiz ad (`@` olmadan, küçük harf).
    pub name: String,
    /// Sahibin 64 hex karakterlik Ed25519 Account ID'si.
    pub owner_id: String,
    /// Kaydın geçerlilik bitiş zamanı (Unix ms).
    pub expires_at_ms: u64,
}

/// Ed25519 imzalı ve BLAKE3 Proof-of-Work doğrulamalı benzersiz `@kullanıcıadı` kaydı.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameRecord {
    pub name: String,
    pub owner_id: [u8; 32],
    pub seq: u64,
    pub registered_at_ms: u64,
    pub expires_at_ms: u64,
    pub pow_nonce: u64,
    pub signature: Vec<u8>,
}

impl NameRecord {
    /// İmza kapsamına giren kanonik bayt dizisi.
    pub fn signing_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64 + self.name.len());
        out.extend_from_slice(b"lucide/v1/name-record");
        out.extend_from_slice(&(self.name.len() as u16).to_le_bytes());
        out.extend_from_slice(self.name.as_bytes());
        out.extend_from_slice(&self.owner_id);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.registered_at_ms.to_le_bytes());
        out.extend_from_slice(&self.expires_at_ms.to_le_bytes());
        out.extend_from_slice(&self.pow_nonce.to_le_bytes());
        out
    }

    /// Yeni benzersiz `@kullanıcıadı` kaydını BLAKE3 PoW ile üretip Ed25519 ile imzalar.
    pub fn mint(
        signer: &SecretKey,
        raw_name: &str,
        seq: u64,
        now_ms: u64,
    ) -> Result<Self, CoreError> {
        let name = normalize_username(raw_name)?;
        let owner_id = *signer.public().as_bytes();
        let pow_nonce = mine_name_pow(&name, &owner_id, seq, NAME_POW_DIFFICULTY_BITS);
        let mut record = Self {
            name,
            owner_id,
            seq,
            registered_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(NAME_LEASE_MS),
            pow_nonce,
            signature: Vec::new(),
        };
        let msg = record.signing_bytes();
        record.signature = signer.sign(&msg).to_bytes().to_vec();
        Ok(record)
    }

    /// Kaydın biçimini, kira süresini, BLAKE3 PoW'unu ve Ed25519 imzasını yerel doğrular.
    /// İstemci hiçbir servis düğümüne körü körüne güvenmez; her cevabı bu metodla doğrular.
    pub fn verify(&self, now_ms: u64) -> Result<(), CoreError> {
        let normalized = normalize_username(&self.name)?;
        if normalized != self.name {
            return Err(CoreError::InvalidConfig(
                "username is not normalized".to_string(),
            ));
        }
        if self.expires_at_ms <= self.registered_at_ms
            || self.expires_at_ms > self.registered_at_ms.saturating_add(NAME_LEASE_MS + 60_000)
        {
            return Err(CoreError::InvalidConfig(
                "invalid username lease window".to_string(),
            ));
        }
        if self.expires_at_ms <= now_ms {
            return Err(CoreError::Network("username lease expired".to_string()));
        }
        let pow_hash = name_pow_hash(&self.name, &self.owner_id, self.seq, self.pow_nonce);
        if leading_zero_bits(&pow_hash) < NAME_POW_DIFFICULTY_BITS {
            return Err(CoreError::Crypto(
                "insufficient proof-of-work for username".to_string(),
            ));
        }
        let sig_arr: &[u8; 64] = self
            .signature
            .as_slice()
            .try_into()
            .map_err(|_| CoreError::Crypto("invalid username signature length".to_string()))?;
        let sig = Signature::from_bytes(sig_arr);
        let owner = PublicKey::from_bytes(&self.owner_id)
            .map_err(|_| CoreError::Crypto("invalid username owner key".to_string()))?;
        owner
            .verify(&self.signing_bytes(), &sig)
            .map_err(|_| CoreError::Crypto("invalid username signature".to_string()))
    }

    /// Android/UniFFI bilgi kaydına dönüştürür.
    pub fn to_info(&self) -> UsernameRecordInfo {
        UsernameRecordInfo {
            name: self.name.clone(),
            owner_id: hex_encode(&self.owner_id),
            expires_at_ms: self.expires_at_ms,
        }
    }
}

/// Kullanıcı adını doğrular ve normalize eder (`3..=24`, `[a-z0-9_]`, harfle başlar).
pub fn normalize_username(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().trim_start_matches('@').to_ascii_lowercase();
    if trimmed.len() < 3 || trimmed.len() > 24 {
        return Err(CoreError::InvalidConfig(
            "Kullanıcı adı 3 ile 24 karakter arasında olmalıdır".to_string(),
        ));
    }
    let bytes = trimmed.as_bytes();
    if !bytes[0].is_ascii_lowercase() {
        return Err(CoreError::InvalidConfig(
            "Kullanıcı adı bir harf (a-z) ile başlamalıdır".to_string(),
        ));
    }
    if trimmed.contains("__") {
        return Err(CoreError::InvalidConfig(
            "Kullanıcı adında art arda iki alt çizgi kullanılamaz".to_string(),
        ));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    {
        return Err(CoreError::InvalidConfig(
            "Kullanıcı adı yalnızca a-z, 0-9 ve _ içerebilir".to_string(),
        ));
    }
    Ok(trimmed)
}

fn name_pow_hash(name: &str, owner_id: &[u8; 32], seq: u64, nonce: u64) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"lucide/v1/name-pow");
    hasher.update(name.as_bytes());
    hasher.update(owner_id);
    hasher.update(&seq.to_le_bytes());
    hasher.update(&nonce.to_le_bytes());
    *hasher.finalize().as_bytes()
}

fn leading_zero_bits(hash: &[u8; 32]) -> u32 {
    let mut total = 0u32;
    for byte in hash {
        let lz = byte.leading_zeros();
        total += lz;
        if lz < 8 {
            break;
        }
    }
    total
}

fn mine_name_pow(name: &str, owner_id: &[u8; 32], seq: u64, difficulty_bits: u32) -> u64 {
    let mut nonce = 0u64;
    loop {
        let hash = name_pow_hash(name, owner_id, seq, nonce);
        if leading_zero_bits(&hash) >= difficulty_bits {
            return nonce;
        }
        nonce = nonce.wrapping_add(1);
    }
}

/// `/lucide/names/1` RPC istekleri.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NameRpcRequest {
    Register(NameRecord),
    Resolve { name: String },
}

/// `/lucide/names/1` RPC yanıtları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NameRpcResponse {
    Registered(NameRecord),
    AlreadyTaken {
        owner_id: [u8; 32],
        expires_at_ms: u64,
    },
    Resolved(Option<NameRecord>),
    Error(String),
}

/// `/lucide/mailbox/1` RPC istekleri.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MailboxRpcRequest {
    /// Opak şifreli `EnvelopeV1` çerçevesini alıcının posta kutusuna bırakır.
    Deposit {
        recipient_id: [u8; 32],
        msg_id: [u8; 16],
        ttl_ms: u64,
        frame: Vec<u8>,
    },
    /// Alıcının kendi Ed25519 anahtarıyla imzaladığı bekleyen mesaj çekme isteği.
    Fetch {
        recipient_id: [u8; 32],
        timestamp_ms: u64,
        signature: Vec<u8>,
    },
}

/// `/lucide/mailbox/1` RPC yanıtları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MailboxRpcResponse {
    Stored,
    Messages(Vec<Vec<u8>>),
    Error(String),
}

/// `MailboxRpcRequest::Fetch` için kanonik imza baytları.
pub fn mailbox_fetch_signing_bytes(recipient_id: &[u8; 32], timestamp_ms: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(b"lucide/v1/mailbox-fetch");
    out.extend_from_slice(recipient_id);
    out.extend_from_slice(&timestamp_ms.to_le_bytes());
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredMailboxItem {
    msg_id: [u8; 16],
    expires_at_ms: u64,
    frame: Vec<u8>,
}

#[derive(Default, Serialize, Deserialize)]
struct ServiceStoreData {
    names: HashMap<String, NameRecord>,
    mailbox: HashMap<[u8; 32], VecDeque<StoredMailboxItem>>,
}

struct ServiceStore {
    path: Option<PathBuf>,
    data: Mutex<ServiceStoreData>,
}

impl ServiceStore {
    fn open(data_dir: Option<PathBuf>) -> Self {
        let path = data_dir.map(|dir| dir.join("lucide_service_store.bin"));
        let initial = path
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|bytes| postcard::from_bytes::<ServiceStoreData>(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            data: Mutex::new(initial),
        }
    }

    fn persist_locked(&self, data: &ServiceStoreData) {
        let Some(path) = &self.path else {
            return;
        };
        let Ok(bytes) = postcard::to_allocvec(data) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("bin.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }

    fn handle_name_request(&self, req: NameRpcRequest) -> NameRpcResponse {
        let now = now_ms();
        match req {
            NameRpcRequest::Resolve { name } => {
                let Ok(normalized) = normalize_username(&name) else {
                    return NameRpcResponse::Resolved(None);
                };
                let guard = self.data.lock().expect("service store lock poisoned");
                let found = guard
                    .names
                    .get(&normalized)
                    .filter(|rec| rec.expires_at_ms > now)
                    .cloned();
                NameRpcResponse::Resolved(found)
            }
            NameRpcRequest::Register(incoming) => {
                if let Err(err) = incoming.verify(now) {
                    return NameRpcResponse::Error(err.to_string());
                }
                let mut guard = self.data.lock().expect("service store lock poisoned");
                if let Some(existing) = guard.names.get(&incoming.name) {
                    if existing.expires_at_ms > now {
                        if existing.owner_id != incoming.owner_id {
                            return NameRpcResponse::AlreadyTaken {
                                owner_id: existing.owner_id,
                                expires_at_ms: existing.expires_at_ms,
                            };
                        }
                        if incoming.seq <= existing.seq {
                            return NameRpcResponse::Error(
                                "sequence number must be strictly greater than existing record"
                                    .to_string(),
                            );
                        }
                    }
                }
                guard.names.insert(incoming.name.clone(), incoming.clone());
                self.persist_locked(&guard);
                NameRpcResponse::Registered(incoming)
            }
        }
    }

    fn handle_mailbox_request(&self, req: MailboxRpcRequest) -> MailboxRpcResponse {
        let now = now_ms();
        match req {
            MailboxRpcRequest::Deposit {
                recipient_id,
                msg_id,
                ttl_ms,
                frame,
            } => {
                if frame.is_empty() || frame.len() > MAX_MAILBOX_FRAME_BYTES {
                    return MailboxRpcResponse::Error("invalid mailbox frame size".to_string());
                }
                let bounded_ttl = if ttl_ms == 0 {
                    MAILBOX_DEFAULT_TTL_MS
                } else {
                    ttl_ms.min(MAILBOX_DEFAULT_TTL_MS)
                };
                let expires_at_ms = now.saturating_add(bounded_ttl);
                let mut guard = self.data.lock().expect("service store lock poisoned");
                let queue = guard.mailbox.entry(recipient_id).or_default();
                queue.retain(|item| item.expires_at_ms > now);
                if queue.iter().any(|item| item.msg_id == msg_id) {
                    return MailboxRpcResponse::Stored;
                }
                if queue.len() >= MAX_MAILBOX_PER_RECIPIENT {
                    queue.pop_front();
                }
                queue.push_back(StoredMailboxItem {
                    msg_id,
                    expires_at_ms,
                    frame,
                });
                self.persist_locked(&guard);
                MailboxRpcResponse::Stored
            }
            MailboxRpcRequest::Fetch {
                recipient_id,
                timestamp_ms,
                signature,
            } => {
                if now.abs_diff(timestamp_ms) > FETCH_SKEW_MS {
                    return MailboxRpcResponse::Error("fetch timestamp out of window".to_string());
                }
                let Ok(sig_arr): Result<&[u8; 64], _> = signature.as_slice().try_into() else {
                    return MailboxRpcResponse::Error("invalid fetch signature length".to_string());
                };
                let Ok(pk) = PublicKey::from_bytes(&recipient_id) else {
                    return MailboxRpcResponse::Error("invalid recipient id".to_string());
                };
                let msg = mailbox_fetch_signing_bytes(&recipient_id, timestamp_ms);
                if pk.verify(&msg, &Signature::from_bytes(sig_arr)).is_err() {
                    return MailboxRpcResponse::Error("invalid fetch signature".to_string());
                }
                let mut guard = self.data.lock().expect("service store lock poisoned");
                let mut out = Vec::new();
                if let Some(mut queue) = guard.mailbox.remove(&recipient_id) {
                    while let Some(item) = queue.pop_front() {
                        if item.expires_at_ms > now {
                            out.push(item.frame);
                        }
                    }
                    self.persist_locked(&guard);
                }
                MailboxRpcResponse::Messages(out)
            }
        }
    }
}

#[derive(Clone)]
struct NamesProtocolHandler(Arc<ServiceStore>);

impl std::fmt::Debug for NamesProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NamesProtocolHandler")
    }
}

impl ProtocolHandler for NamesProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let store = self.0.clone();
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let st = store.clone();
            tokio::spawn(async move {
                let Ok(raw) = recv.read_to_end(MAX_SERVICE_RPC_BYTES).await else {
                    return;
                };
                let response = match postcard::from_bytes::<NameRpcRequest>(&raw) {
                    Ok(req) => st.handle_name_request(req),
                    Err(_) => NameRpcResponse::Error("invalid name rpc request".to_string()),
                };
                if let Ok(bytes) = postcard::to_allocvec(&response) {
                    let _ = send.write_all(&bytes).await;
                    let _ = send.finish();
                }
            });
        }
        Ok(())
    }
}

#[derive(Clone)]
struct MailboxProtocolHandler(Arc<ServiceStore>);

impl std::fmt::Debug for MailboxProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MailboxProtocolHandler")
    }
}

impl ProtocolHandler for MailboxProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let store = self.0.clone();
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let st = store.clone();
            tokio::spawn(async move {
                let Ok(raw) = recv.read_to_end(MAX_SERVICE_RPC_BYTES).await else {
                    return;
                };
                let response = match postcard::from_bytes::<MailboxRpcRequest>(&raw) {
                    Ok(req) => st.handle_mailbox_request(req),
                    Err(_) => MailboxRpcResponse::Error("invalid mailbox rpc request".to_string()),
                };
                if let Ok(bytes) = postcard::to_allocvec(&response) {
                    let _ = send.write_all(&bytes).await;
                    let _ = send.finish();
                }
            });
        }
        Ok(())
    }
}

/// Çalışan bir Lucide Topluluk Servis Düğümü (`/lucide/names/1` + `/lucide/mailbox/1`).
pub struct LucideServiceNode {
    endpoint: Endpoint,
    router: Router,
}

impl LucideServiceNode {
    /// Gerçek internet/n0 ağı üzerinde kalıcı topluluk servis düğümü başlatır.
    pub async fn bind(data_dir: Option<PathBuf>, secret_key: SecretKey) -> Result<Self, CoreError> {
        // Termux/Android CLI ortamında JNI Android Context bulunmadığından
        // `with_system_defaults()` (`ndk-context`) çağrılmadan doğrudan DoH
        // çözümleyici kullanılır; Linux/VPS/Raspberry Pi'de de sorunsuz çalışır.
        let resolver = iroh::dns::DnsResolver::builder()
            .add_nameserver_config(iroh::dns::NameserverConfig::https(
                "1.1.1.1".parse::<std::net::IpAddr>().expect("static ip"),
            ))
            .add_nameserver_config(iroh::dns::NameserverConfig::https(
                "8.8.8.8".parse::<std::net::IpAddr>().expect("static ip"),
            ))
            .build();
        let endpoint = Endpoint::builder(presets::N0)
            .secret_key(secret_key)
            .dns_resolver(resolver)
            .bind()
            .await
            .map_err(|err| CoreError::Network(format!("service node bind failed: {err}")))?;
        Ok(Self::from_endpoint(endpoint, data_dir))
    }

    /// Loopback testleri için yerel servis düğümü başlatır.
    pub async fn bind_loopback(secret_key: SecretKey) -> Result<Self, CoreError> {
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(secret_key)
            .bind_addr("127.0.0.1:0")
            .map_err(|err| CoreError::Network(format!("loopback addr failed: {err}")))?
            .bind()
            .await
            .map_err(|err| CoreError::Network(format!("loopback bind failed: {err}")))?;
        Ok(Self::from_endpoint(endpoint, None))
    }

    fn from_endpoint(endpoint: Endpoint, data_dir: Option<PathBuf>) -> Self {
        let store = Arc::new(ServiceStore::open(data_dir));
        let router = Router::builder(endpoint.clone())
            .accept(NAMES_ALPN, NamesProtocolHandler(store.clone()))
            .accept(MAILBOX_ALPN, MailboxProtocolHandler(store))
            .spawn();
        Self { endpoint, router }
    }

    pub fn node_id(&self) -> PublicKey {
        self.endpoint.id()
    }

    pub fn addr(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    pub async fn shutdown(self) {
        let _ = self.router.shutdown().await;
    }
}

/// Servis düğümü kimlik anahtarını (`node_key.bin`) yükler veya yeni üretip kaydeder.
pub fn load_or_create_node_key(data_dir: &Path) -> Result<SecretKey, CoreError> {
    fs::create_dir_all(data_dir)
        .map_err(|err| CoreError::InvalidConfig(format!("data_dir create failed: {err}")))?;
    let key_path = data_dir.join("node_key.bin");
    if let Ok(bytes) = fs::read(&key_path) {
        if let Ok(arr) = <[u8; 32]>::try_from(bytes.as_slice()) {
            return Ok(SecretKey::from_bytes(&arr));
        }
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed)
        .map_err(|err| CoreError::Crypto(format!("node key rng failed: {err}")))?;
    fs::write(&key_path, &seed)
        .map_err(|err| CoreError::InvalidConfig(format!("node key write failed: {err}")))?;
    Ok(SecretKey::from_bytes(&seed))
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random_signer() -> SecretKey {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).expect("rng");
        SecretKey::from_bytes(&seed)
    }

    #[test]
    fn unique_username_prevents_hijack_and_allows_owner_renewal() {
        let store = ServiceStore::open(None);
        let alice = random_signer();
        let eve = random_signer();
        let now = now_ms();

        // Alice @serdar kullanıcı adını PoW + Ed25519 ile tescil eder.
        let rec_alice = NameRecord::mint(&alice, "@Serdar", 1, now).expect("mint alice");
        assert_eq!(rec_alice.name, "serdar");
        assert!(matches!(
            store.handle_name_request(NameRpcRequest::Register(rec_alice.clone())),
            NameRpcResponse::Registered(_)
        ));

        // Eve aynı kullanıcı adını kendi anahtarıyla almaya çalışır -> RED (AlreadyTaken).
        let rec_eve = NameRecord::mint(&eve, "serdar", 1, now + 1000).expect("mint eve");
        assert!(matches!(
            store.handle_name_request(NameRpcRequest::Register(rec_eve)),
            NameRpcResponse::AlreadyTaken { owner_id, .. } if owner_id == *alice.public().as_bytes()
        ));

        // Alice (12 kelimesiyle geri dönen gerçek sahip) seq=2 ile ücretsiz yeniler -> KABUL.
        let rec_renew = NameRecord::mint(&alice, "serdar", 2, now + 2000).expect("renew alice");
        assert!(matches!(
            store.handle_name_request(NameRpcRequest::Register(rec_renew)),
            NameRpcResponse::Registered(r) if r.seq == 2
        ));

        // Çözümleme her zaman Alice'in Account ID'sini döner.
        match store.handle_name_request(NameRpcRequest::Resolve {
            name: "@SERDAR".to_string(),
        }) {
            NameRpcResponse::Resolved(Some(found)) => {
                assert_eq!(found.owner_id, *alice.public().as_bytes());
                assert!(found.verify(now + 3000).is_ok());
            }
            other => panic!("expected resolved record, got {other:?}"),
        }
    }

    #[test]
    fn mailbox_requires_recipient_signature_and_drains_once() {
        let store = ServiceStore::open(None);
        let bob = random_signer();
        let eve = random_signer();
        let bob_id = *bob.public().as_bytes();
        let msg_id = [0x11u8; 16];

        assert!(matches!(
            store.handle_mailbox_request(MailboxRpcRequest::Deposit {
                recipient_id: bob_id,
                msg_id,
                ttl_ms: 60_000,
                frame: b"opaque-encrypted-envelope".to_vec(),
            }),
            MailboxRpcResponse::Stored
        ));

        // Eve, Bob'un posta kutusunu kendi imzasıyla çekmeye çalışır -> RED.
        let ts = now_ms();
        let bad_sig = eve.sign(&mailbox_fetch_signing_bytes(&bob_id, ts)).to_bytes().to_vec();
        assert!(matches!(
            store.handle_mailbox_request(MailboxRpcRequest::Fetch {
                recipient_id: bob_id,
                timestamp_ms: ts,
                signature: bad_sig,
            }),
            MailboxRpcResponse::Error(_)
        ));

        // Bob kendi Ed25519 imzasıyla çeker -> 1 opak zarf alır ve kutu boşalır.
        let good_sig = bob.sign(&mailbox_fetch_signing_bytes(&bob_id, ts)).to_bytes().to_vec();
        match store.handle_mailbox_request(MailboxRpcRequest::Fetch {
            recipient_id: bob_id,
            timestamp_ms: ts,
            signature: good_sig.clone(),
        }) {
            MailboxRpcResponse::Messages(msgs) => {
                assert_eq!(msgs.len(), 1);
                assert_eq!(msgs[0], b"opaque-encrypted-envelope");
            }
            other => panic!("expected 1 message, got {other:?}"),
        }

        // İkinci çekimde kutu artık boştur.
        match store.handle_mailbox_request(MailboxRpcRequest::Fetch {
            recipient_id: bob_id,
            timestamp_ms: ts,
            signature: good_sig,
        }) {
            MailboxRpcResponse::Messages(msgs) => assert!(msgs.is_empty()),
            other => panic!("expected empty mailbox, got {other:?}"),
        }
    }
}
