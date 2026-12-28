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

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures_lite::StreamExt;
use iroh::address_lookup::memory::MemoryLookup;
use iroh::endpoint::presets;
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, PublicKey, SecretKey, Signature};
use iroh_gossip::{Event as GossipEvent, Gossip, TopicId};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use zeroize::Zeroizing;

use crate::ffi::CoreError;
use crate::identity::hex_encode;

/// Merkeziyetsiz benzersiz `@kullanıcıadı` kayıt defteri ALPN'i.
pub const NAMES_ALPN: &[u8] = b"/lucide/names/1";
/// Sıfır-bilgi çevrimdışı şifreli posta kutusu ALPN'i.
pub const MAILBOX_ALPN: &[u8] = b"/lucide/mailbox/1";
/// Düğümler arası anti-entropy `@kullanıcıadı` anlık görüntü eşitleme ALPN'i (Faz 6.3).
pub const NODE_SYNC_ALPN: &[u8] = b"/lucide/sync/1";
/// Düğümler arası gerçek zamanlı `iroh-gossip` isim çoğaltma ALPN'i (Faz 6.3).
pub const NODE_MESH_ALPN: &[u8] = b"/lucide/node-mesh/1";
/// Tek bir `/lucide/sync/1` anlık görüntü yanıtının azami bayt boyutu (4 MiB).
pub const MAX_SYNC_RPC_BYTES: usize = 4 * 1024 * 1024;
/// Arka plan anti-entropy eşitleme aralığı (saniye).
pub const SYNC_INTERVAL_SECS: u64 = 300;

/// Tüm topluluk servis düğümlerinin paylaştığı deterministik `@kullanıcıadı` gossip konusu.
pub fn names_mesh_topic_id() -> [u8; 32] {
    *blake3::hash(b"lucide/v1/service-node-names-mesh").as_bytes()
}

/// Anti-squatting BLAKE3 Proof-of-Work zorluğu (16 bit ≈ 65.536 özet; telefonda hızlı, botlara pahalı).
pub const NAME_POW_DIFFICULTY_BITS: u32 = 16;
/// Kullanıcı adı kira süresi (365 gün; yalnızca sahip Ed25519 imzasıyla ücretsiz yenileyebilir).
pub const NAME_LEASE_MS: u64 = 365 * 24 * 60 * 60 * 1000;
/// Canlı `@kullanıcıadı` tescil ve gossip yayını için izin verilen saat kayma penceresi (2 dakika).
pub const NAME_CLOCK_SKEW_MS: u64 = 2 * 60 * 1000;
/// Tek bir servis düğümünde tutulabilecek azami aktif `@kullanıcıadı` kaydı.
pub const MAX_NAME_RECORDS: usize = 100_000;
/// Çevrimdışı şifreli posta kutusu varsayılan saklama süresi (14 gün).
pub const MAILBOX_DEFAULT_TTL_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// Tek bir `Account ID` için posta kutusunda tutulabilecek azami opak zarf sayısı.
pub const MAX_MAILBOX_PER_RECIPIENT: usize = 256;
/// Tek bir göndericinin tek bir alıcı kuyruğunda tutabileceği azami opak zarf sayısı.
pub const MAX_MAILBOX_PER_SENDER_PER_RECIPIENT: usize = 32;
/// Tek bir servis düğümünün hizmet vereceği azami farklı alıcı posta kutusu sayısı.
pub const MAX_MAILBOX_RECIPIENTS: usize = 4096;
/// Tüm posta kutuları için global azami toplam zarf bayt kotası (64 MiB).
pub const MAX_TOTAL_MAILBOX_BYTES: usize = 64 * 1024 * 1024;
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
        if self.registered_at_ms > now_ms.saturating_add(NAME_CLOCK_SKEW_MS) {
            return Err(CoreError::InvalidConfig(
                "username registration timestamp is in the future".to_string(),
            ));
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

/// `/lucide/sync/1` düğümler arası anlık görüntü eşitleme istekleri.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SyncRpcRequest {
    PullNames,
}

/// `/lucide/sync/1` düğümler arası anlık görüntü eşitleme yanıtları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SyncRpcResponse {
    Names(Vec<NameRecord>),
}

/// `/lucide/node-mesh/1` gossip ağı üzerinden düğümler arasında yayınlanan mesajlar.
#[derive(Debug, Clone, Serialize, Deserialize)]
enum MeshMessage {
    NameUpsert(NameRecord),
}

/// `MailboxRpcRequest::Fetch` için kanonik imza baytları.
pub fn mailbox_fetch_signing_bytes(recipient_id: &[u8; 32], timestamp_ms: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(b"lucide/v1/mailbox-fetch");
    out.extend_from_slice(recipient_id);
    out.extend_from_slice(&timestamp_ms.to_le_bytes());
    out
}

#[derive(Debug, Clone, Deserialize)]
struct StoredMailboxItemV1 {
    msg_id: [u8; 16],
    expires_at_ms: u64,
    frame: Vec<u8>,
}

#[derive(Default, Deserialize)]
struct ServiceStoreDataV1 {
    names: HashMap<String, NameRecord>,
    mailbox: HashMap<[u8; 32], VecDeque<StoredMailboxItemV1>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredMailboxItem {
    msg_id: [u8; 16],
    sender_id: [u8; 32],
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
            .and_then(|bytes| {
                if let Ok(v2) = postcard::from_bytes::<ServiceStoreData>(&bytes) {
                    return Some(v2);
                }
                postcard::from_bytes::<ServiceStoreDataV1>(&bytes)
                    .ok()
                    .map(|v1| ServiceStoreData {
                        names: v1.names,
                        mailbox: v1
                            .mailbox
                            .into_iter()
                            .map(|(recipient, items)| {
                                (
                                    recipient,
                                    items
                                        .into_iter()
                                        .map(|it| StoredMailboxItem {
                                            msg_id: it.msg_id,
                                            sender_id: [0u8; 32],
                                            expires_at_ms: it.expires_at_ms,
                                            frame: it.frame,
                                        })
                                        .collect(),
                                )
                            })
                            .collect(),
                    })
            })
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
                if now.abs_diff(incoming.registered_at_ms) > NAME_CLOCK_SKEW_MS {
                    return NameRpcResponse::Error(
                        "registration timestamp out of allowed window".to_string(),
                    );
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
                } else if guard.names.len() >= MAX_NAME_RECORDS {
                    guard.names.retain(|_, rec| rec.expires_at_ms > now);
                    if guard.names.len() >= MAX_NAME_RECORDS {
                        return NameRpcResponse::Error(
                            "name registry capacity reached".to_string(),
                        );
                    }
                }
                guard.names.insert(incoming.name.clone(), incoming.clone());
                self.persist_locked(&guard);
                NameRpcResponse::Registered(incoming)
            }
        }
    }

    fn total_mailbox_bytes(mailbox: &HashMap<[u8; 32], VecDeque<StoredMailboxItem>>) -> usize {
        mailbox
            .values()
            .flat_map(|q| q.iter())
            .map(|item| item.frame.len())
            .sum()
    }

    fn prune_expired_mailboxes(
        mailbox: &mut HashMap<[u8; 32], VecDeque<StoredMailboxItem>>,
        now: u64,
    ) {
        mailbox.retain(|_, queue| {
            queue.retain(|item| item.expires_at_ms > now);
            !queue.is_empty()
        });
    }

    fn handle_mailbox_request(
        &self,
        req: MailboxRpcRequest,
        caller_id: Option<[u8; 32]>,
    ) -> MailboxRpcResponse {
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
                let sender_id = caller_id.unwrap_or([0u8; 32]);
                let mut guard = self.data.lock().expect("service store lock poisoned");

                // Önce aynı alıcıya zaten bırakılmış msg_id var mı kontrol et (idempotent).
                if let Some(queue) = guard.mailbox.get_mut(&recipient_id) {
                    queue.retain(|item| item.expires_at_ms > now);
                    if queue.iter().any(|item| item.msg_id == msg_id) {
                        return MailboxRpcResponse::Stored;
                    }
                } else if guard.mailbox.len() >= MAX_MAILBOX_RECIPIENTS {
                    Self::prune_expired_mailboxes(&mut guard.mailbox, now);
                    if guard.mailbox.len() >= MAX_MAILBOX_RECIPIENTS {
                        return MailboxRpcResponse::Error("mailbox capacity reached".to_string());
                    }
                }

                // Global bellek/disk bayt kotasını denetle.
                let mut total_bytes = Self::total_mailbox_bytes(&guard.mailbox);
                if total_bytes.saturating_add(frame.len()) > MAX_TOTAL_MAILBOX_BYTES {
                    Self::prune_expired_mailboxes(&mut guard.mailbox, now);
                    total_bytes = Self::total_mailbox_bytes(&guard.mailbox);
                    if total_bytes.saturating_add(frame.len()) > MAX_TOTAL_MAILBOX_BYTES {
                        return MailboxRpcResponse::Error("mailbox storage full".to_string());
                    }
                }

                let queue = guard.mailbox.entry(recipient_id).or_default();
                let sender_count = queue.iter().filter(|it| it.sender_id == sender_id).count();
                if sender_count >= MAX_MAILBOX_PER_SENDER_PER_RECIPIENT {
                    if let Some(pos) = queue.iter().position(|it| it.sender_id == sender_id) {
                        queue.remove(pos);
                    }
                }
                if queue.len() >= MAX_MAILBOX_PER_RECIPIENT {
                    // Başka göndericilerin meşru mesajlarını asla silme; yalnızca aynı göndericiden düşür.
                    if let Some(pos) = queue.iter().position(|it| it.sender_id == sender_id) {
                        queue.remove(pos);
                    } else {
                        return MailboxRpcResponse::Error("recipient mailbox full".to_string());
                    }
                }
                queue.push_back(StoredMailboxItem {
                    msg_id,
                    sender_id,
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

    /// Deterministik CRDT çakışma çözümü (Faz 6.3):
    /// İki düğümde aynı `@kullanıcıadı` için farklı kayıtlar üretilirse tüm düğümler
    /// varış sırasından bağımsız olarak aynı tek kayda yakınsar (değişmeli/birleşmeli).
    fn record_wins_conflict(incoming: &NameRecord, existing: &NameRecord) -> bool {
        let in_pow = name_pow_hash(
            &incoming.name,
            &incoming.owner_id,
            incoming.seq,
            incoming.pow_nonce,
        );
        let ex_pow = name_pow_hash(
            &existing.name,
            &existing.owner_id,
            existing.seq,
            existing.pow_nonce,
        );
        if incoming.owner_id == existing.owner_id {
            (incoming.seq, incoming.registered_at_ms, Reverse(in_pow))
                > (existing.seq, existing.registered_at_ms, Reverse(ex_pow))
        } else {
            // Farklı sahipler arası deterministik toplam sıralama:
            // daha erken dakika dilimi, aynı dakikada daha küçük BLAKE3 PoW özeti kazanır.
            (incoming.registered_at_ms / 60_000, in_pow)
                < (existing.registered_at_ms / 60_000, ex_pow)
        }
    }

    /// Gossip veya `/lucide/sync/1` üzerinden gelen doğrulanmış `@kullanıcıadı` kaydını birleştirir.
    fn merge_replicated_name(&self, incoming: NameRecord, enforce_fresh: bool) -> bool {
        let now = now_ms();
        if incoming.verify(now).is_err() {
            return false;
        }
        if enforce_fresh && now.abs_diff(incoming.registered_at_ms) > NAME_CLOCK_SKEW_MS {
            return false;
        }
        let mut guard = self.data.lock().expect("service store lock poisoned");
        if let Some(existing) = guard.names.get(&incoming.name) {
            if existing.expires_at_ms > now && !Self::record_wins_conflict(&incoming, existing) {
                return false;
            }
        } else if guard.names.len() >= MAX_NAME_RECORDS {
            guard.names.retain(|_, rec| rec.expires_at_ms > now);
            if guard.names.len() >= MAX_NAME_RECORDS {
                return false;
            }
        }
        guard.names.insert(incoming.name.clone(), incoming);
        self.persist_locked(&guard);
        true
    }

    /// Süresi dolmamış tüm `@kullanıcıadı` kayıtlarının anlık görüntüsünü döner.
    fn active_names_snapshot(&self) -> Vec<NameRecord> {
        let now = now_ms();
        let guard = self.data.lock().expect("service store lock poisoned");
        guard
            .names
            .values()
            .filter(|rec| rec.expires_at_ms > now)
            .cloned()
            .collect()
    }
}

#[derive(Clone)]
struct NamesProtocolHandler {
    store: Arc<ServiceStore>,
    broadcast_tx: Option<mpsc::UnboundedSender<NameRecord>>,
}

impl std::fmt::Debug for NamesProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NamesProtocolHandler")
    }
}

impl ProtocolHandler for NamesProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let store = self.store.clone();
        let broadcast_tx = self.broadcast_tx.clone();
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let st = store.clone();
            let tx = broadcast_tx.clone();
            tokio::spawn(async move {
                let Ok(raw) = recv.read_to_end(MAX_SERVICE_RPC_BYTES).await else {
                    return;
                };
                let response = match postcard::from_bytes::<NameRpcRequest>(&raw) {
                    Ok(req) => st.handle_name_request(req),
                    Err(_) => NameRpcResponse::Error("invalid name rpc request".to_string()),
                };
                if let NameRpcResponse::Registered(ref record) = response {
                    if let Some(ref btx) = tx {
                        let _ = btx.send(record.clone());
                    }
                }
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
        let caller_id = Some(*connection.remote_id().as_bytes());
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let st = store.clone();
            tokio::spawn(async move {
                let Ok(raw) = recv.read_to_end(MAX_SERVICE_RPC_BYTES).await else {
                    return;
                };
                let response = match postcard::from_bytes::<MailboxRpcRequest>(&raw) {
                    Ok(req) => st.handle_mailbox_request(req, caller_id),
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

#[derive(Clone)]
struct SyncProtocolHandler(Arc<ServiceStore>);

impl std::fmt::Debug for SyncProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SyncProtocolHandler")
    }
}

impl ProtocolHandler for SyncProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let store = self.0.clone();
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let st = store.clone();
            tokio::spawn(async move {
                let Ok(raw) = recv.read_to_end(MAX_SERVICE_RPC_BYTES).await else {
                    return;
                };
                if let Ok(SyncRpcRequest::PullNames) = postcard::from_bytes::<SyncRpcRequest>(&raw)
                {
                    let resp = SyncRpcResponse::Names(st.active_names_snapshot());
                    if let Ok(bytes) = postcard::to_allocvec(&resp) {
                        let _ = send.write_all(&bytes).await;
                        let _ = send.finish();
                    }
                }
            });
        }
        Ok(())
    }
}

/// Uzak bir eş servis düğümünden `/lucide/sync/1` ile aktif `@kullanıcıadı` kayıtlarını çeker.
async fn pull_names_from_peer(endpoint: &Endpoint, store: &ServiceStore, peer: PublicKey) -> usize {
    if peer == endpoint.id() {
        return 0;
    }
    let Ok(Ok(conn)) =
        tokio::time::timeout(Duration::from_secs(6), endpoint.connect(peer, NODE_SYNC_ALPN)).await
    else {
        return 0;
    };
    let Ok((mut send, mut recv)) = conn.open_bi().await else {
        return 0;
    };
    let Ok(req_bytes) = postcard::to_allocvec(&SyncRpcRequest::PullNames) else {
        return 0;
    };
    if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
        return 0;
    }
    let Ok(Ok(raw)) =
        tokio::time::timeout(Duration::from_secs(10), recv.read_to_end(MAX_SYNC_RPC_BYTES)).await
    else {
        return 0;
    };
    let Ok(SyncRpcResponse::Names(records)) = postcard::from_bytes::<SyncRpcResponse>(&raw) else {
        return 0;
    };
    let mut merged = 0usize;
    for rec in records {
        if store.merge_replicated_name(rec, false) {
            merged += 1;
        }
    }
    merged
}

/// Çalışan bir Lucide Topluluk Servis Düğümü (`/lucide/names/1` + `/lucide/mailbox/1` + Faz 6.3 Gossip Mesh).
pub struct LucideServiceNode {
    endpoint: Endpoint,
    router: Router,
    store: Arc<ServiceStore>,
    tasks: Vec<JoinHandle<()>>,
}

impl LucideServiceNode {
    /// Gerçek internet/n0 ağı üzerinde kalıcı topluluk servis düğümü başlatır.
    pub async fn bind(data_dir: Option<PathBuf>, secret_key: SecretKey) -> Result<Self, CoreError> {
        Self::bind_with_peers(data_dir, secret_key, Vec::new(), false).await
    }

    /// Eş düğüm listesi (`peers`) ve isteğe bağlı izole mod (`private_mode`) ile servis düğümü başlatır.
    pub async fn bind_with_peers(
        data_dir: Option<PathBuf>,
        secret_key: SecretKey,
        peers: Vec<PublicKey>,
        private_mode: bool,
    ) -> Result<Self, CoreError> {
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
        Self::from_endpoint_with_peers(endpoint, data_dir, peers, private_mode).await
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
        Self::from_endpoint_with_peers(endpoint, None, Vec::new(), true).await
    }

    /// Loopback çoklu düğüm mesh testleri için yerel servis düğümü başlatır.
    pub async fn bind_loopback_with_peers(
        secret_key: SecretKey,
        lookup: MemoryLookup,
        peers: Vec<PublicKey>,
        private_mode: bool,
    ) -> Result<Self, CoreError> {
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(secret_key)
            .address_lookup(lookup)
            .bind_addr("127.0.0.1:0")
            .map_err(|err| CoreError::Network(format!("loopback addr failed: {err}")))?
            .bind()
            .await
            .map_err(|err| CoreError::Network(format!("loopback bind failed: {err}")))?;
        Self::from_endpoint_with_peers(endpoint, None, peers, private_mode).await
    }

    async fn from_endpoint_with_peers(
        endpoint: Endpoint,
        data_dir: Option<PathBuf>,
        peers: Vec<PublicKey>,
        private_mode: bool,
    ) -> Result<Self, CoreError> {
        let store = Arc::new(ServiceStore::open(data_dir));
        let mut tasks = Vec::new();
        let filtered_peers: Vec<EndpointId> = peers
            .into_iter()
            .filter(|peer| *peer != endpoint.id())
            .collect();

        if private_mode {
            let router = Router::builder(endpoint.clone())
                .accept(
                    NAMES_ALPN,
                    NamesProtocolHandler {
                        store: store.clone(),
                        broadcast_tx: None,
                    },
                )
                .accept(MAILBOX_ALPN, MailboxProtocolHandler(store.clone()))
                .spawn();
            return Ok(Self {
                endpoint,
                router,
                store,
                tasks,
            });
        }

        let gossip = Gossip::builder()
            .max_message_size(MAX_SERVICE_RPC_BYTES)
            .alpn(NODE_MESH_ALPN)
            .spawn(endpoint.clone());
        let (broadcast_tx, mut broadcast_rx) = mpsc::unbounded_channel::<NameRecord>();
        let router = Router::builder(endpoint.clone())
            .accept(
                NAMES_ALPN,
                NamesProtocolHandler {
                    store: store.clone(),
                    broadcast_tx: Some(broadcast_tx),
                },
            )
            .accept(MAILBOX_ALPN, MailboxProtocolHandler(store.clone()))
            .accept(NODE_SYNC_ALPN, SyncProtocolHandler(store.clone()))
            .accept(NODE_MESH_ALPN, gossip.clone())
            .spawn();

        let topic = gossip
            .subscribe(TopicId::from(names_mesh_topic_id()), filtered_peers.clone())
            .await
            .map_err(|err| CoreError::Network(format!("node mesh subscribe failed: {err}")))?;
        let (sender, mut receiver) = topic.split();

        let allowed_sync_peers: HashSet<EndpointId> = filtered_peers.iter().copied().collect();

        // 1) Yeni tescil edilen `@kullanıcıadı` kayıtlarını anında mesh ağına yayınla.
        let bcast_handle = tokio::spawn(async move {
            while let Some(record) = broadcast_rx.recv().await {
                if let Ok(bytes) = postcard::to_allocvec(&MeshMessage::NameUpsert(record)) {
                    let _ = sender.broadcast(Bytes::from(bytes)).await;
                }
            }
        });
        tasks.push(bcast_handle);

        // 2) Eş düğümlerden gelen gossip kayıtlarını doğrula + birleştir; yalnızca güvenilen
        //    komşu (`--peers`) katıldığında `/lucide/sync/1` ile geçmiş kayıtları çek.
        let recv_store = store.clone();
        let recv_ep = endpoint.clone();
        let recv_handle = tokio::spawn(async move {
            while let Some(event) = receiver.next().await {
                match event {
                    Ok(GossipEvent::Received(msg)) => {
                        if let Ok(MeshMessage::NameUpsert(rec)) =
                            postcard::from_bytes::<MeshMessage>(&msg.content)
                        {
                            recv_store.merge_replicated_name(rec, true);
                        }
                    }
                    Ok(GossipEvent::NeighborUp(peer)) if allowed_sync_peers.contains(&peer) => {
                        let ep = recv_ep.clone();
                        let st = recv_store.clone();
                        tokio::spawn(async move {
                            let _ = pull_names_from_peer(&ep, &st, peer).await;
                        });
                    }
                    _ => {}
                }
            }
        });
        tasks.push(recv_handle);

        // 3) Başlangıçta ve periyodik olarak eşlerden anti-entropy anlık görüntü eşitle.
        if !filtered_peers.is_empty() {
            let sync_ep = endpoint.clone();
            let sync_store = store.clone();
            let sync_peers = filtered_peers;
            let sync_handle = tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(SYNC_INTERVAL_SECS));
                loop {
                    ticker.tick().await;
                    for peer in &sync_peers {
                        let _ = pull_names_from_peer(&sync_ep, &sync_store, *peer).await;
                    }
                }
            });
            tasks.push(sync_handle);
        }

        Ok(Self {
            endpoint,
            router,
            store,
            tasks,
        })
    }

    pub fn node_id(&self) -> PublicKey {
        self.endpoint.id()
    }

    pub fn addr(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    /// Yerel depodaki aktif `@kullanıcıadı` kaydını doğrudan okur (test ve tanı amaçlı).
    pub fn local_resolve(&self, raw_name: &str) -> Option<NameRecord> {
        match self.store.handle_name_request(NameRpcRequest::Resolve {
            name: raw_name.to_string(),
        }) {
            NameRpcResponse::Resolved(rec) => rec,
            _ => None,
        }
    }

    pub async fn shutdown(self) {
        for handle in self.tasks {
            handle.abort();
        }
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
    let mut seed = Zeroizing::new([0u8; 32]);
    getrandom::fill(seed.as_mut())
        .map_err(|err| CoreError::Crypto(format!("node key rng failed: {err}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&key_path)
            .map_err(|err| CoreError::InvalidConfig(format!("node key create failed: {err}")))?;
        file.write_all(seed.as_slice())
            .map_err(|err| CoreError::InvalidConfig(format!("node key write failed: {err}")))?;
        file.sync_all()
            .map_err(|err| CoreError::InvalidConfig(format!("node key fsync failed: {err}")))?;
    }
    #[cfg(not(unix))]
    {
        fs::write(&key_path, seed.as_slice())
            .map_err(|err| CoreError::InvalidConfig(format!("node key write failed: {err}")))?;
    }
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
            store.handle_mailbox_request(
                MailboxRpcRequest::Deposit {
                    recipient_id: bob_id,
                    msg_id,
                    ttl_ms: 60_000,
                    frame: b"opaque-encrypted-envelope".to_vec(),
                },
                None,
            ),
            MailboxRpcResponse::Stored
        ));

        // Eve, Bob'un posta kutusunu kendi imzasıyla çekmeye çalışır -> RED.
        let ts = now_ms();
        let bad_sig = eve.sign(&mailbox_fetch_signing_bytes(&bob_id, ts)).to_bytes().to_vec();
        assert!(matches!(
            store.handle_mailbox_request(
                MailboxRpcRequest::Fetch {
                    recipient_id: bob_id,
                    timestamp_ms: ts,
                    signature: bad_sig,
                },
                None,
            ),
            MailboxRpcResponse::Error(_)
        ));

        // Bob kendi Ed25519 imzasıyla çeker -> 1 opak zarf alır ve kutu boşalır.
        let good_sig = bob.sign(&mailbox_fetch_signing_bytes(&bob_id, ts)).to_bytes().to_vec();
        match store.handle_mailbox_request(
            MailboxRpcRequest::Fetch {
                recipient_id: bob_id,
                timestamp_ms: ts,
                signature: good_sig.clone(),
            },
            None,
        ) {
            MailboxRpcResponse::Messages(msgs) => {
                assert_eq!(msgs.len(), 1);
                assert_eq!(msgs[0], b"opaque-encrypted-envelope");
            }
            other => panic!("expected 1 message, got {other:?}"),
        }

        // İkinci çekimde kutu artık boştur.
        match store.handle_mailbox_request(
            MailboxRpcRequest::Fetch {
                recipient_id: bob_id,
                timestamp_ms: ts,
                signature: good_sig,
            },
            None,
        ) {
            MailboxRpcResponse::Messages(msgs) => assert!(msgs.is_empty()),
            other => panic!("expected empty mailbox, got {other:?}"),
        }
    }

    #[test]
    fn crdt_name_merge_is_commutative_and_order_independent() {
        let alice = random_signer();
        let eve = random_signer();
        let now = now_ms();

        let rec_alice = NameRecord::mint(&alice, "lucide_mesh", 1, now).expect("mint alice");
        let rec_eve = NameRecord::mint(&eve, "lucide_mesh", 1, now).expect("mint eve");

        // Düğüm A önce Alice sonra Eve alır; Düğüm B önce Eve sonra Alice alır.
        let store_a = ServiceStore::open(None);
        store_a.merge_replicated_name(rec_alice.clone(), true);
        store_a.merge_replicated_name(rec_eve.clone(), true);

        let store_b = ServiceStore::open(None);
        store_b.merge_replicated_name(rec_eve, true);
        store_b.merge_replicated_name(rec_alice, true);

        let res_a = match store_a.handle_name_request(NameRpcRequest::Resolve {
            name: "lucide_mesh".to_string(),
        }) {
            NameRpcResponse::Resolved(Some(r)) => r,
            other => panic!("expected resolved on store_a, got {other:?}"),
        };
        let res_b = match store_b.handle_name_request(NameRpcRequest::Resolve {
            name: "lucide_mesh".to_string(),
        }) {
            NameRpcResponse::Resolved(Some(r)) => r,
            other => panic!("expected resolved on store_b, got {other:?}"),
        };

        assert_eq!(res_a.owner_id, res_b.owner_id);
        assert_eq!(res_a.signature, res_b.signature);
    }

    #[test]
    fn backdated_registration_and_gossip_hijack_are_rejected() {
        let store = ServiceStore::open(None);
        let alice = random_signer();
        let eve = random_signer();
        let now = now_ms();

        let rec_alice = NameRecord::mint(&alice, "protected", 1, now).expect("mint alice");
        assert!(matches!(
            store.handle_name_request(NameRpcRequest::Register(rec_alice)),
            NameRpcResponse::Registered(_)
        ));

        let backdated_ms = now.saturating_sub(364 * 24 * 60 * 60 * 1000);
        let rec_eve = NameRecord::mint(&eve, "protected", 1, backdated_ms).expect("mint eve");
        assert!(matches!(
            store.handle_name_request(NameRpcRequest::Register(rec_eve.clone())),
            NameRpcResponse::Error(_)
        ));
        assert!(!store.merge_replicated_name(rec_eve, true));

        match store.handle_name_request(NameRpcRequest::Resolve {
            name: "protected".to_string(),
        }) {
            NameRpcResponse::Resolved(Some(found)) => {
                assert_eq!(found.owner_id, *alice.public().as_bytes());
            }
            other => panic!("expected alice to keep username, got {other:?}"),
        }
    }

    #[test]
    fn mailbox_prevents_attacker_evicting_other_senders_messages() {
        let store = ServiceStore::open(None);
        let bob = random_signer();
        let alice = random_signer();
        let eve = random_signer();
        let bob_id = *bob.public().as_bytes();
        let alice_id = *alice.public().as_bytes();
        let eve_id = *eve.public().as_bytes();

        // Alice meşru bir zarf bırakır.
        assert!(matches!(
            store.handle_mailbox_request(
                MailboxRpcRequest::Deposit {
                    recipient_id: bob_id,
                    msg_id: [0xAAu8; 16],
                    ttl_ms: 60_000,
                    frame: b"alice-legit".to_vec(),
                },
                Some(alice_id),
            ),
            MailboxRpcResponse::Stored
        ));

        // Eve gönderici kotasının üstünde mesaj bırakarak Alice'in mesajını düşürmeye çalışır.
        for i in 0..(MAX_MAILBOX_PER_SENDER_PER_RECIPIENT + 10) {
            let mut msg_id = [0u8; 16];
            msg_id[..8].copy_from_slice(&(i as u64).to_le_bytes());
            assert!(matches!(
                store.handle_mailbox_request(
                    MailboxRpcRequest::Deposit {
                        recipient_id: bob_id,
                        msg_id,
                        ttl_ms: 60_000,
                        frame: b"eve-spam".to_vec(),
                    },
                    Some(eve_id),
                ),
                MailboxRpcResponse::Stored
            ));
        }

        let ts = now_ms();
        let sig = bob
            .sign(&mailbox_fetch_signing_bytes(&bob_id, ts))
            .to_bytes()
            .to_vec();
        match store.handle_mailbox_request(
            MailboxRpcRequest::Fetch {
                recipient_id: bob_id,
                timestamp_ms: ts,
                signature: sig,
            },
            Some(bob_id),
        ) {
            MailboxRpcResponse::Messages(msgs) => {
                assert!(msgs.iter().any(|m| m == b"alice-legit"));
                let eve_count = msgs.iter().filter(|m| m.as_slice() == b"eve-spam").count();
                assert_eq!(eve_count, MAX_MAILBOX_PER_SENDER_PER_RECIPIENT);
            }
            other => panic!("expected messages, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn service_nodes_replicate_usernames_and_survive_node_shutdown() {
        let lookup_a = MemoryLookup::new();
        let lookup_b = MemoryLookup::new();

        let node_a = LucideServiceNode::bind_loopback_with_peers(
            random_signer(),
            lookup_a.clone(),
            Vec::new(),
            false,
        )
        .await
        .expect("bind node_a");
        let addr_a = node_a.addr();
        let id_a = node_a.node_id();
        lookup_b.set_endpoint_info(addr_a.clone());

        // Alice önce Node A'ya @meshuser kaydeder (Node B henüz açılmadan önce).
        let alice = random_signer();
        let record = NameRecord::mint(&alice, "@meshuser", 1, now_ms()).expect("mint");
        assert!(matches!(
            node_a
                .store
                .handle_name_request(NameRpcRequest::Register(record.clone())),
            NameRpcResponse::Registered(_)
        ));

        // Node B, Node A'yı eş olarak verip açılır ve `/lucide/sync/1` + gossip ile çoğaltır.
        let node_b = LucideServiceNode::bind_loopback_with_peers(
            random_signer(),
            lookup_b.clone(),
            vec![id_a],
            false,
        )
        .await
        .expect("bind node_b");
        lookup_a.set_endpoint_info(node_b.addr());

        // Eşitleme tamamlanana kadar kısa bekleme (anti-entropy startup sync).
        let mut replicated = None;
        for _ in 0..40 {
            if let Some(found) = node_b.local_resolve("@meshuser") {
                replicated = Some(found);
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(
            replicated.is_some(),
            "Node B should replicate @meshuser from Node A"
        );

        // Node A tamamen kapatılır; @meshuser Node B'de yaşamaya devam eder!
        node_a.shutdown().await;

        let surviving = node_b
            .local_resolve("@meshuser")
            .expect("@meshuser must survive Node A shutdown");
        assert_eq!(surviving.owner_id, *alice.public().as_bytes());
        assert!(surviving.verify(now_ms()).is_ok());

        node_b.shutdown().await;
    }
}
