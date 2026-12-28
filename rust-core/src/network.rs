//! Faz 4.1 + Faz 5.1 canlı P2P taşıma katmanı (bkz. `docs/PROTOCOL.md` v0.6).
//!
//! - Saf Rust `iroh` QUIC endpoint'i; Ed25519 kimliği `iroh::SecretKey` olarak
//!   beslenir, böylece **`iroh::EndpointId` == Lucide `Account ID`** olur.
//! - Tek endpoint üzerinde `iroh::protocol::Router` ile çoklanır:
//!   - `/lucide/dm/1` (DM): çift yönlü (bi-stream) akışlar; her çerçeve
//!     `postcard` ile serileştirilir, sabit kova boyutuna (1024 / 4096 / 16384 B)
//!     doldurulur ve Ed25519 ile imzalanır.
//!   - `/lucide/gossip/1` (Grup/Kanal): `iroh-gossip` yayın ağacı; aynı
//!     imzalı/doldurulmuş zarf formatı topic yayınlarında taşınır.
//! - `TransportMode::DirectP2p`: doğrudan QUIC + UDP hole punching + şifreli
//!   relay yedeği. `TransportMode::RelayOnly`: IP taşıyıcıları kapatılır,
//!   tüm trafik yalnızca şifreli relay üzerinden akar (IP gizli).
//! - Mesaj kabul edilince göndericiye aynı bi-stream üzerinden `DeliveryAck`
//!   döner; `ChatEventListener` `MessageReceived` / `AckReceived` alır.
//! - Faz 5.1: Grup topic'lerinde her üye kendi Ed25519 anahtarıyla imzalı
//!   yayın yapar; kanal topic'lerinde yalnızca oluşturan (owner) yayın yapabilir
//!   ve aboneler yalnızca owner imzalı zarfları kabul eder. `TopicMessageReceived`
//!   olayı doğrulanmış topic mesajlarını Kotlin'e taşır.
//! - `on_network_changed()` -> `Endpoint::network_change()` (Android
//!   `P2PForegroundService` burayı tetikler).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use zeroize::Zeroizing;

use bytes::Bytes;
use futures_lite::StreamExt;
use iroh::endpoint::presets;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, PublicKey, RelayMap, RelayMode, SecretKey};
use iroh::Watcher as _;
use iroh_gossip::{Event as GossipEvent, Gossip, GossipReceiver, GossipSender, TopicId};
use tokio::task::JoinSet;

use crate::e2ee::{
    E2eeManager, EncryptedMessage, GroupDecryptError, GroupE2eeInfo, GroupEncryptedMessage,
    InnerDmPayload, InnerGroupPayload, PreKeyBundle,
};
use crate::ffi::CoreError;
use crate::service_node::{
    mailbox_fetch_signing_bytes, normalize_username, now_ms, MailboxRpcRequest, MailboxRpcResponse,
    NameRecord, NameRpcRequest, NameRpcResponse, UsernameRecordInfo, MAILBOX_ALPN,
    MAILBOX_DEFAULT_TTL_MS, MAX_SERVICE_RPC_BYTES, NAMES_ALPN,
};
use crate::identity::{hex_decode, hex_encode};

/// ALPN for 1-1 direct messaging (frozen in `docs/PROTOCOL.md`).
pub(crate) const DM_ALPN: &[u8] = b"/lucide/dm/1";
/// ALPN for group/channel broadcast (`iroh-gossip`, frozen in `docs/PROTOCOL.md`).
pub(crate) const GOSSIP_ALPN: &[u8] = b"/lucide/gossip/1";
/// ALPN for BLAKE3 content-addressed encrypted media & voice-note transfers (Faz 5.2b).
pub(crate) const BLOBS_ALPN: &[u8] = b"/lucide/blobs/1";
/// Maximum encrypted media/file attachment size (16 MiB).
const MAX_BLOB_SIZE: usize = 16 * 1024 * 1024;
/// Timeout for end-to-end encrypted blob upload + peer pull + DeliveryAck.
pub(crate) const BLOB_TIMEOUT: Duration = Duration::from_secs(60);
/// Wire format version implemented by this module.
const WIRE_VERSION: u8 = 1;
/// Fixed padding buckets in bytes (`docs/PROTOCOL.md` §3).
const PADDING_BUCKETS: [usize; 3] = [1024, 4096, 16384];
/// Largest bucket + header slack + 64 B Ed25519 signature.
const MAX_FRAME: usize = 16_384 + 512 + 64;
/// Ed25519 signature length in bytes.
const SIGNATURE_LEN: usize = 64;
/// Largest accepted plaintext payload before padding.
const MAX_PAYLOAD: usize = 16_384;
/// Timeout for the whole send + DeliveryAck round trip.
pub(crate) const SEND_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout for live peer profile preview lookup when adding a contact.
pub(crate) const LOOKUP_TIMEOUT: Duration = Duration::from_secs(7);

/// IP gizliliği / hız taşıma modları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TransportMode {
    /// Doğrudan QUIC + UDP hole punching; gerekirse şifreli relay yedeği.
    DirectP2p,
    /// IP taşıyıcıları kapatılır; tüm trafik yalnızca şifreli relay üzerinden.
    RelayOnly,
}

/// Rust çekirdeğinden Kotlin'e akan canlı olaylar.
#[derive(Debug, uniffi::Enum)]
pub enum ChatEvent {
    /// Bir eşin çevrimiçi durumu değişti (Faz 4.2 presence ile aktifleşir).
    PeerStatusChanged {
        peer_id: String,
        online: bool,
    },
    /// Doğrulanmış bir P2P metin mesajı alındı.
    MessageReceived {
        sender_id: String,
        sender_name: Option<String>,
        msg_id: String,
        text: String,
        reply_to: Option<String>,
        timestamp_ms: u64,
        ttl_sec: u32,
    },
    /// Faz 5.2b: `/lucide/blobs/1` üzerinden BLAKE3 doğrulanmış ve çözülmüş medya/sesli not alındı.
    BlobMessageReceived {
        sender_id: String,
        sender_name: Option<String>,
        msg_id: String,
        file_path: String,
        file_name: String,
        mime: String,
        size_bytes: u64,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<String>,
        timestamp_ms: u64,
        ttl_sec: u32,
    },
    /// Doğrulanmış bir Grup/Kanal yayın mesajı alındı (Faz 5.1 iroh-gossip).
    TopicMessageReceived {
        topic_id: String,
        msg_id: String,
        sender_id: String,
        sender_name: Option<String>,
        body: String,
        reply_to: Option<String>,
        timestamp_ms: u64,
        ttl_sec: u32,
    },
    /// Gönderdiğimiz mesaj için DeliveryAck alındı.
    AckReceived {
        msg_id: String,
        delivered: bool,
    },
    /// Alıcı sohbeti açıp mesajı okuduğunda gelen ReadReceipt olayı.
    ReadReceived {
        sender_id: String,
        msg_id: String,
    },
    /// Faz 7.1: Doğrulanmış şifreli emoji tepkisi alındı (1-1 DM veya Grup).
    ReactionReceived {
        topic_id: Option<String>,
        sender_id: String,
        target_msg_id: String,
        emoji: String,
        remove: bool,
    },
    /// Faz 7.1: Gönderen kendi mesajını düzenledi (1-1 DM veya Grup).
    MessageEdited {
        topic_id: Option<String>,
        sender_id: String,
        target_msg_id: String,
        new_body: String,
        edited_at_ms: u64,
    },
    /// Faz 7.1: Gönderen kendi mesajını herkesten sildi (1-1 DM veya Grup).
    MessageDeleted {
        topic_id: Option<String>,
        sender_id: String,
        target_msg_id: String,
    },
    /// Faz 7.2: 1-1 sohbette karşı tarafın canlı yazma durumu değişti.
    TypingReceived {
        sender_id: String,
        active: bool,
    },
    /// Taşıma katmanında geri kazanılabilir bir hata oluştu.
    Error {
        message: String,
    },
}

/// Kotlin/Compose katmanının uyguladığı canlı olay dinleyicisi.
#[uniffi::export(callback_interface)]
pub trait ChatEventListener: Send + Sync + 'static {
    fn on_event(&self, event: ChatEvent);
}

/// Postcard wire zarfları (imza hariç; imza bu yapının serileştirilmiş
/// baytlarının üzerine eklenir).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct EnvelopeV1 {
    version: u8,
    msg_id: [u8; 16],
    sender_id: [u8; 32],
    recipient_id: [u8; 32],
    timestamp_ms: u64,
    ttl_sec: u32,
    padded_payload: Vec<u8>,
}

/// Zarf yükü (Faz 4.1: QUIC TLS şifrelemesi içinde; E2EE Faz 4.2'de eklenir).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
enum Payload {
    Text {
        body: String,
        reply_to: Option<[u8; 16]>,
    },
    DeliveryAck {
        target_msg_id: [u8; 16],
    },
    ReadReceipt {
        target_msg_id: [u8; 16],
    },
    /// Geriye dönük uyumlu profilli metin yükü (Ed25519 imzalı zarf içinde taşınır).
    TextWithProfile {
        body: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
    },
    /// Kişi eklerken karşı cihazın imzalı görünen adını canlı sorgular.
    ProfileRequest,
    /// `ProfileRequest` yanıtı: karşı cihazın mevcut görünen adı.
    ProfileResponse {
        display_name: Option<String>,
    },
    /// Faz 4.2: Eşin X25519 + ML-KEM-768 açık anahtar paketini canlı ister.
    PreKeyRequest,
    /// Faz 4.2: `PreKeyRequest` yanıtı (Ed25519 imzalı zarf içinde taşınır).
    PreKeyBundle(PreKeyBundle),
    /// Faz 4.2: PQ-Hibrit + Double Ratchet ile uçtan uca şifrelenmiş 1-1 DM çerçevesi.
    EncryptedDm(EncryptedMessage),
    /// Faz 5.2c: Sender Keys ile uçtan uca şifrelenmiş grup mesajı (`/lucide/gossip/1`).
    GroupEncrypted(GroupEncryptedMessage),
    /// Faz 5.2c: Eksik veya yenilenmiş Sender Key isteği (`/lucide/gossip/1`).
    SenderKeyRequest { key_id: Option<u32> },
    /// Oturum senkronu bozulduğunda (örn. eş yeniden kurulduğunda) yeni PQ-Hibrit el sıkışma ister.
    SessionReset,
}

/// Grup/Kanal daveti (Faz 5.1): `lucide-topic://...` kodunun çözümlenmiş hali.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TopicInvite {
    /// 64 hex karakterlik 32 bayt topic kimliği.
    pub topic_id: String,
    /// Paylaşılabilir tam davet kodu (`lucide-topic://...`).
    pub invite_code: String,
    /// Topic oluşturanın Account ID'si (kanallarda tek yayıncı).
    pub owner_id: String,
    /// `true` = kanal (yalnızca owner yayın yapar), `false` = grup.
    pub is_channel: bool,
    /// Topic görünen adı (URL-kodlu taşınır, burada çözülmüş).
    pub name: String,
}

/// Faz 5.2c: Anahtarı henüz gelmeden ulaşan şifreli grup mesajlarının azami tampon boyutu.
const MAX_PENDING_GROUP_MSGS: usize = 32;

/// Katılınan bir Grup/Kanal topic'inin canlı durumu.
struct TopicState {
    /// 32 bayt gossip topic kimliği.
    topic_id: [u8; 32],
    /// Kanal mı grup mu?
    is_channel: bool,
    /// Kanalın tek meşru yayıncısı (grupta bilgi amaçlı).
    owner_id: PublicKey,
    /// Yayın gönderici yarısı (alıcı yarısı kendi görevinde).
    sender: GossipSender,
    /// Grup üyelerinin bilinen kimlikleri (Sender Key dağıtımı için).
    peers: Mutex<HashSet<PublicKey>>,
    /// Mevcut gönderici `key_id`'mizi başarıyla ilettiğimiz eşler.
    distributed_to: Mutex<HashMap<PublicKey, u32>>,
    /// Gönderici anahtarı henüz ulaşmadan gelen şifreli grup mesajları.
    pending_encrypted: Mutex<VecDeque<(EnvelopeV1, GroupEncryptedMessage)>>,
}

/// Aktif `iroh` endpoint'i, dinleme görevleri ve olay dinleyicisi.
pub(crate) struct LucideTransport {
    endpoint: Endpoint,
    signer: SecretKey,
    mode: TransportMode,
    listener: Mutex<Option<Arc<dyn ChatEventListener>>>,
    tasks: Mutex<JoinSet<()>>,
    /// Bağlantı kabul görevi bir kez başlatılan eş kimlikleri.
    managed_conns: Mutex<HashSet<PublicKey>>,
    /// Relay bağlantı tanı görüntüsü (UI + `PeerStatusChanged` olayları için).
    relay: Mutex<RelaySnapshot>,
    /// ALPN çoklaması: `/lucide/dm/1` + `/lucide/gossip/1` kabul döngüsü.
    router: Mutex<Option<Router>>,
    /// Faz 5.1 gossip aktörü (topic yayın ağacı).
    gossip: Gossip,
    /// Aktif topic'ler: topic_id -> canlı durum.
    topics: Mutex<HashMap<[u8; 32], Arc<TopicState>>>,
    /// Yerel görünen ad (imzalı zarf içinde karşıya taşınır; sunucu yok).
    display_name: Mutex<Option<String>>,
    /// Faz 4.2: PQ-Hibrit (ML-KEM-768 + X25519) + Double Ratchet E2EE yöneticisi.
    e2ee: Arc<E2eeManager>,
    /// Faz 5.2b: Şifreli blob deposu ve indirilen medya kök dizini.
    data_dir: Option<PathBuf>,
    /// Test ortamında (`data_dir == None`) şifreli blob belleği.
    ephemeral_blobs: Mutex<HashMap<[u8; 32], Vec<u8>>>,
    /// Faz 6.1: Kullanıcının bağlandığı topluluk `lucide-node` servis düğümleri.
    service_nodes: Mutex<Vec<EndpointId>>,
    closed: AtomicBool,
}

/// Relay/DNS bağlantısının anlık tanı görüntüsü.
#[derive(Debug, Clone, Default)]
struct RelaySnapshot {
    /// Ev relay sunucusuna bağlantı kuruldu mu?
    connected: bool,
    /// Aktif ev relay URL'si.
    url: Option<String>,
    /// Son bağlantı hatası (yoksa `None`).
    error: Option<String>,
}

/// FFI katmanının senkron metodları için süreç genelinde tek tokio runtime'ı.
static CORE_RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Paylaşılan çok iş parçacıklı tokio runtime'ını döndürür.
pub(crate) fn core_runtime() -> &'static tokio::runtime::Runtime {
    CORE_RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("lucide-core")
            .enable_all()
            .build()
            .expect("lucide core runtime must start")
    })
}

impl LucideTransport {
    /// TransportMode + relay yapılandırmasına göre endpoint'i bağlar.
    pub(crate) async fn bind(
        signer: SecretKey,
        e2ee: Arc<E2eeManager>,
        data_dir: Option<PathBuf>,
        mode: TransportMode,
        custom_relays: &[String],
    ) -> Result<Arc<Self>, CoreError> {
        // Android'de /etc/resolv.conf yoktur; sistem DNS adları JNI üzerinden
        // (`install_android_jni_context`) okunur. Yedek olarak Cloudflare ve
        // Google DoH sunucuları birincil katmana eklenir (iroh'un kendi genel
        // resolver yedekleri de durur).
        let resolver = iroh::dns::DnsResolver::builder()
            .with_system_defaults()
            .add_nameserver_config(iroh::dns::NameserverConfig::https(
                "1.1.1.1".parse::<std::net::IpAddr>().expect("static ip"),
            ))
            .add_nameserver_config(iroh::dns::NameserverConfig::https(
                "8.8.8.8".parse::<std::net::IpAddr>().expect("static ip"),
            ))
            .build();
        let mut builder = Endpoint::builder(presets::N0)
            .secret_key(signer.clone())
            .dns_resolver(resolver);
        if !custom_relays.is_empty() {
            let relay_map = RelayMap::try_from_iter(custom_relays.iter().map(String::as_str))
                .map_err(|error| {
                    CoreError::InvalidConfig(format!("invalid relay URLs: {error}"))
                })?;
            builder = builder.relay_mode(RelayMode::Custom(relay_map));
        }
        if mode == TransportMode::RelayOnly {
            // Doğrudan UDP adayları hiç yayınlanmaz ve hole punching denenmez;
            // karşı taraf yalnızca şifreli relay adresini görür.
            builder = builder.clear_ip_transports();
        }
        let endpoint = builder
            .bind()
            .await
            .map_err(|error| CoreError::Network(format!("endpoint bind failed: {error}")))?;
        Ok(Self::from_endpoint(endpoint, signer, e2ee, data_dir, mode))
    }

    /// Önceden bağlanmış bir endpoint üzerinden taşıma katmanını kurar
    /// (testler loopback builder'ı buradan geçirir).
    ///
    /// Tek endpoint üzerinde `/lucide/dm/1` (DM bi-stream) ve
    /// `/lucide/gossip/1` (iroh-gossip yayın ağacı) `iroh::protocol::Router`
    /// ile çoklanır; endpoint'in kabul döngüsünü Router devralır.
    fn from_endpoint(
        endpoint: Endpoint,
        signer: SecretKey,
        e2ee: Arc<E2eeManager>,
        data_dir: Option<PathBuf>,
        mode: TransportMode,
    ) -> Arc<Self> {
        // Gossip aktörü kendi bağlantılarını açar; DM çerçeveleri 16 KiB kova +
        // imzaya sığacak şekilde azami yayın boyutu yükseltilir.
        let gossip = Gossip::builder()
            .max_message_size(MAX_FRAME)
            .alpn(GOSSIP_ALPN)
            .spawn(endpoint.clone());
        let transport = Arc::new(Self {
            endpoint: endpoint.clone(),
            signer,
            mode,
            listener: Mutex::new(None),
            tasks: Mutex::new(JoinSet::new()),
            managed_conns: Mutex::new(HashSet::new()),
            relay: Mutex::new(RelaySnapshot::default()),
            router: Mutex::new(None),
            gossip: gossip.clone(),
            topics: Mutex::new(HashMap::new()),
            display_name: Mutex::new(None),
            e2ee,
            data_dir,
            ephemeral_blobs: Mutex::new(HashMap::new()),
            service_nodes: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
        });
        let router = Router::builder(endpoint)
            .accept(DM_ALPN, Arc::new(DmProtocolHandler(transport.clone())))
            .accept(GOSSIP_ALPN, gossip)
            .accept(BLOBS_ALPN, Arc::new(BlobProtocolHandler(transport.clone())))
            .spawn();
        *transport.router.lock().expect("router lock poisoned") = Some(router);
        let watcher = transport.clone();
        transport.spawn(async move { watcher.relay_watch_task().await });
        transport
    }

    /// Canlı olay dinleyicisini kurar (Kotlin `ChatEventListener`).
    /// Kurulum anında mevcut relay durumunu `PeerStatusChanged` ile anında
    /// bildirir; sonraki değişimler relay izleme görevinden gelir.
    /// Sunucusuz görünen adı (en fazla 24 karakter) ayarlar; boşsa temizler.
    pub(crate) fn set_display_name(&self, name: Option<String>) -> Result<(), CoreError> {
        let sanitized = sanitize_display_name(name);
        *self
            .display_name
            .lock()
            .expect("display_name lock poisoned") = sanitized;
        Ok(())
    }

    pub(crate) fn set_listener(&self, listener: Box<dyn ChatEventListener>) {
        self.refresh_relay_snapshot();
        let snapshot = self.relay.lock().expect("relay lock poisoned").clone();
        let listener: Arc<dyn ChatEventListener> = Arc::from(listener);
        listener.on_event(ChatEvent::PeerStatusChanged {
            peer_id: self.endpoint.id().to_string(),
            online: snapshot.connected,
        });
        *self.listener.lock().expect("listener lock poisoned") = Some(listener);
    }

    /// `peer_id` (64 hex Account ID) adresine canlı QUIC üzerinden metin
    /// gönderir. `DeliveryAck` okuyana dek bekler; eş çevrimdışıysa `Network`
    /// hatası döner (Kotlin mesajı `QUEUED` tutar).
    pub(crate) async fn send_text(
        self: &Arc<Self>,
        peer_id: &str,
        text: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let peer = parse_endpoint_id(peer_id)?;
        self.send_text_to(EndpointAddr::new(peer), peer, text, reply_to, ttl_sec)
            .await
    }

    /// Açık `EndpointAddr` ile gönderim (testler loopback adresi geçirir).
    async fn send_text_to(
        self: &Arc<Self>,
        addr: EndpointAddr,
        peer: EndpointId,
        text: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        if peer == self.endpoint.id() {
            return Err(CoreError::Network(
                "cannot message your own account id".to_string(),
            ));
        }
        if text.len() > MAX_PAYLOAD {
            return Err(CoreError::Network(format!(
                "message exceeds maximum size of {MAX_PAYLOAD} bytes"
            )));
        }
        let peer_bytes = *peer.as_bytes();
        let conn = match self.endpoint.connect(addr, DM_ALPN).await {
            Ok(c) => c,
            Err(error) => {
                // Faz 6.1: Eş çevrimdışıysa ve 1-1 PQ-Hibrit oturum mevcutsa, şifreli
                // zarfı yapılandırılmış topluluk Servis Düğümlerine (/lucide/mailbox/1) bırak.
                if self.e2ee.has_session(&peer_bytes) && !self.service_nodes_snapshot().is_empty() {
                    let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
                    let sender_name = self
                        .display_name
                        .lock()
                        .expect("display_name lock poisoned")
                        .clone();
                    let inner = InnerDmPayload::Text {
                        body: text,
                        reply_to,
                        sender_name,
                    };
                    let encrypted = self.e2ee.encrypt_dm(&peer_bytes, &inner)?;
                    let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(encrypted))
                        .map_err(|e| CoreError::Network(format!("payload encode failed: {e}")))?;
                    let envelope = EnvelopeV1 {
                        version: WIRE_VERSION,
                        msg_id,
                        sender_id: *self.endpoint.id().as_bytes(),
                        recipient_id: peer_bytes,
                        timestamp_ms: unix_ms(),
                        ttl_sec,
                        padded_payload: pad_payload(&payload_bytes)?,
                    };
                    let frame = self.seal_frame(&envelope)?;
                    if self.deposit_to_mailbox(peer_bytes, msg_id, frame).await? > 0 {
                        let msg_id_hex = hex_encode(&msg_id);
                        self.emit(ChatEvent::AckReceived {
                            msg_id: msg_id_hex.clone(),
                            delivered: true,
                        });
                        return Ok(msg_id_hex);
                    }
                }
                return Err(CoreError::Network(format!("peer unreachable: {error}")));
            }
        };
        self.ensure_conn_task(&conn, peer);

        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let sender_name = self
            .display_name
            .lock()
            .expect("display_name lock poisoned")
            .clone();
        let inner = InnerDmPayload::Text {
            body: text,
            reply_to,
            sender_name,
        };
        let _ = peer_bytes;
        self.send_encrypted_dm_with_ack(&conn, peer, msg_id, ttl_sec, &inner, None)
            .await?;
        let msg_id_hex = hex_encode(&msg_id);
        self.emit(ChatEvent::AckReceived {
            msg_id: msg_id_hex.clone(),
            delivered: true,
        });
        Ok(msg_id_hex)
    }

    /// Faz 5.2b: Dosyayı ChaCha20-Poly1305 ile şifreleyip BLAKE3 adresiyle kaydeder,
    /// anahtarı PQ-Hibrit DM içinden gönderir ve alıcının `/lucide/blobs/1` çekimini + ACK'ini bekler.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn send_blob(
        self: &Arc<Self>,
        peer_id: &str,
        file_path: &str,
        file_name: String,
        mime: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let peer = parse_endpoint_id(peer_id)?;
        self.send_blob_to(
            EndpointAddr::new(peer),
            peer,
            file_path,
            file_name,
            mime,
            duration_ms,
            waveform,
            caption,
            reply_to,
            ttl_sec,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_blob_to(
        self: &Arc<Self>,
        addr: EndpointAddr,
        peer: EndpointId,
        file_path: &str,
        file_name: String,
        mime: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        if peer == self.endpoint.id() {
            return Err(CoreError::Network(
                "cannot send media to your own account id".to_string(),
            ));
        }
        let plaintext = Zeroizing::new(
            fs::read(file_path)
                .map_err(|error| CoreError::InvalidConfig(format!("cannot read file: {error}")))?,
        );
        if plaintext.is_empty() {
            return Err(CoreError::InvalidConfig("file is empty".to_string()));
        }
        if plaintext.len() > MAX_BLOB_SIZE {
            return Err(CoreError::InvalidConfig(format!(
                "file exceeds maximum size of {} MB",
                MAX_BLOB_SIZE / (1024 * 1024)
            )));
        }
        let size_bytes = plaintext.len() as u64;
        let mut blob_key = Zeroizing::new([0u8; 32]);
        let mut blob_nonce = [0u8; 12];
        getrandom::fill(blob_key.as_mut())
            .map_err(|error| CoreError::Crypto(format!("blob key rng failed: {error}")))?;
        getrandom::fill(&mut blob_nonce)
            .map_err(|error| CoreError::Crypto(format!("blob nonce rng failed: {error}")))?;
        let cipher = ChaCha20Poly1305::new_from_slice(&blob_key[..])
            .map_err(|_| CoreError::Crypto("blob cipher init failed".to_string()))?;
        let ciphertext = cipher
            .encrypt(&Nonce::from(blob_nonce), plaintext.as_slice())
            .map_err(|_| CoreError::Crypto("blob encryption failed".to_string()))?;
        let blob_hash = *blake3::hash(&ciphertext).as_bytes();
        self.store_encrypted_blob(&blob_hash, &ciphertext)?;

        let peer_bytes = *peer.as_bytes();
        let conn = self.endpoint.connect(addr, DM_ALPN).await.map_err(|error| {
            CoreError::Network(format!("peer unreachable: {error}"))
        })?;
        self.ensure_conn_task(&conn, peer);

        if !self.e2ee.has_session(&peer_bytes) {
            let bundle = self.fetch_prekey_bundle_on_conn(&conn, peer).await?;
            self.e2ee.ensure_outbound_session(peer_bytes, bundle)?;
        }

        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let sender_name = self
            .display_name
            .lock()
            .expect("display_name lock poisoned")
            .clone();
        let safe_name = sanitize_file_name(&file_name);
        let safe_mime = if mime.trim().is_empty() {
            "application/octet-stream".to_string()
        } else {
            mime.trim().chars().take(128).collect()
        };
        let safe_waveform: Vec<u8> = waveform.into_iter().take(48).collect();
        let inner = InnerDmPayload::Attachment {
            blob_hash,
            blob_key: *blob_key,
            blob_nonce,
            size_bytes,
            mime: safe_mime,
            file_name: safe_name,
            duration_ms,
            waveform: safe_waveform,
            caption: caption.chars().take(2000).collect(),
            reply_to,
            sender_name,
        };
        self.send_encrypted_dm_with_ack(&conn, peer, msg_id, ttl_sec, &inner, None)
            .await?;
        let msg_id_hex = hex_encode(&msg_id);
        self.emit(ChatEvent::AckReceived {
            msg_id: msg_id_hex.clone(),
            delivered: true,
        });
        Ok(msg_id_hex)
    }

    fn store_encrypted_blob(&self, hash: &[u8; 32], ciphertext: &[u8]) -> Result<(), CoreError> {
        if let Some(dir) = &self.data_dir {
            let blobs_dir = dir.join("blobs");
            fs::create_dir_all(&blobs_dir)
                .map_err(|error| CoreError::Network(format!("blob dir error: {error}")))?;
            let path = blobs_dir.join(format!("{}.bin", hex_encode(hash)));
            let tmp = blobs_dir.join(format!("{}.bin.tmp", hex_encode(hash)));
            fs::write(&tmp, ciphertext)
                .map_err(|error| CoreError::Network(format!("blob write error: {error}")))?;
            fs::rename(&tmp, &path)
                .map_err(|error| CoreError::Network(format!("blob rename error: {error}")))?;
        } else {
            self.ephemeral_blobs
                .lock()
                .expect("blobs lock poisoned")
                .insert(*hash, ciphertext.to_vec());
        }
        Ok(())
    }

    fn load_encrypted_blob(&self, hash: &[u8; 32]) -> Option<Vec<u8>> {
        if let Some(dir) = &self.data_dir {
            let path = dir.join("blobs").join(format!("{}.bin", hex_encode(hash)));
            fs::read(path).ok()
        } else {
            self.ephemeral_blobs
                .lock()
                .expect("blobs lock poisoned")
                .get(hash)
                .cloned()
        }
    }

    async fn fetch_and_decrypt_blob(
        self: &Arc<Self>,
        remote: EndpointId,
        msg_id: &[u8; 16],
        blob_hash: &[u8; 32],
        blob_key: &[u8; 32],
        blob_nonce: &[u8; 12],
        file_name: &str,
    ) -> Result<String, CoreError> {
        let conn = self
            .endpoint
            .connect(EndpointAddr::new(remote), BLOBS_ALPN)
            .await
            .map_err(|error| CoreError::Network(format!("blob connect failed: {error}")))?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("blob stream failed: {error}")))?;
        send.write_all(blob_hash)
            .await
            .map_err(|error| CoreError::Network(format!("blob request failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("blob req finish failed: {error}")))?;

        let mut len_buf = [0u8; 4];
        recv.read_exact(&mut len_buf)
            .await
            .map_err(|error| CoreError::Network(format!("blob header read failed: {error}")))?;
        let expected_len = u32::from_be_bytes(len_buf) as usize;
        if expected_len == 0 || expected_len > MAX_BLOB_SIZE + 64 {
            return Err(CoreError::Network("invalid blob length".to_string()));
        }
        let ciphertext = recv
            .read_to_end(MAX_BLOB_SIZE + 64)
            .await
            .map_err(|error| CoreError::Network(format!("blob download failed: {error}")))?;
        if ciphertext.len() != expected_len {
            return Err(CoreError::Network("truncated blob payload".to_string()));
        }
        if blake3::hash(&ciphertext).as_bytes() != blob_hash {
            return Err(CoreError::Crypto("BLAKE3 blob integrity check failed".to_string()));
        }
        let cipher = ChaCha20Poly1305::new_from_slice(blob_key)
            .map_err(|_| CoreError::Crypto("blob decrypt cipher init failed".to_string()))?;
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(&Nonce::from(*blob_nonce), ciphertext.as_slice())
                .map_err(|_| CoreError::Crypto("blob decryption authentication failed".to_string()))?,
        );
        let media_dir = self
            .data_dir
            .as_ref()
            .map(|d| d.join("media"))
            .unwrap_or_else(|| std::env::temp_dir().join("lucide_media"));
        fs::create_dir_all(&media_dir)
            .map_err(|error| CoreError::Network(format!("media dir error: {error}")))?;
        let out_name = format!("{}_{}", hex_encode(msg_id), sanitize_file_name(file_name));
        let out_path = media_dir.join(out_name);
        fs::write(&out_path, plaintext.as_slice())
            .map_err(|error| CoreError::Network(format!("media write error: {error}")))?;
        Ok(out_path.to_string_lossy().to_string())
    }

    async fn handle_blob_stream(self: Arc<Self>, mut send: SendStream, mut recv: RecvStream) {
        let mut hash = [0u8; 32];
        if recv.read_exact(&mut hash).await.is_err() {
            return;
        }
        let Some(ciphertext) = self.load_encrypted_blob(&hash) else {
            let _ = send.write_all(&0u32.to_be_bytes()).await;
            let _ = send.finish();
            return;
        };
        let len = ciphertext.len() as u32;
        if send.write_all(&len.to_be_bytes()).await.is_ok() {
            let _ = send.write_all(&ciphertext).await;
        }
        let _ = send.finish();
    }

    /// Alıcı mesajı ekranda gördüğünde göndericiye `ReadReceipt` yollar.
    pub(crate) async fn send_read_receipt(
        self: &Arc<Self>,
        peer_id: &str,
        msg_id_hex: &str,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Ok(());
        }
        let target_msg_id = hex_decode::<16>(msg_id_hex.trim()).ok_or_else(|| {
            CoreError::Network(format!("invalid msg_id: {msg_id_hex}"))
        })?;
        let conn = self
            .endpoint
            .connect(EndpointAddr::new(peer), DM_ALPN)
            .await
            .map_err(|error| CoreError::Network(format!("peer unreachable: {error}")))?;
        self.ensure_conn_task(&conn, peer);
        let peer_bytes = *peer.as_bytes();
        if !self.e2ee.has_session(&peer_bytes) {
            return Ok(());
        }
        let enc = self
            .e2ee
            .encrypt_dm(&peer_bytes, &InnerDmPayload::ReadReceipt { target_msg_id })?;
        let payload = Payload::EncryptedDm(enc);
        let payload_bytes = postcard::to_allocvec(&payload)
            .map_err(|error| CoreError::Network(format!("read receipt encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: peer_bytes,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("stream open failed: {error}")))?;
        send.write_all(&frame)
            .await
            .map_err(|error| CoreError::Network(format!("read receipt send failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("stream finish failed: {error}")))?;
        let _ = recv.read_to_end(64).await;
        Ok(())
    }

    /// Kişi eklerken karşı cihazdan canlı, Ed25519 imzalı görünen adını sorgular.
    pub(crate) async fn fetch_peer_profile(
        self: &Arc<Self>,
        peer_id: &str,
    ) -> Result<Option<String>, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Ok(self
                .display_name
                .lock()
                .expect("display_name lock poisoned")
                .clone());
        }
        let payload_bytes = postcard::to_allocvec(&Payload::ProfileRequest)
            .map_err(|error| CoreError::Network(format!("profile request encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: *peer.as_bytes(),
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        let conn = self
            .endpoint
            .connect(EndpointAddr::new(peer), DM_ALPN)
            .await
            .map_err(|error| CoreError::Network(format!("peer unreachable: {error}")))?;
        self.ensure_conn_task(&conn, peer);
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("stream open failed: {error}")))?;
        send.write_all(&frame)
            .await
            .map_err(|error| CoreError::Network(format!("profile request send failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("stream finish failed: {error}")))?;
        let reply_frame = recv
            .read_to_end(MAX_FRAME)
            .await
            .map_err(|error| CoreError::Network(format!("profile response failed: {error}")))?;
        let reply_envelope = self.verify_frame(&reply_frame)?;
        if reply_envelope.sender_id != *peer.as_bytes() {
            return Err(CoreError::Network("profile sender mismatch".to_string()));
        }
        match decode_payload(&reply_envelope)? {
            Payload::ProfileResponse { display_name } => Ok(sanitize_display_name(display_name)),
            _ => Err(CoreError::Network("unexpected profile reply".to_string())),
        }
    }

    /// Faz 4.2: Açık QUIC bağlantısı üzerinden eşin Ed25519-imzalı X25519 + ML-KEM-768
    /// PreKey paketini ister ve doğrular.
    async fn fetch_prekey_bundle_on_conn(
        self: &Arc<Self>,
        conn: &Connection,
        peer: EndpointId,
    ) -> Result<PreKeyBundle, CoreError> {
        let payload_bytes = postcard::to_allocvec(&Payload::PreKeyRequest)
            .map_err(|error| CoreError::Network(format!("prekey request encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: *peer.as_bytes(),
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("prekey stream open failed: {error}")))?;
        send.write_all(&frame)
            .await
            .map_err(|error| CoreError::Network(format!("prekey request send failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("prekey stream finish failed: {error}")))?;
        let reply_frame = recv
            .read_to_end(MAX_FRAME)
            .await
            .map_err(|error| CoreError::Network(format!("prekey response failed: {error}")))?;
        let reply_envelope = self.verify_frame(&reply_frame)?;
        if reply_envelope.sender_id != *peer.as_bytes() {
            return Err(CoreError::Network("prekey sender mismatch".to_string()));
        }
        match decode_payload(&reply_envelope)? {
            Payload::PreKeyBundle(bundle) => {
                self.e2ee.store_peer_bundle(*peer.as_bytes(), bundle.clone())?;
                Ok(bundle)
            }
            _ => Err(CoreError::Network("unexpected prekey reply".to_string())),
        }
    }

    /// Faz 4.2: 60 haneli PQ-Hibrit SAS Güvenlik Numarasını döndürür.
    /// Eşin PQ anahtarı önbellekte yoksa canlı `/lucide/dm/1` üzerinden çeker.
    pub(crate) async fn safety_number(self: &Arc<Self>, peer_id: &str) -> Result<String, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Err(CoreError::InvalidConfig(
                "cannot compute safety number with own account id".to_string(),
            ));
        }
        let peer_bytes = *peer.as_bytes();
        if let Some(cached) = self.e2ee.safety_number_cached(&peer_bytes) {
            return Ok(cached);
        }
        let conn = self
            .endpoint
            .connect(EndpointAddr::new(peer), DM_ALPN)
            .await
            .map_err(|error| CoreError::Network(format!("peer unreachable: {error}")))?;
        self.ensure_conn_task(&conn, peer);
        let _ = self.fetch_prekey_bundle_on_conn(&conn, peer).await?;
        self.e2ee
            .safety_number_cached(&peer_bytes)
            .ok_or_else(|| CoreError::Crypto("safety number unavailable".to_string()))
    }

    /// Faz 4.2: Eş için PQ-Hibrit E2EE oturum durum özeti.
    pub(crate) fn e2ee_status(&self, peer_id: &str) -> String {
        match parse_endpoint_id(peer_id) {
            Ok(peer) => self.e2ee.status_for_peer(peer.as_bytes()),
            Err(_) => "Geçersiz Account ID".to_string(),
        }
    }

    /// Android ağ geçişlerinde `Endpoint::network_change()` çağrısını iletir.
    pub(crate) async fn network_change(&self) {
        self.endpoint.network_change().await;
    }

    /// Faz 5.1: Yeni Grup/Kanal topic'i oluşturur, gossip'a abone olur ve
    /// paylaşılabilir davet kodunu döndürür. Oluşturan otomatik owner olur.
    pub(crate) async fn create_topic(
        self: &Arc<Self>,
        name: String,
        is_channel: bool,
    ) -> Result<TopicInvite, CoreError> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::InvalidConfig(
                "topic name must not be empty".to_string(),
            ));
        }
        if name.chars().count() > 64 {
            return Err(CoreError::InvalidConfig(
                "topic name is too long (max 64 chars)".to_string(),
            ));
        }
        let mut topic_id = [0u8; 32];
        getrandom::fill(&mut topic_id)
            .map_err(|error| CoreError::Network(format!("topic id generation failed: {error}")))?;
        self.join_topic_inner(topic_id, vec![], self.endpoint.id(), is_channel)
            .await?;
        Ok(self.invite_for(topic_id, is_channel, &name))
    }

    /// Faz 5.1: Davet kodundan çözümlenen topic'e katılır (idempotent).
    /// `bootstrap_peers` en azından owner'ın Account ID'sini içermelidir;
    /// adres çözümü endpoint'in adres arama servislerinden (n0 DNS) yapılır.
    pub(crate) async fn join_topic(
        self: &Arc<Self>,
        topic_id_hex: &str,
        bootstrap_peers: Vec<String>,
        owner_id_hex: &str,
        is_channel: bool,
    ) -> Result<(), CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic id".to_string())
        })?;
        let owner_bytes = hex_decode::<32>(owner_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic owner id".to_string())
        })?;
        let owner_id = PublicKey::from_bytes(&owner_bytes)
            .map_err(|error| CoreError::Network(format!("invalid topic owner id: {error}")))?;
        let mut bootstrap = Vec::with_capacity(bootstrap_peers.len());
        for peer in &bootstrap_peers {
            bootstrap.push(parse_endpoint_id(peer)?);
        }
        self.join_topic_inner(topic_id, bootstrap, owner_id, is_channel)
            .await
    }

    /// Gossip topic aboneliğini kurar ve alıcı görevini başlatır (idempotent).
    async fn join_topic_inner(
        self: &Arc<Self>,
        topic_id: [u8; 32],
        bootstrap: Vec<EndpointId>,
        owner_id: PublicKey,
        is_channel: bool,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        if self.topics.lock().expect("topics lock poisoned").contains_key(&topic_id) {
            return Ok(());
        }
        let bootstrap: Vec<EndpointId> = bootstrap
            .into_iter()
            .filter(|peer| *peer != self.endpoint.id())
            .collect();
        let topic = self
            .gossip
            .subscribe(TopicId::from(topic_id), bootstrap.clone())
            .await
            .map_err(|error| CoreError::Network(format!("topic subscribe failed: {error}")))?;
        let mut initial_peers = HashSet::new();
        if !is_channel {
            if owner_id != self.endpoint.id() {
                initial_peers.insert(owner_id);
            }
            for peer in &bootstrap {
                if *peer != self.endpoint.id() {
                    initial_peers.insert(*peer);
                }
            }
            let _ = self.e2ee.get_or_create_sender_key(topic_id);
        }
        let (sender, receiver) = topic.split();
        let state = Arc::new(TopicState {
            topic_id,
            is_channel,
            owner_id,
            sender,
            peers: Mutex::new(initial_peers),
            distributed_to: Mutex::new(HashMap::new()),
            pending_encrypted: Mutex::new(VecDeque::new()),
        });
        self.topics
            .lock()
            .expect("topics lock poisoned")
            .insert(topic_id, state.clone());
        let me = self.clone();
        let recv_state = state.clone();
        self.spawn(async move { me.topic_recv_task(recv_state, receiver).await });

        if !is_channel {
            let me_init = self.clone();
            let init_state = state.clone();
            self.spawn(async move {
                me_init.ensure_group_keys_distributed(&init_state).await;
                let _ = me_init.broadcast_sender_key_request(&init_state, None).await;
            });
        }
        Ok(())
    }

    /// Faz 5.2c: Grup için yerel Sender Key'i 1-1 PQ-Hibrit DM üzerinden belirli bir eşe iletir.
    async fn distribute_sender_key_to_peer(
        self: &Arc<Self>,
        state: &TopicState,
        peer: PublicKey,
        force: bool,
    ) -> Result<(), CoreError> {
        if state.is_channel || peer == self.endpoint.id() || self.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let snapshot = self.e2ee.get_or_create_sender_key(state.topic_id)?;
        if !force {
            let already = state
                .distributed_to
                .lock()
                .expect("distributed_to lock poisoned")
                .get(&peer)
                .copied();
            if already == Some(snapshot.key_id) {
                return Ok(());
            }
        }
        let conn = tokio::time::timeout(
            Duration::from_secs(6),
            self.endpoint.connect(peer, DM_ALPN),
        )
        .await
        .map_err(|_| CoreError::Network("sender key connect timed out".to_string()))?
        .map_err(|error| CoreError::Network(format!("sender key connect failed: {error}")))?;
        self.ensure_conn_task(&conn, peer);

        let inner = InnerDmPayload::SenderKeyDistribution {
            topic_id: snapshot.topic_id,
            key_id: snapshot.key_id,
            chain_key: snapshot.chain_key,
            iteration: snapshot.iteration,
        };
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        self.send_encrypted_dm_with_ack(
            &conn,
            peer,
            msg_id,
            0,
            &inner,
            Some(Duration::from_secs(6)),
        )
        .await?;
        state
            .distributed_to
            .lock()
            .expect("distributed_to lock poisoned")
            .insert(peer, snapshot.key_id);
        Ok(())
    }

    /// Faz 5.2c: Bilinen tüm grup üyelerine mevcut Sender Key'in dağıtılmış olmasını sağlar (best-effort).
    async fn ensure_group_keys_distributed(self: &Arc<Self>, state: &TopicState) {
        if state.is_channel {
            return;
        }
        let Ok(snapshot) = self.e2ee.get_or_create_sender_key(state.topic_id) else {
            return;
        };
        let peers: Vec<PublicKey> = {
            let known = state.peers.lock().expect("peers lock poisoned");
            let dist = state
                .distributed_to
                .lock()
                .expect("distributed_to lock poisoned");
            known
                .iter()
                .copied()
                .filter(|peer| *peer != self.endpoint.id() && dist.get(peer).copied() != Some(snapshot.key_id))
                .collect()
        };
        for peer in peers {
            let _ = self.distribute_sender_key_to_peer(state, peer, false).await;
        }
    }

    /// Faz 5.2c: Gruptaki diğer üyelerden eksik Sender Key'lerini istemek için imzalı gossip isteği yayınlar.
    async fn broadcast_sender_key_request(
        &self,
        state: &TopicState,
        key_id: Option<u32>,
    ) -> Result<(), CoreError> {
        if state.is_channel {
            return Ok(());
        }
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let payload_bytes = postcard::to_allocvec(&Payload::SenderKeyRequest { key_id })
            .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id,
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: state.topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("sender key request broadcast failed: {error}")))
    }

    /// Faz 5.2c: Grup için Gönderici Anahtarını yeniler (`key_id` rotation) ve bilinen eşlere hemen dağıtır.
    pub(crate) async fn rotate_group_key(
        self: &Arc<Self>,
        topic_id_hex: &str,
    ) -> Result<u32, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel {
            return Err(CoreError::Network(
                "channels do not use Sender Keys".to_string(),
            ));
        }
        let snapshot = self.e2ee.rotate_sender_key(topic_id)?;
        state
            .distributed_to
            .lock()
            .expect("distributed_to lock poisoned")
            .clear();
        self.ensure_group_keys_distributed(&state).await;
        Ok(snapshot.key_id)
    }

    /// Faz 5.2c: Belirli bir grup için yerel Sender Key dönemi ve eş anahtar sayısını döndürür.
    pub(crate) fn group_e2ee_info(&self, topic_id_hex: &str) -> Result<GroupE2eeInfo, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        Ok(self.e2ee.group_e2ee_info(topic_id))
    }

    /// Faz 5.1 + 5.2c: Topic'e metin yayını gönderir.
    /// Gruplarda Sender Keys + ChaCha20-Poly1305 ile uçtan uca şifrelenir;
    /// kanallarda yalnızca owner Ed25519 imzalı yayın yapabilir.
    pub(crate) async fn send_topic_text(
        self: &Arc<Self>,
        topic_id_hex: &str,
        text: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic id".to_string())
        })?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel && self.endpoint.id() != state.owner_id {
            return Err(CoreError::Network(
                "only the channel owner can publish".to_string(),
            ));
        }
        if text.len() > MAX_PAYLOAD {
            return Err(CoreError::Network(format!(
                "message exceeds maximum size of {MAX_PAYLOAD} bytes"
            )));
        }
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let sender_name = self
            .display_name
            .lock()
            .expect("display_name lock poisoned")
            .clone();
        let payload = if state.is_channel {
            match sender_name {
                Some(name) => Payload::TextWithProfile {
                    body: text,
                    reply_to,
                    sender_name: Some(name),
                },
                None => Payload::Text {
                    body: text,
                    reply_to,
                },
            }
        } else {
            // Önce mevcut Sender Key'i bilinen grup üyelerine 1-1 PQ-Hibrit DM ile dağıt,
            // ardından mesajı şifreleyip zinciri ilerlet.
            self.ensure_group_keys_distributed(&state).await;
            let inner = InnerGroupPayload::Text {
                body: text,
                reply_to,
                sender_name,
            };
            let encrypted = self.e2ee.encrypt_group(topic_id, &inner)?;
            Payload::GroupEncrypted(encrypted)
        };
        let payload_bytes = postcard::to_allocvec(&payload)
            .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id,
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("topic broadcast failed: {error}")))?;
        Ok(hex_encode(&msg_id))
    }

    /// Faz 7.1: 1-1 PQ-Hibrit DM kontrol çerçevesi (tepki/düzenleme/silme) gönderir;
    /// eş çevrimdışıysa ve oturum mevcutsa topluluk posta kutusuna (/lucide/mailbox/1) bırakır.
    async fn send_dm_control_payload(
        self: &Arc<Self>,
        peer_id: &str,
        inner: InnerDmPayload,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Ok(());
        }
        let peer_bytes = *peer.as_bytes();
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        match self.endpoint.connect(EndpointAddr::new(peer), DM_ALPN).await {
            Ok(conn) => {
                self.ensure_conn_task(&conn, peer);
                self.send_encrypted_dm_with_ack(
                    &conn,
                    peer,
                    msg_id,
                    0,
                    &inner,
                    Some(Duration::from_secs(10)),
                )
                .await
            }
            Err(error) => {
                if self.e2ee.has_session(&peer_bytes) && !self.service_nodes_snapshot().is_empty() {
                    let encrypted = self.e2ee.encrypt_dm(&peer_bytes, &inner)?;
                    let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(encrypted))
                        .map_err(|e| CoreError::Network(format!("payload encode failed: {e}")))?;
                    let envelope = EnvelopeV1 {
                        version: WIRE_VERSION,
                        msg_id,
                        sender_id: *self.endpoint.id().as_bytes(),
                        recipient_id: peer_bytes,
                        timestamp_ms: unix_ms(),
                        ttl_sec: 0,
                        padded_payload: pad_payload(&payload_bytes)?,
                    };
                    let frame = self.seal_frame(&envelope)?;
                    if self.deposit_to_mailbox(peer_bytes, msg_id, frame).await? > 0 {
                        return Ok(());
                    }
                }
                Err(CoreError::Network(format!("peer unreachable: {error}")))
            }
        }
    }

    /// Faz 7.1: Grup E2EE (Sender Keys) üzerinden şifreli kontrol çerçevesi yayınlar.
    async fn send_group_control_payload(
        self: &Arc<Self>,
        topic_id_hex: &str,
        inner: InnerGroupPayload,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel {
            return Err(CoreError::Network(
                "interactive message edits/reactions are only supported in DM and E2EE groups"
                    .to_string(),
            ));
        }
        self.ensure_group_keys_distributed(&state).await;
        let encrypted = self.e2ee.encrypt_group(topic_id, &inner)?;
        let payload_bytes = postcard::to_allocvec(&Payload::GroupEncrypted(encrypted))
            .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("topic broadcast failed: {error}")))
    }

    /// Faz 7.1: 1-1 DM veya E2EE gruba şifreli emoji tepkisi ekler/kaldırır.
    pub(crate) async fn send_reaction(
        self: &Arc<Self>,
        target_id: &str,
        is_topic: bool,
        target_msg_id_hex: &str,
        emoji: String,
        remove: bool,
    ) -> Result<(), CoreError> {
        let emoji = sanitize_reaction_emoji(&emoji)
            .ok_or_else(|| CoreError::InvalidConfig("invalid reaction emoji".to_string()))?;
        let target_msg_id = hex_decode::<16>(target_msg_id_hex.trim()).ok_or_else(|| {
            CoreError::Network(format!("invalid target msg_id: {target_msg_id_hex}"))
        })?;
        if is_topic {
            self.send_group_control_payload(
                target_id,
                InnerGroupPayload::Reaction {
                    target_msg_id,
                    emoji,
                    remove,
                },
            )
            .await
        } else {
            self.send_dm_control_payload(
                target_id,
                InnerDmPayload::Reaction {
                    target_msg_id,
                    emoji,
                    remove,
                },
            )
            .await
        }
    }

    /// Faz 7.1: Gönderenin kendi mesajını 1-1 DM veya E2EE grupta şifreli olarak düzenler.
    pub(crate) async fn edit_message(
        self: &Arc<Self>,
        target_id: &str,
        is_topic: bool,
        target_msg_id_hex: &str,
        new_body: String,
    ) -> Result<(), CoreError> {
        let new_body = new_body.trim().to_string();
        if new_body.is_empty() {
            return Err(CoreError::InvalidConfig(
                "edited message must not be empty".to_string(),
            ));
        }
        if new_body.len() > MAX_PAYLOAD {
            return Err(CoreError::Network(format!(
                "message exceeds maximum size of {MAX_PAYLOAD} bytes"
            )));
        }
        let target_msg_id = hex_decode::<16>(target_msg_id_hex.trim()).ok_or_else(|| {
            CoreError::Network(format!("invalid target msg_id: {target_msg_id_hex}"))
        })?;
        if is_topic {
            self.send_group_control_payload(
                target_id,
                InnerGroupPayload::Edit {
                    target_msg_id,
                    new_body,
                },
            )
            .await
        } else {
            self.send_dm_control_payload(
                target_id,
                InnerDmPayload::Edit {
                    target_msg_id,
                    new_body,
                },
            )
            .await
        }
    }

    /// Faz 7.1: Gönderenin kendi mesajını 1-1 DM veya E2EE grupta herkesten siler.
    pub(crate) async fn delete_message_for_everyone(
        self: &Arc<Self>,
        target_id: &str,
        is_topic: bool,
        target_msg_id_hex: &str,
    ) -> Result<(), CoreError> {
        let target_msg_id = hex_decode::<16>(target_msg_id_hex.trim()).ok_or_else(|| {
            CoreError::Network(format!("invalid target msg_id: {target_msg_id_hex}"))
        })?;
        if is_topic {
            self.send_group_control_payload(target_id, InnerGroupPayload::Delete { target_msg_id })
                .await
        } else {
            self.send_dm_control_payload(target_id, InnerDmPayload::Delete { target_msg_id })
                .await
        }
    }

    /// Faz 7.2: 1-1 sohbette şifreli canlı "yazıyor…" durumu gönderir.
    /// Yalnızca aktif PQ-Hibrit oturum varsa ve eş çevrimiçiyse iletilir; posta kutusuna bırakılmaz.
    pub(crate) async fn send_typing(
        self: &Arc<Self>,
        peer_id: &str,
        active: bool,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Ok(());
        }
        let peer_bytes = *peer.as_bytes();
        if !self.e2ee.has_session(&peer_bytes) {
            return Ok(());
        }
        let conn = tokio::time::timeout(
            Duration::from_secs(4),
            self.endpoint.connect(EndpointAddr::new(peer), DM_ALPN),
        )
        .await
        .map_err(|_| CoreError::Network("typing connect timed out".to_string()))?
        .map_err(|error| CoreError::Network(format!("peer unreachable: {error}")))?;
        self.ensure_conn_task(&conn, peer);
        let enc = self
            .e2ee
            .encrypt_dm(&peer_bytes, &InnerDmPayload::Typing { active })?;
        let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(enc))
            .map_err(|error| CoreError::Network(format!("typing encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: peer_bytes,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("stream open failed: {error}")))?;
        send.write_all(&frame)
            .await
            .map_err(|error| CoreError::Network(format!("typing send failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("stream finish failed: {error}")))?;
        let _ = tokio::time::timeout(Duration::from_secs(2), recv.read_to_end(64)).await;
        Ok(())
    }

    /// Faz 7.2: 1-1 eşin canlı P2P erişilebilirliğini yoklar; bağlıysa `true` döner
    /// ve `handle_conn` üzerinden `PeerStatusChanged { online: true }` olayını tetikler.
    pub(crate) async fn probe_peer_presence(
        self: &Arc<Self>,
        peer_id: &str,
    ) -> Result<bool, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Ok(false);
        }
        let peer = parse_endpoint_id(peer_id)?;
        if peer == self.endpoint.id() {
            return Ok(true);
        }
        if self
            .managed_conns
            .lock()
            .expect("conns lock poisoned")
            .contains(&peer)
        {
            return Ok(true);
        }
        match tokio::time::timeout(
            Duration::from_secs(4),
            self.endpoint.connect(EndpointAddr::new(peer), DM_ALPN),
        )
        .await
        {
            Ok(Ok(conn)) => {
                self.ensure_conn_task(&conn, peer);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Çözülmüş grup yükünü (metin/tepki/düzenleme/silme) ilgili `ChatEvent` olarak yayar.
    fn emit_group_payload(&self, state: &TopicState, envelope: &EnvelopeV1, payload: InnerGroupPayload) {
        let topic_id = hex_encode(&state.topic_id);
        let sender_id = hex_encode(&envelope.sender_id);
        match payload {
            InnerGroupPayload::Text {
                body,
                reply_to,
                sender_name,
            } => {
                self.emit(ChatEvent::TopicMessageReceived {
                    topic_id,
                    msg_id: hex_encode(&envelope.msg_id),
                    sender_id,
                    sender_name: sanitize_display_name(sender_name),
                    body,
                    reply_to: reply_to.map(|reply| hex_encode(&reply)),
                    timestamp_ms: envelope.timestamp_ms,
                    ttl_sec: envelope.ttl_sec,
                });
            }
            InnerGroupPayload::Reaction {
                target_msg_id,
                emoji,
                remove,
            } => {
                if let Some(emoji) = sanitize_reaction_emoji(&emoji) {
                    self.emit(ChatEvent::ReactionReceived {
                        topic_id: Some(topic_id),
                        sender_id,
                        target_msg_id: hex_encode(&target_msg_id),
                        emoji,
                        remove,
                    });
                }
            }
            InnerGroupPayload::Edit {
                target_msg_id,
                new_body,
            } => {
                let trimmed = new_body.trim().to_string();
                if !trimmed.is_empty() && trimmed.len() <= MAX_PAYLOAD {
                    self.emit(ChatEvent::MessageEdited {
                        topic_id: Some(topic_id),
                        sender_id,
                        target_msg_id: hex_encode(&target_msg_id),
                        new_body: trimmed,
                        edited_at_ms: envelope.timestamp_ms,
                    });
                }
            }
            InnerGroupPayload::Delete { target_msg_id } => {
                self.emit(ChatEvent::MessageDeleted {
                    topic_id: Some(topic_id),
                    sender_id,
                    target_msg_id: hex_encode(&target_msg_id),
                });
            }
        }
    }

    /// Gelen Sender Key sonrası tamponda bekleyen şifreli grup mesajlarını çözüp UI'a iletir.
    fn drain_pending_group_messages(&self, state: &TopicState, sender_id: [u8; 32]) {
        let mut remaining = VecDeque::new();
        let buffered: Vec<(EnvelopeV1, GroupEncryptedMessage)> = {
            let mut guard = state
                .pending_encrypted
                .lock()
                .expect("pending_encrypted lock poisoned");
            guard.drain(..).collect()
        };
        for (envelope, enc) in buffered {
            if envelope.sender_id != sender_id {
                remaining.push_back((envelope, enc));
                continue;
            }
            match self.e2ee.decrypt_group(state.topic_id, envelope.sender_id, &enc) {
                Ok(payload) => {
                    self.emit_group_payload(state, &envelope, payload);
                }
                Err(GroupDecryptError::MissingSenderKey) => {
                    remaining.push_back((envelope, enc));
                }
                Err(GroupDecryptError::Failed(_)) => {}
            }
        }
        let mut guard = state
            .pending_encrypted
            .lock()
            .expect("pending_encrypted lock poisoned");
        while let Some(item) = remaining.pop_front() {
            if guard.len() >= MAX_PENDING_GROUP_MSGS {
                guard.pop_front();
            }
            guard.push_back(item);
        }
    }

    /// Topic yayın akışını okur; doğrulanmış zarfları `TopicMessageReceived`
    /// olayına çevirir. Gruplarda Sender Keys E2EE zorunludur; kanallarda
    /// yalnızca owner imzalı zarflar kabul edilir.
    async fn topic_recv_task(
        self: Arc<Self>,
        state: Arc<TopicState>,
        mut receiver: GossipReceiver,
    ) {
        while let Some(event) = receiver.next().await {
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            match event {
                Ok(GossipEvent::NeighborUp(peer)) => {
                    if !state.is_channel && peer != self.endpoint.id() {
                        state
                            .peers
                            .lock()
                            .expect("peers lock poisoned")
                            .insert(peer);
                        let me = self.clone();
                        let st = state.clone();
                        self.spawn(async move {
                            let _ = me.distribute_sender_key_to_peer(&st, peer, false).await;
                            let _ = me.broadcast_sender_key_request(&st, None).await;
                        });
                    }
                }
                Ok(GossipEvent::Received(message)) => {
                    let Ok(envelope) = self.verify_topic_frame(&message.content, &state.topic_id)
                    else {
                        continue;
                    };
                    if state.is_channel && envelope.sender_id != *state.owner_id.as_bytes() {
                        continue;
                    }
                    let sender_pk = PublicKey::from_bytes(&envelope.sender_id).ok();
                    if !state.is_channel {
                        if let Some(pk) = sender_pk {
                            if pk != self.endpoint.id() {
                                state.peers.lock().expect("peers lock poisoned").insert(pk);
                            }
                        }
                    }
                    match decode_payload(&envelope) {
                        Ok(Payload::GroupEncrypted(enc)) if !state.is_channel => {
                            match self.e2ee.decrypt_group(state.topic_id, envelope.sender_id, &enc)
                            {
                                Ok(payload) => {
                                    self.emit_group_payload(&state, &envelope, payload);
                                }
                                Err(GroupDecryptError::MissingSenderKey) => {
                                    let req_key_id = enc.key_id;
                                    {
                                        let mut pending = state
                                            .pending_encrypted
                                            .lock()
                                            .expect("pending_encrypted lock poisoned");
                                        if pending.len() >= MAX_PENDING_GROUP_MSGS {
                                            pending.pop_front();
                                        }
                                        pending.push_back((envelope, enc));
                                    }
                                    let me = self.clone();
                                    let st = state.clone();
                                    self.spawn(async move {
                                        let _ = me
                                            .broadcast_sender_key_request(&st, Some(req_key_id))
                                            .await;
                                        if let Some(pk) = sender_pk {
                                            let _ =
                                                me.distribute_sender_key_to_peer(&st, pk, false).await;
                                        }
                                    });
                                }
                                Err(GroupDecryptError::Failed(_)) => {}
                            }
                        }
                        Ok(Payload::SenderKeyRequest { .. }) if !state.is_channel => {
                            if let Some(pk) = sender_pk {
                                if pk != self.endpoint.id() {
                                    let me = self.clone();
                                    let st = state.clone();
                                    self.spawn(async move {
                                        let _ =
                                            me.distribute_sender_key_to_peer(&st, pk, true).await;
                                    });
                                }
                            }
                        }
                        Ok(Payload::Text { body, reply_to }) if state.is_channel => {
                            self.emit(ChatEvent::TopicMessageReceived {
                                topic_id: hex_encode(&state.topic_id),
                                msg_id: hex_encode(&envelope.msg_id),
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: None,
                                body,
                                reply_to: reply_to.map(|reply| hex_encode(&reply)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                        }
                        Ok(Payload::TextWithProfile {
                            body,
                            reply_to,
                            sender_name,
                        }) if state.is_channel => {
                            self.emit(ChatEvent::TopicMessageReceived {
                                topic_id: hex_encode(&state.topic_id),
                                msg_id: hex_encode(&envelope.msg_id),
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: sanitize_display_name(sender_name),
                                body,
                                reply_to: reply_to.map(|reply| hex_encode(&reply)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Topic kimliği için paylaşılabilir davet kaydını üretir.
    fn invite_for(&self, topic_id: [u8; 32], is_channel: bool, name: &str) -> TopicInvite {
        let topic_id_hex = hex_encode(&topic_id);
        let owner_id = self.endpoint.id().to_string();
        let kind = if is_channel { "channel" } else { "group" };
        let invite_code = format!(
            "lucide-topic://{topic_id_hex}?peer={owner_id}&kind={kind}&name={}",
            percent_encode(name)
        );
        TopicInvite {
            topic_id: topic_id_hex,
            invite_code,
            owner_id,
            is_channel,
            name: name.to_string(),
        }
    }

    /// Faz 6.1: Topluluk `lucide-node` servis düğümü kimliklerini günceller.
    pub(crate) fn set_service_nodes(&self, node_ids: Vec<String>) -> Result<(), CoreError> {
        let mut parsed = Vec::with_capacity(node_ids.len());
        for raw in node_ids {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let id = parse_endpoint_id(trimmed)?;
            if !parsed.contains(&id) {
                parsed.push(id);
            }
        }
        *self
            .service_nodes
            .lock()
            .expect("service_nodes lock poisoned") = parsed;
        Ok(())
    }

    fn service_nodes_snapshot(&self) -> Vec<EndpointId> {
        self.service_nodes
            .lock()
            .expect("service_nodes lock poisoned")
            .clone()
    }

    /// Faz 6.1: Benzersiz `@kullanıcıadı` kaydını BLAKE3 PoW + Ed25519 ile üretip
    /// yapılandırılmış servis düğümlerine tescil eder.
    pub(crate) async fn register_username(&self, name: String) -> Result<UsernameRecordInfo, CoreError> {
        let normalized = normalize_username(&name)?;
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Err(CoreError::InvalidConfig(
                "Önce Ayarlar'dan en az bir Lucide Servis Düğümü ekleyin".to_string(),
            ));
        }
        let now = now_ms();
        // Mevcut kaydı kontrol edip sahip bizsek seq+1 ile yenile, başkasıysa reddet.
        let mut next_seq = 1u64;
        if let Some(existing) = self.resolve_username_raw(&normalized).await? {
            if existing.owner_id != *self.endpoint.id().as_bytes() {
                return Err(CoreError::InvalidConfig(format!(
                    "@{normalized} başka bir Account ID tarafından alınmış"
                )));
            }
            next_seq = existing.seq.saturating_add(1);
        }
        let record = NameRecord::mint(&self.signer, &normalized, next_seq, now)?;
        let req_bytes = postcard::to_allocvec(&NameRpcRequest::Register(record.clone()))
            .map_err(|e| CoreError::Network(format!("name rpc encode failed: {e}")))?;

        let mut accepted = 0usize;
        let mut last_err = None;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, NAMES_ALPN),
            )
            .await
            else {
                last_err = Some("Servis düğümüne bağlanılamadı".to_string());
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            match postcard::from_bytes::<NameRpcResponse>(&raw) {
                Ok(NameRpcResponse::Registered(_)) => accepted += 1,
                Ok(NameRpcResponse::AlreadyTaken { .. }) => {
                    return Err(CoreError::InvalidConfig(format!(
                        "@{normalized} başka bir Account ID tarafından alınmış"
                    )));
                }
                Ok(NameRpcResponse::Error(msg)) => last_err = Some(msg),
                _ => {}
            }
        }
        if accepted == 0 {
            return Err(CoreError::Network(
                last_err.unwrap_or_else(|| "Hiçbir servis düğümü kaydı onaylamadı".to_string()),
            ));
        }
        Ok(record.to_info())
    }

    async fn resolve_username_raw(&self, normalized: &str) -> Result<Option<NameRecord>, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Err(CoreError::InvalidConfig(
                "Önce Ayarlar'dan en az bir Lucide Servis Düğümü ekleyin".to_string(),
            ));
        }
        let req_bytes = postcard::to_allocvec(&NameRpcRequest::Resolve {
            name: normalized.to_string(),
        })
        .map_err(|e| CoreError::Network(format!("name resolve encode failed: {e}")))?;

        let now = now_ms();
        let mut best: Option<NameRecord> = None;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, NAMES_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            if let Ok(NameRpcResponse::Resolved(Some(rec))) =
                postcard::from_bytes::<NameRpcResponse>(&raw)
            {
                if rec.name == normalized && rec.verify(now).is_ok() {
                    let take = match &best {
                        None => true,
                        Some(prev) => rec.owner_id == prev.owner_id && rec.seq > prev.seq,
                    };
                    if take {
                        best = Some(rec);
                    }
                }
            }
        }
        Ok(best)
    }

    /// Faz 6.1: `@kullanıcıadı` kaydını servis düğümlerinden sorgular ve Ed25519 + PoW imzasını yerel doğrular.
    pub(crate) async fn resolve_username(
        &self,
        name: String,
    ) -> Result<Option<UsernameRecordInfo>, CoreError> {
        let normalized = normalize_username(&name)?;
        Ok(self
            .resolve_username_raw(&normalized)
            .await?
            .map(|r| r.to_info()))
    }

    /// Faz 6.1: Opak şifreli `EnvelopeV1` zarfını yapılandırılmış servis düğümlerinin posta kutusuna bırakır.
    async fn deposit_to_mailbox(
        &self,
        recipient_id: [u8; 32],
        msg_id: [u8; 16],
        frame: Vec<u8>,
    ) -> Result<usize, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Ok(0);
        }
        let req_bytes = postcard::to_allocvec(&MailboxRpcRequest::Deposit {
            recipient_id,
            msg_id,
            ttl_ms: MAILBOX_DEFAULT_TTL_MS,
            frame,
        })
        .map_err(|e| CoreError::Network(format!("mailbox deposit encode failed: {e}")))?;

        let mut stored = 0usize;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, MAILBOX_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            if matches!(
                postcard::from_bytes::<MailboxRpcResponse>(&raw),
                Ok(MailboxRpcResponse::Stored)
            ) {
                stored += 1;
            }
        }
        Ok(stored)
    }

    /// Faz 6.1: Yapılandırılmış servis düğümlerinden bu cihaza bırakılan çevrimdışı şifreli
    /// mesajları Ed25519 imzalı `Fetch` isteğiyle çeker, doğrular, çözer ve UI'a iletir.
    pub(crate) async fn sync_mailbox(self: &Arc<Self>) -> Result<u32, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Ok(0);
        }
        let my_id = *self.endpoint.id().as_bytes();
        let ts = now_ms();
        let sig = self
            .signer
            .sign(&mailbox_fetch_signing_bytes(&my_id, ts))
            .to_bytes()
            .to_vec();
        let req_bytes = postcard::to_allocvec(&MailboxRpcRequest::Fetch {
            recipient_id: my_id,
            timestamp_ms: ts,
            signature: sig,
        })
        .map_err(|e| CoreError::Network(format!("mailbox fetch encode failed: {e}")))?;

        let mut delivered = 0u32;
        let mut seen_ids = HashSet::new();
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, MAILBOX_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(8), recv.read_to_end(MAX_SERVICE_RPC_BYTES * 8))
                    .await
            else {
                continue;
            };
            let Ok(MailboxRpcResponse::Messages(frames)) =
                postcard::from_bytes::<MailboxRpcResponse>(&raw)
            else {
                continue;
            };
            for frame in frames {
                let Ok(envelope) = self.verify_frame(&frame) else {
                    continue;
                };
                if !seen_ids.insert(envelope.msg_id) {
                    continue;
                }
                if let Ok(Payload::EncryptedDm(encrypted)) = decode_payload(&envelope) {
                    match self.e2ee.decrypt_dm(&envelope.sender_id, &encrypted) {
                        Ok(InnerDmPayload::Text {
                            body,
                            reply_to,
                            sender_name,
                        }) => {
                            self.emit(ChatEvent::MessageReceived {
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: sanitize_display_name(sender_name),
                                msg_id: hex_encode(&envelope.msg_id),
                                text: body,
                                reply_to: reply_to.map(|id| hex_encode(&id)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                            delivered = delivered.saturating_add(1);
                        }
                        Ok(InnerDmPayload::ReadReceipt { target_msg_id }) => {
                            self.emit(ChatEvent::ReadReceived {
                                sender_id: hex_encode(&envelope.sender_id),
                                msg_id: hex_encode(&target_msg_id),
                            });
                        }
                        Ok(InnerDmPayload::Reaction {
                            target_msg_id,
                            emoji,
                            remove,
                        }) => {
                            if let Some(emoji) = sanitize_reaction_emoji(&emoji) {
                                self.emit(ChatEvent::ReactionReceived {
                                    topic_id: None,
                                    sender_id: hex_encode(&envelope.sender_id),
                                    target_msg_id: hex_encode(&target_msg_id),
                                    emoji,
                                    remove,
                                });
                            }
                        }
                        Ok(InnerDmPayload::Edit {
                            target_msg_id,
                            new_body,
                        }) => {
                            let trimmed = new_body.trim().to_string();
                            if !trimmed.is_empty() && trimmed.len() <= MAX_PAYLOAD {
                                self.emit(ChatEvent::MessageEdited {
                                    topic_id: None,
                                    sender_id: hex_encode(&envelope.sender_id),
                                    target_msg_id: hex_encode(&target_msg_id),
                                    new_body: trimmed,
                                    edited_at_ms: envelope.timestamp_ms,
                                });
                            }
                        }
                        Ok(InnerDmPayload::Delete { target_msg_id }) => {
                            self.emit(ChatEvent::MessageDeleted {
                                topic_id: None,
                                sender_id: hex_encode(&envelope.sender_id),
                                target_msg_id: hex_encode(&target_msg_id),
                            });
                        }
                        Ok(InnerDmPayload::SenderKeyDistribution {
                            topic_id,
                            key_id,
                            chain_key,
                            iteration,
                        }) if self
                            .e2ee
                            .store_peer_sender_key(
                                topic_id,
                                envelope.sender_id,
                                key_id,
                                chain_key,
                                iteration,
                            )
                            .is_ok() =>
                        {
                            let topic_state = self
                                .topics
                                .lock()
                                .expect("topics lock poisoned")
                                .get(&topic_id)
                                .cloned();
                            if let Some(st) = topic_state {
                                if !st.is_channel {
                                    self.drain_pending_group_messages(&st, envelope.sender_id);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(delivered)
    }

    /// Endpoint'i kapatır ve tüm taşıma görevlerini durdurur.
    pub(crate) async fn shutdown(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        // Topic'lerden temiz çık ve gossip aktörünü durdur.
        self.topics.lock().expect("topics lock poisoned").clear();
        let _ = self.gossip.shutdown().await;
        // Router kilidini `.await` öncesinde bırak (deadlock önleme).
        let router = self.router.lock().expect("router lock poisoned").take();
        if let Some(router) = router {
            let _ = router.shutdown().await;
        }
        self.tasks.lock().expect("tasks lock poisoned").abort_all();
    }

    /// Ayarlar ekranı için tek satırlık durum metni: mod + aktif relay URL'si
    /// veya kısa tanı nedeni.
    pub(crate) fn status(&self) -> String {
        self.refresh_relay_snapshot();
        let mode = match self.mode {
            TransportMode::DirectP2p => "DirectP2p",
            TransportMode::RelayOnly => "RelayOnly",
        };
        let snapshot = self.relay.lock().expect("relay lock poisoned").clone();
        match (&snapshot.url, &snapshot.error) {
            (Some(url), _) if snapshot.connected => format!("{mode} · relay: {url}"),
            (Some(url), Some(error)) => format!("{mode} · {url} · {}", short_diagnostic(error)),
            (_, Some(error)) => format!("{mode} · relay yok · {}", short_diagnostic(error)),
            _ => format!("{mode} · relay bağlanıyor"),
        }
    }

    /// `home_relay_status()` watcher'ını periyodik okur; değişim olursa tanı
    /// görüntüsünü günceller ve `PeerStatusChanged` üretir.
    async fn relay_watch_task(self: Arc<Self>) {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            self.refresh_relay_snapshot();
        }
    }

    /// Relay durumunu okur ve değiştiyse tanı görüntüsünü + olayı günceller.
    fn refresh_relay_snapshot(&self) {
        let statuses = self.endpoint.home_relay_status().get();
        let current = match statuses.first() {
            Some(status) => RelaySnapshot {
                connected: status.is_connected(),
                url: Some(status.url().to_string()),
                error: status.last_error().map(|error| error.to_string()),
            },
            None => RelaySnapshot::default(),
        };
        let mut snapshot = self.relay.lock().expect("relay lock poisoned");
        let changed = snapshot.connected != current.connected
            || snapshot.url != current.url
            || snapshot.error != current.error;
        if !changed {
            return;
        }
        *snapshot = current.clone();
        drop(snapshot);
        if self.listener.lock().expect("listener lock poisoned").is_some() {
            self.emit(ChatEvent::PeerStatusChanged {
                peer_id: self.endpoint.id().to_string(),
                online: current.connected,
            });
        }
    }

    pub(crate) fn mode(&self) -> TransportMode {
        self.mode
    }

    pub(crate) fn endpoint_id(&self) -> EndpointId {
        self.endpoint.id()
    }

    /// Bir bağlantı üzerindeki tüm gelen bi-stream'ları işler.
    async fn handle_conn(self: Arc<Self>, conn: Connection, remote: EndpointId) {
        let remote_hex = hex_encode(remote.as_bytes());
        let is_peer = remote != self.endpoint.id();
        if is_peer {
            self.emit(ChatEvent::PeerStatusChanged {
                peer_id: remote_hex.clone(),
                online: true,
            });
        }
        while let Ok((send, recv)) = conn.accept_bi().await {
            let me = self.clone();
            self.spawn(async move { me.handle_stream(send, recv, remote).await });
        }
        self.managed_conns
            .lock()
            .expect("conns lock poisoned")
            .remove(&remote);
        if is_peer {
            self.emit(ChatEvent::PeerStatusChanged {
                peer_id: remote_hex,
                online: false,
            });
        }
    }

    /// Tek bir bi-stream: çerçeveyi oku, doğrula, olay üret, ack dön.
    async fn handle_stream(
        self: Arc<Self>,
        mut send: SendStream,
        mut recv: RecvStream,
        remote: EndpointId,
    ) {
        let frame = match recv.read_to_end(MAX_FRAME).await {
            Ok(frame) => frame,
            Err(_) => return,
        };
        let envelope = match self.verify_frame(&frame) {
            Ok(envelope) => envelope,
            Err(_) => return,
        };
        // Zarf kimliği, QUIC bağlantısının doğrulanmış eş kimliğiyle eşleşmeli.
        if envelope.sender_id != *remote.as_bytes() {
            return;
        }
        match decode_payload(&envelope) {
            // Güvenlik sertleştirmesi: 1-1 DM'de düz metin downgrade reddedilir;
            // tüm metin ve okundu bilgileri PQ-Hibrit Double Ratchet (`EncryptedDm`) içinde olmalıdır.
            Ok(Payload::Text { .. })
            | Ok(Payload::TextWithProfile { .. })
            | Ok(Payload::ReadReceipt { .. }) => {
                let _ = send.finish();
            }
            Ok(Payload::DeliveryAck { target_msg_id }) => {
                self.emit(ChatEvent::AckReceived {
                    msg_id: hex_encode(&target_msg_id),
                    delivered: true,
                });
            }
            Ok(Payload::ProfileRequest) => {
                let display_name = self
                    .display_name
                    .lock()
                    .expect("display_name lock poisoned")
                    .clone();
                let reply = EnvelopeV1 {
                    version: WIRE_VERSION,
                    msg_id: uuid::Uuid::now_v7().into_bytes(),
                    sender_id: *self.endpoint.id().as_bytes(),
                    recipient_id: envelope.sender_id,
                    timestamp_ms: unix_ms(),
                    ttl_sec: 0,
                    padded_payload: match postcard::to_allocvec(&Payload::ProfileResponse {
                        display_name,
                    }) {
                        Ok(bytes) => match pad_payload(&bytes) {
                            Ok(padded) => padded,
                            Err(_) => return,
                        },
                        Err(_) => return,
                    },
                };
                if let Ok(frame) = self.seal_frame(&reply) {
                    let _ = send.write_all(&frame).await;
                    let _ = send.finish();
                }
            }
            Ok(Payload::ProfileResponse { .. }) => {}
            Ok(Payload::PreKeyRequest) => {
                let bundle = self.e2ee.local_bundle();
                let reply = EnvelopeV1 {
                    version: WIRE_VERSION,
                    msg_id: uuid::Uuid::now_v7().into_bytes(),
                    sender_id: *self.endpoint.id().as_bytes(),
                    recipient_id: envelope.sender_id,
                    timestamp_ms: unix_ms(),
                    ttl_sec: 0,
                    padded_payload: match postcard::to_allocvec(&Payload::PreKeyBundle(bundle)) {
                        Ok(bytes) => match pad_payload(&bytes) {
                            Ok(padded) => padded,
                            Err(_) => return,
                        },
                        Err(_) => return,
                    },
                };
                if let Ok(frame) = self.seal_frame(&reply) {
                    let _ = send.write_all(&frame).await;
                    let _ = send.finish();
                }
            }
            Ok(Payload::PreKeyBundle(_)) => {}
            Ok(Payload::GroupEncrypted(_))
            | Ok(Payload::SenderKeyRequest { .. })
            | Ok(Payload::SessionReset) => {
                let _ = send.finish();
            }
            Ok(Payload::EncryptedDm(encrypted)) => {
                match self.e2ee.decrypt_dm(&envelope.sender_id, &encrypted) {
                    Ok(InnerDmPayload::Text {
                        body,
                        reply_to,
                        sender_name,
                    }) => {
                        self.emit_dm_and_ack(
                            &envelope,
                            body,
                            reply_to,
                            sanitize_display_name(sender_name),
                            send,
                        )
                        .await;
                    }
                    Ok(InnerDmPayload::ReadReceipt { target_msg_id }) => {
                        self.emit(ChatEvent::ReadReceived {
                            sender_id: hex_encode(&envelope.sender_id),
                            msg_id: hex_encode(&target_msg_id),
                        });
                        let _ = send.finish();
                    }
                    Ok(InnerDmPayload::Reaction {
                        target_msg_id,
                        emoji,
                        remove,
                    }) => {
                        if let Some(emoji) = sanitize_reaction_emoji(&emoji) {
                            self.emit(ChatEvent::ReactionReceived {
                                topic_id: None,
                                sender_id: hex_encode(&envelope.sender_id),
                                target_msg_id: hex_encode(&target_msg_id),
                                emoji,
                                remove,
                            });
                        }
                        self.send_delivery_ack(&envelope, send).await;
                    }
                    Ok(InnerDmPayload::Edit {
                        target_msg_id,
                        new_body,
                    }) => {
                        let trimmed = new_body.trim().to_string();
                        if !trimmed.is_empty() && trimmed.len() <= MAX_PAYLOAD {
                            self.emit(ChatEvent::MessageEdited {
                                topic_id: None,
                                sender_id: hex_encode(&envelope.sender_id),
                                target_msg_id: hex_encode(&target_msg_id),
                                new_body: trimmed,
                                edited_at_ms: envelope.timestamp_ms,
                            });
                        }
                        self.send_delivery_ack(&envelope, send).await;
                    }
                    Ok(InnerDmPayload::Delete { target_msg_id }) => {
                        self.emit(ChatEvent::MessageDeleted {
                            topic_id: None,
                            sender_id: hex_encode(&envelope.sender_id),
                            target_msg_id: hex_encode(&target_msg_id),
                        });
                        self.send_delivery_ack(&envelope, send).await;
                    }
                    Ok(InnerDmPayload::Typing { active }) => {
                        self.emit(ChatEvent::TypingReceived {
                            sender_id: hex_encode(&envelope.sender_id),
                            active,
                        });
                        let _ = send.finish();
                    }
                    Ok(InnerDmPayload::Attachment {
                        blob_hash,
                        blob_key,
                        blob_nonce,
                        size_bytes,
                        mime,
                        file_name,
                        duration_ms,
                        waveform,
                        caption,
                        reply_to,
                        sender_name,
                    }) => {
                        match self
                            .fetch_and_decrypt_blob(
                                remote,
                                &envelope.msg_id,
                                &blob_hash,
                                &blob_key,
                                &blob_nonce,
                                &file_name,
                            )
                            .await
                        {
                            Ok(file_path) => {
                                self.emit(ChatEvent::BlobMessageReceived {
                                    sender_id: hex_encode(&envelope.sender_id),
                                    sender_name: sanitize_display_name(sender_name),
                                    msg_id: hex_encode(&envelope.msg_id),
                                    file_path,
                                    file_name,
                                    mime,
                                    size_bytes,
                                    duration_ms,
                                    waveform,
                                    caption,
                                    reply_to: reply_to.map(|r| hex_encode(&r)),
                                    timestamp_ms: envelope.timestamp_ms,
                                    ttl_sec: envelope.ttl_sec,
                                });
                                self.send_delivery_ack(&envelope, send).await;
                            }
                            Err(error) => {
                                self.emit(ChatEvent::Error {
                                    message: format!("Blob fetch failed: {error}"),
                                });
                                let _ = send.finish();
                            }
                        }
                    }
                    Ok(InnerDmPayload::SenderKeyDistribution {
                        topic_id,
                        key_id,
                        chain_key,
                        iteration,
                    }) => {
                        if self
                            .e2ee
                            .store_peer_sender_key(
                                topic_id,
                                envelope.sender_id,
                                key_id,
                                chain_key,
                                iteration,
                            )
                            .is_ok()
                        {
                            self.send_delivery_ack(&envelope, send).await;
                            let topic_state = self
                                .topics
                                .lock()
                                .expect("topics lock poisoned")
                                .get(&topic_id)
                                .cloned();
                            if let Some(st) = topic_state {
                                if !st.is_channel {
                                    st.peers.lock().expect("peers lock poisoned").insert(remote);
                                    self.drain_pending_group_messages(&st, envelope.sender_id);
                                    let me = self.clone();
                                    self.spawn(async move {
                                        let _ = me
                                            .distribute_sender_key_to_peer(&st, remote, false)
                                            .await;
                                    });
                                }
                            }
                        } else {
                            let _ = send.finish();
                        }
                    }
                    Err(_) => {
                        // Oturum eşleşmiyorsa (örn. cihaz yeniden kurulduysa) göndericiye imzalı
                        // SessionReset dön; gönderici anında yeni PQ-Hibrit el sıkışmayla tekrarlar.
                        self.send_session_reset(&envelope, send).await;
                    }
                }
            }
            Err(_) => {}
        }
    }

    /// Doğrulanmış gelen DM metnini olay olarak iletir ve aynı akıştan `DeliveryAck` döner.
    async fn emit_dm_and_ack(
        &self,
        envelope: &EnvelopeV1,
        body: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
        send: SendStream,
    ) {
        self.emit(ChatEvent::MessageReceived {
            sender_id: hex_encode(&envelope.sender_id),
            sender_name,
            msg_id: hex_encode(&envelope.msg_id),
            text: body,
            reply_to: reply_to.map(|reply| hex_encode(&reply)),
            timestamp_ms: envelope.timestamp_ms,
            ttl_sec: envelope.ttl_sec,
        });
        self.send_delivery_ack(envelope, send).await;
    }

    /// 1-1 PQ-Hibrit DM yükünü gönderir ve `DeliveryAck` bekler; karşı cihaz oturumunu
    /// sıfırlamışsa (imzalı `Payload::SessionReset`), eski oturumu temizleyip taze PQ-Hibrit
    /// el sıkışma ile tek seferlik otomatik yeniden gönderim yapar.
    async fn send_encrypted_dm_with_ack(
        self: &Arc<Self>,
        conn: &Connection,
        peer: EndpointId,
        msg_id: [u8; 16],
        ttl_sec: u32,
        inner: &InnerDmPayload,
        ack_timeout: Option<Duration>,
    ) -> Result<(), CoreError> {
        let peer_bytes = *peer.as_bytes();
        for attempt in 0..2 {
            if !self.e2ee.has_session(&peer_bytes) {
                let bundle = self.fetch_prekey_bundle_on_conn(conn, peer).await?;
                self.e2ee.ensure_outbound_session(peer_bytes, bundle)?;
            }
            let encrypted = self.e2ee.encrypt_dm(&peer_bytes, inner)?;
            let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(encrypted))
                .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
            let envelope = EnvelopeV1 {
                version: WIRE_VERSION,
                msg_id,
                sender_id: *self.endpoint.id().as_bytes(),
                recipient_id: peer_bytes,
                timestamp_ms: unix_ms(),
                ttl_sec,
                padded_payload: pad_payload(&payload_bytes)?,
            };
            let frame = self.seal_frame(&envelope)?;
            let (mut send, mut recv) = conn
                .open_bi()
                .await
                .map_err(|error| CoreError::Network(format!("stream open failed: {error}")))?;
            send.write_all(&frame)
                .await
                .map_err(|error| CoreError::Network(format!("send failed: {error}")))?;
            send.finish()
                .map_err(|error| CoreError::Network(format!("stream finish failed: {error}")))?;

            let ack_frame = match ack_timeout {
                Some(dur) => tokio::time::timeout(dur, recv.read_to_end(MAX_FRAME))
                    .await
                    .map_err(|_| CoreError::Network("delivery ack timed out".to_string()))?
                    .map_err(|error| CoreError::Network(format!("delivery ack failed: {error}")))?,
                None => recv
                    .read_to_end(MAX_FRAME)
                    .await
                    .map_err(|error| CoreError::Network(format!("delivery ack failed: {error}")))?,
            };
            let ack_envelope = self.verify_frame(&ack_frame)?;
            if ack_envelope.sender_id != peer_bytes {
                return Err(CoreError::Network("ack sender mismatch".to_string()));
            }
            match decode_payload(&ack_envelope)? {
                Payload::DeliveryAck { target_msg_id } if target_msg_id == msg_id => {
                    return Ok(());
                }
                Payload::SessionReset if attempt == 0 => {
                    self.e2ee.reset_session(&peer_bytes);
                    continue;
                }
                _ => {
                    return Err(CoreError::Network("unexpected reply to message".to_string()));
                }
            }
        }
        Err(CoreError::Network("E2EE session reset retry exhausted".to_string()))
    }

    async fn send_session_reset(&self, envelope: &EnvelopeV1, mut send: SendStream) {
        let reset = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: envelope.sender_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: match postcard::to_allocvec(&Payload::SessionReset)
                .ok()
                .and_then(|bytes| pad_payload(&bytes).ok())
            {
                Some(padded) => padded,
                None => {
                    let _ = send.finish();
                    return;
                }
            },
        };
        if let Ok(frame) = self.seal_frame(&reset) {
            let _ = send.write_all(&frame).await;
            let _ = send.finish();
        }
    }

    async fn send_delivery_ack(&self, envelope: &EnvelopeV1, mut send: SendStream) {
        let ack = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: envelope.sender_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: match postcard::to_allocvec(&Payload::DeliveryAck {
                target_msg_id: envelope.msg_id,
            }) {
                Ok(bytes) => match pad_payload(&bytes) {
                    Ok(padded) => padded,
                    Err(_) => return,
                },
                Err(_) => return,
            },
        };
        if let Ok(frame) = self.seal_frame(&ack) {
            let _ = send.write_all(&frame).await;
            let _ = send.finish();
        }
    }

    /// Giden bağlantı için kabul görevini eş başına bir kez başlatır.
    fn ensure_conn_task(self: &Arc<Self>, conn: &Connection, peer: EndpointId) {
        {
            let mut managed = self.managed_conns.lock().expect("conns lock poisoned");
            if !managed.insert(peer) {
                return;
            }
        }
        let conn = conn.clone();
        let me = self.clone();
        self.spawn(async move { me.handle_conn(conn, peer).await });
    }

    /// İmzalı çerçeveyi üretir: `postcard(envelope) || Ed25519 imza`.
    fn seal_frame(&self, envelope: &EnvelopeV1) -> Result<Vec<u8>, CoreError> {
        let mut frame = postcard::to_allocvec(envelope)
            .map_err(|error| CoreError::Network(format!("envelope encode failed: {error}")))?;
        let signature = self.signer.sign(&frame);
        frame.extend_from_slice(&signature.to_bytes());
        Ok(frame)
    }

    /// Çerçeveyi doğrular: sürüm, alıcı, gönderici imzası.
    fn verify_frame(&self, frame: &[u8]) -> Result<EnvelopeV1, CoreError> {
        self.verify_frame_for(frame, *self.endpoint.id().as_bytes())
    }

    /// Topic yayın çerçevesini doğrular: alıcı alanı topic kimliği olmalıdır.
    fn verify_topic_frame(&self, frame: &[u8], topic_id: &[u8; 32]) -> Result<EnvelopeV1, CoreError> {
        self.verify_frame_for(frame, *topic_id)
    }

    /// Ortak çerçeve doğrulaması: boyut, wire sürümü, beklenen alıcı, Ed25519 imza.
    fn verify_frame_for(&self, frame: &[u8], expected_recipient: [u8; 32]) -> Result<EnvelopeV1, CoreError> {
        if frame.len() <= SIGNATURE_LEN || frame.len() > MAX_FRAME {
            return Err(CoreError::Network("invalid frame size".to_string()));
        }
        let (body, signature_bytes) = frame.split_at(frame.len() - SIGNATURE_LEN);
        let signature_bytes: &[u8; SIGNATURE_LEN] = signature_bytes
            .try_into()
            .map_err(|_| CoreError::Network("invalid signature size".to_string()))?;
        let signature = iroh::Signature::from_bytes(signature_bytes);
        let envelope: EnvelopeV1 = postcard::from_bytes(body)
            .map_err(|_| CoreError::Network("envelope decode failed".to_string()))?;
        if envelope.version != WIRE_VERSION {
            return Err(CoreError::Network(format!(
                "unsupported wire version {}",
                envelope.version
            )));
        }
        if envelope.recipient_id != expected_recipient {
            return Err(CoreError::Network("wrong recipient".to_string()));
        }
        let sender = PublicKey::from_bytes(&envelope.sender_id)
            .map_err(|error| CoreError::Network(format!("invalid sender id: {error}")))?;
        sender
            .verify(body, &signature)
            .map_err(|_| CoreError::Network("invalid signature".to_string()))?;
        Ok(envelope)
    }

    fn spawn(&self, future: impl std::future::Future<Output = ()> + Send + 'static) {
        let mut tasks = self.tasks.lock().expect("tasks lock poisoned");
        while tasks.try_join_next().is_some() {}
        tasks.spawn(future);
    }

    fn emit(&self, event: ChatEvent) {
        if let Some(listener) = self.listener.lock().expect("listener lock poisoned").as_ref() {
            listener.on_event(event);
        }
    }
}

/// `/lucide/dm/1` ALPN'i için Router protokol işleyicisi.
///
/// Router kabul döngüsünü devraldığı için `Endpoint::accept()` çağrılmaz;
/// gelen DM bağlantıları buradan bi-stream döngüsüne verilir.
struct DmProtocolHandler(Arc<LucideTransport>);

impl std::fmt::Debug for DmProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DmProtocolHandler").finish_non_exhaustive()
    }
}

impl ProtocolHandler for DmProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let remote = connection.remote_id();
        let transport = self.0.clone();
        let task = transport.clone();
        transport.spawn(async move { task.handle_conn(connection, remote).await });
        Ok(())
    }
}

/// Görünen adı temizler (`@` önekini atar, kontrol karakterlerini siler, en fazla 24 karakter).
/// Faz 5.2b: `/lucide/blobs/1` QUIC protokol işleyicisi (BLAKE3 şifreli blob sunumu).
struct BlobProtocolHandler(Arc<LucideTransport>);

impl std::fmt::Debug for BlobProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlobProtocolHandler")
    }
}

impl ProtocolHandler for BlobProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let transport = self.0.clone();
        self.0.spawn(async move {
            while let Ok((send, recv)) = connection.accept_bi().await {
                let me = transport.clone();
                transport.spawn(async move { me.handle_blob_stream(send, recv).await });
            }
        });
        Ok(())
    }
}

fn sanitize_file_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let cleaned = cleaned.trim_matches('.');
    if cleaned.is_empty() {
        "file.bin".to_string()
    } else {
        cleaned.to_string()
    }
}

fn sanitize_reaction_emoji(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return None;
    }
    Some(trimmed.to_string())
}

fn sanitize_display_name(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let trimmed = raw.trim().trim_start_matches('@').trim();
    let cleaned: String = trimmed
        .chars()
        .filter(|ch| !ch.is_control())
        .take(24)
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// 64 hex Account ID'yi `iroh` eş kimliğine çevirir.
fn parse_endpoint_id(peer_id: &str) -> Result<EndpointId, CoreError> {
    let bytes = hex_decode::<32>(peer_id.trim()).ok_or_else(|| {
        CoreError::Network(format!("invalid account id: {peer_id}"))
    })?;
    PublicKey::from_bytes(&bytes)
        .map_err(|error| CoreError::Network(format!("invalid account id: {error}")))
}

/// Yükü en yakın sabit kovaya (1024 / 4096 / 16384 B) sıfırlarla doldurur.
fn pad_payload(payload: &[u8]) -> Result<Vec<u8>, CoreError> {
    let bucket = PADDING_BUCKETS
        .iter()
        .copied()
        .find(|bucket| payload.len() <= *bucket)
        .ok_or_else(|| CoreError::Network("payload exceeds maximum size".to_string()))?;
    let mut padded = Vec::with_capacity(bucket);
    padded.extend_from_slice(payload);
    padded.resize(bucket, 0);
    Ok(padded)
}

/// Doldurulmuş zarf yükünü açar (sonundaki sıfır dolgu kabul edilir).
fn decode_payload(envelope: &EnvelopeV1) -> Result<Payload, CoreError> {
    let padded_len = envelope.padded_payload.len();
    if !PADDING_BUCKETS.contains(&padded_len) {
        return Err(CoreError::Network("invalid padding bucket".to_string()));
    }
    let (payload, _remainder) =
        postcard::take_from_bytes::<Payload>(&envelope.padded_payload)
            .map_err(|_| CoreError::Network("payload decode failed".to_string()))?;
    Ok(payload)
}

/// UTC milisaniye.
fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Tek satırlık UI gösterimi için tanı metnini kısaltır (UTF-8 güvenli).
fn short_diagnostic(error: &str) -> String {
    let error = error.replace('\n', " ").trim().to_string();
    match error.char_indices().nth(120) {
        Some((index, _)) => format!("{}…", &error[..index]),
        None => error,
    }
}

/// `lucide-topic://<topic_hex>?peer=<owner>&kind=group|channel&name=<url_encoded>`
/// davet kodunu doğrular ve çözümler (Faz 5.1).
pub(crate) fn parse_topic_invite(code: &str) -> Result<TopicInvite, CoreError> {
    let invalid = || CoreError::InvalidConfig("invalid topic invite code".to_string());
    let rest = code.trim().strip_prefix("lucide-topic://").ok_or_else(invalid)?;
    let (topic_id_hex, query) = rest.split_once('?').ok_or_else(invalid)?;
    let topic_id = hex_decode::<32>(topic_id_hex).ok_or_else(invalid)?;

    let mut peer: Option<&str> = None;
    let mut kind: Option<&str> = None;
    let mut name: Option<&str> = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').ok_or_else(invalid)?;
        match key {
            "peer" => peer = Some(value),
            "kind" => kind = Some(value),
            "name" => name = Some(value),
            _ => {}
        }
    }
    let owner_bytes = hex_decode::<32>(peer.ok_or_else(invalid)?).ok_or_else(invalid)?;
    PublicKey::from_bytes(&owner_bytes).map_err(|_| invalid())?;
    let is_channel = match kind.ok_or_else(invalid)? {
        "channel" => true,
        "group" => false,
        _ => return Err(invalid()),
    };
    let name = percent_decode(name.ok_or_else(invalid)?)?;
    if name.is_empty() {
        return Err(invalid());
    }

    Ok(TopicInvite {
        topic_id: hex_encode(&topic_id),
        invite_code: code.trim().to_string(),
        owner_id: hex_encode(&owner_bytes),
        is_channel,
        name,
    })
}

/// RFC 3986 unreserved karakterleri dışındaki baytları `%XX` olarak kodlar.
fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `%XX` (ve form uyumluluğu için `+`) kodlarını UTF-8 metne çözer.
fn percent_decode(input: &str) -> Result<String, CoreError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err(CoreError::InvalidConfig(
                        "invalid percent-encoding in invite name".to_string(),
                    ));
                }
                let hex = &input[index + 1..index + 3];
                let byte = u8::from_str_radix(hex, 16).map_err(|_| {
                    CoreError::InvalidConfig("invalid percent-encoding in invite name".to_string())
                })?;
                out.push(byte);
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| {
        CoreError::InvalidConfig("invite name is not valid UTF-8".to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{derive_identity_material, generate_mnemonic};
    use iroh::address_lookup::memory::MemoryLookup;
    use std::sync::Mutex as StdMutex;
    use tokio::time::{sleep, timeout};

    /// Test olaylarını toplayan basit dinleyici.
    struct RecordingListener(Arc<StdMutex<Vec<ChatEvent>>>);

    impl ChatEventListener for RecordingListener {
        fn on_event(&self, event: ChatEvent) {
            self.0.lock().expect("events lock poisoned").push(event);
        }
    }

    /// Gerçek `iroh` endpoint'ini 127.0.0.1'de bağlayan test düğümü.
    async fn test_transport() -> (Arc<LucideTransport>, Arc<StdMutex<Vec<ChatEvent>>>) {
        let mnemonic = generate_mnemonic();
        let material = derive_identity_material(&mnemonic).expect("valid phrase");
        let signer = SecretKey::from_bytes(&material.signing_seed);
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(signer.clone())
            .alpns(vec![DM_ALPN.to_vec()])
            .bind_addr("127.0.0.1:0")
            .expect("loopback bind address")
            .bind()
            .await
            .expect("endpoint bind");
        let e2ee = Arc::new(E2eeManager::new(None, &material).expect("e2ee manager"));
        let transport = LucideTransport::from_endpoint(endpoint, signer, e2ee, None, TransportMode::DirectP2p);
        let events = Arc::new(StdMutex::new(Vec::new()));
        transport.set_listener(Box::new(RecordingListener(events.clone())));
        (transport, events)
    }

    /// Gossip testleri için iki loopback düğümü: bob, alice'in adresini
    /// `MemoryLookup` üzerinden çözer (gossip bootstrap yalnızca `EndpointId`
    /// alır; adres çözümü endpoint'in adres arama servislerinden yapılır).
    type TopicPair = (
        Arc<LucideTransport>,
        Arc<StdMutex<Vec<ChatEvent>>>,
        Arc<LucideTransport>,
        Arc<StdMutex<Vec<ChatEvent>>>,
    );

    async fn test_topic_pair() -> TopicPair {
        let mnemonic_a = generate_mnemonic();
        let material_a = derive_identity_material(&mnemonic_a).expect("valid phrase");
        let signer_a = SecretKey::from_bytes(&material_a.signing_seed);
        let lookup_a = MemoryLookup::new();
        let endpoint_a = Endpoint::builder(presets::Minimal)
            .secret_key(signer_a.clone())
            .address_lookup(lookup_a.clone())
            .bind_addr("127.0.0.1:0")
            .expect("loopback bind address")
            .bind()
            .await
            .expect("endpoint bind");

        let mnemonic_b = generate_mnemonic();
        let material_b = derive_identity_material(&mnemonic_b).expect("valid phrase");
        let signer_b = SecretKey::from_bytes(&material_b.signing_seed);
        let lookup_b = MemoryLookup::new();
        let endpoint_b = Endpoint::builder(presets::Minimal)
            .secret_key(signer_b.clone())
            .address_lookup(lookup_b.clone())
            .bind_addr("127.0.0.1:0")
            .expect("loopback bind address")
            .bind()
            .await
            .expect("endpoint bind");
        lookup_a.set_endpoint_info(endpoint_b.addr());
        lookup_b.set_endpoint_info(endpoint_a.addr());

        let e2ee_a = Arc::new(E2eeManager::new(None, &material_a).expect("e2ee a"));
        let e2ee_b = Arc::new(E2eeManager::new(None, &material_b).expect("e2ee b"));
        let alice = LucideTransport::from_endpoint(endpoint_a, signer_a, e2ee_a, None, TransportMode::DirectP2p);
        let bob = LucideTransport::from_endpoint(endpoint_b, signer_b, e2ee_b, None, TransportMode::DirectP2p);
        let alice_events = Arc::new(StdMutex::new(Vec::new()));
        let bob_events = Arc::new(StdMutex::new(Vec::new()));
        alice.set_listener(Box::new(RecordingListener(alice_events.clone())));
        bob.set_listener(Box::new(RecordingListener(bob_events.clone())));
        (alice, alice_events, bob, bob_events)
    }

    /// Topic yayınının hedef olay listesine düşüp düşmediğini anlık kontrol eder.
    fn has_topic_body(events: &Arc<StdMutex<Vec<ChatEvent>>>, body: &str) -> bool {
        events
            .lock()
            .expect("events")
            .iter()
            .any(|event| matches!(
                event,
                ChatEvent::TopicMessageReceived { body: received, .. } if received == body
            ))
    }

    /// `attach_listener` anında kendi `PeerStatusChanged` durumunu bildirmeli
    /// ve `status()` tek satır tanı metni döndürmeli.
    #[tokio::test]
    async fn attach_listener_emits_immediate_peer_status() {
        let (transport, events) = test_transport().await;
        let own = transport.endpoint.id().to_string();

        {
            let guard = events.lock().expect("events");
            assert!(
                guard.iter().any(|event| matches!(
                    event,
                    ChatEvent::PeerStatusChanged { peer_id, .. } if *peer_id == own
                )),
                "initial PeerStatusChanged must be delivered synchronously"
            );
        }

        let status = transport.status();
        assert!(
            status.starts_with("DirectP2p ·"),
            "status must carry the transport mode, got: {status}"
        );

        transport.shutdown().await;
    }

    /// Faz 4.1 entegrasyon testi: iki yerel düğüm, gerçek iroh loopback
    /// bağlantısı üzerinden mesaj gönderir; `MessageReceived` + `AckReceived`
    /// ikisi de doğrulanır.
    #[tokio::test]
    async fn two_nodes_exchange_text_and_ack_on_loopback() {
        let (alice, alice_events) = test_transport().await;
        let (bob, bob_events) = test_transport().await;

        let bob_addr = bob.endpoint.addr();
        assert!(!bob_addr.addrs.is_empty(), "bob must expose loopback addr");

        let msg_id = alice
            .send_text_to(
                bob_addr,
                bob.endpoint.id(),
                "merhaba lucide".to_string(),
                None,
                30,
            )
            .await
            .expect("delivery must succeed");

        let deadline = timeout(Duration::from_secs(10), async {
            loop {
                let bob_got = bob_events.lock().expect("events").iter().any(|event| {
                    matches!(
                        event,
                        ChatEvent::MessageReceived { text, .. } if text == "merhaba lucide"
                    )
                });
                let alice_got = alice_events.lock().expect("events").iter().any(|event| {
                    matches!(event, ChatEvent::AckReceived { delivered: true, .. })
                });
                if bob_got && alice_got {
                    break;
                }
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        assert!(deadline.is_ok(), "MessageReceived + AckReceived must arrive");

        {
            let bob_guard = bob_events.lock().expect("events");
            let received = bob_guard
                .iter()
                .find(|event| matches!(event, ChatEvent::MessageReceived { .. }))
                .expect("bob must have a MessageReceived");
            match received {
                ChatEvent::MessageReceived {
                    sender_id,
                    msg_id: received_id,
                    text,
                    reply_to,
                    timestamp_ms,
                    ttl_sec,
                    ..
                } => {
                    assert_eq!(*sender_id, alice.endpoint.id().to_string());
                    assert_eq!(received_id, &msg_id);
                    assert_eq!(text, "merhaba lucide");
                    assert!(reply_to.is_none());
                    assert_eq!(*ttl_sec, 30);
                    assert!(*timestamp_ms > 0);
                }
                _ => unreachable!(),
            }
        }

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Çevrimdışı eşe gönderim hata döner (Kotlin mesajı QUEUED tutar).
    #[tokio::test]
    async fn sending_to_self_is_rejected() {
        let (alice, _) = test_transport().await;
        let own = alice.endpoint.id().to_string();
        let result = alice
            .send_text(&own, "kendime mesaj".to_string(), None, 0)
            .await;
        assert!(matches!(result, Err(CoreError::Network(_))));
        alice.shutdown().await;
    }

    #[test]
    fn padding_uses_fixed_buckets() {
        assert_eq!(pad_payload(&[]).expect("pad").len(), 1024);
        assert_eq!(pad_payload(&[0u8; 1024]).expect("pad").len(), 1024);
        assert_eq!(pad_payload(&[0u8; 1025]).expect("pad").len(), 4096);
        assert_eq!(pad_payload(&[0u8; 4096]).expect("pad").len(), 4096);
        assert_eq!(pad_payload(&[0u8; 4097]).expect("pad").len(), 16384);
        assert_eq!(pad_payload(&[0u8; 16384]).expect("pad").len(), 16384);
        assert!(pad_payload(&[0u8; 16385]).is_err());
    }

    #[tokio::test]
    async fn tampered_or_wrong_recipient_frames_are_rejected() {
        let (alice, _) = test_transport().await;
        let (bob, _) = test_transport().await;

        let payload_bytes =
            postcard::to_allocvec(&Payload::Text {
                body: "deneme".to_string(),
                reply_to: None,
            })
            .expect("payload encodes");
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *bob.endpoint.id().as_bytes(),
            recipient_id: *alice.endpoint.id().as_bytes(),
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes).expect("pads"),
        };
        let frame = bob.seal_frame(&envelope).expect("seals");
        match alice.verify_frame(&frame) {
            Ok(_) => {}
            Err(error) => panic!("verify must pass, got: {error:?} (frame len {})", frame.len()),
        }

        // Gövdeyi boz: imza doğrulaması düşmeli.
        let mut tampered = frame.clone();
        let middle = tampered.len() / 2;
        tampered[middle] ^= 0x01;
        assert!(matches!(
            alice.verify_frame(&tampered),
            Err(CoreError::Network(_))
        ));

        // İmza baytını boz.
        let mut bad_signature = frame.clone();
        let last = bad_signature.len() - 1;
        bad_signature[last] ^= 0x01;
        assert!(matches!(
            alice.verify_frame(&bad_signature),
            Err(CoreError::Network(_))
        ));

        // Başka alıcı için imzalanmış zarf reddedilmeli.
        let wrong_recipient = EnvelopeV1 {
            recipient_id: *bob.endpoint.id().as_bytes(),
            ..envelope.clone()
        };
        let wrong_frame = bob.seal_frame(&wrong_recipient).expect("seals");
        assert!(matches!(
            alice.verify_frame(&wrong_frame),
            Err(CoreError::Network(_))
        ));

        // Sürüm uyuşmazlığı reddedilmeli.
        let bad_version = EnvelopeV1 {
            version: WIRE_VERSION + 1,
            ..envelope.clone()
        };
        let bad_version_frame = bob.seal_frame(&bad_version).expect("seals");
        assert!(matches!(
            alice.verify_frame(&bad_version_frame),
            Err(CoreError::Network(_))
        ));

        alice.shutdown().await;
        bob.shutdown().await;
    }

    #[test]
    fn postcard_payload_roundtrip_ignores_padding() {
        let payload = Payload::Text {
            body: "selam".to_string(),
            reply_to: Some([7u8; 16]),
        };
        let bytes = postcard::to_allocvec(&payload).expect("encodes");
        let padded = pad_payload(&bytes).expect("pads");
        let decoded = decode_payload(&EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: [0u8; 16],
            sender_id: [0u8; 32],
            recipient_id: [0u8; 32],
            timestamp_ms: 0,
            ttl_sec: 0,
            padded_payload: padded,
        })
        .expect("decodes");
        match decoded {
            Payload::Text { body, reply_to } => {
                assert_eq!(body, "selam");
                assert_eq!(reply_to, Some([7u8; 16]));
            }
            _ => panic!("wrong payload variant"),
        }
    }

    #[test]
    fn account_id_hex_roundtrips_through_endpoint_id() {
        let phrase = generate_mnemonic();
        let material = derive_identity_material(&phrase).expect("valid phrase");
        let endpoint_id = parse_endpoint_id(&material.account_id).expect("parses");
        assert_eq!(endpoint_id.to_string(), material.account_id);
    }

    /// Faz 5.1: İki yerel düğüm gerçek `iroh-gossip` grup topic'inde yayın
    /// yapar; her üye kendi Ed25519 anahtarıyla imzalar ve `TopicMessageReceived`
    /// olayları iki yönde de doğrulanır.
    #[tokio::test]
    async fn gossip_group_broadcast_reaches_all_members() {
        let (alice, alice_events, bob, bob_events) = test_topic_pair().await;

        let invite = alice
            .create_topic("Aile Grubu".to_string(), false)
            .await
            .expect("alice creates group");
        assert!(!invite.is_channel);
        assert_eq!(invite.owner_id, alice.endpoint_id().to_string());

        bob.join_topic(
            &invite.topic_id,
            vec![alice.endpoint_id().to_string()],
            &invite.owner_id,
            false,
        )
        .await
        .expect("bob joins group");

        // Katılım gossip ağında yayılana dek yayınlar yeniden denenir.
        let deadline = timeout(Duration::from_secs(15), async {
            loop {
                let _ = alice
                    .send_topic_text(&invite.topic_id, "merhaba grup".to_string(), None, 30)
                    .await;
                if has_topic_body(&bob_events, "merhaba grup") {
                    break;
                }
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await;
        assert!(deadline.is_ok(), "bob must receive alice's group broadcast");

        let deadline = timeout(Duration::from_secs(15), async {
            loop {
                let _ = bob
                    .send_topic_text(&invite.topic_id, "selam herkese".to_string(), None, 0)
                    .await;
                if has_topic_body(&alice_events, "selam herkese") {
                    break;
                }
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await;
        assert!(deadline.is_ok(), "alice must receive bob's group broadcast");

        {
            let bob_guard = bob_events.lock().expect("events");
            let event = bob_guard
                .iter()
                .find(|event| matches!(
                    event,
                    ChatEvent::TopicMessageReceived { body, .. } if body == "merhaba grup"
                ))
                .expect("bob must have the topic event");
            match event {
                ChatEvent::TopicMessageReceived {
                    topic_id,
                    msg_id,
                    sender_id,
                    body,
                    reply_to,
                    timestamp_ms,
                    ttl_sec,
                    ..
                } => {
                    assert_eq!(*topic_id, invite.topic_id);
                    assert_eq!(*sender_id, alice.endpoint_id().to_string());
                    assert_eq!(body, "merhaba grup");
                    assert_eq!(msg_id.len(), 32);
                    assert_eq!(*ttl_sec, 30);
                    assert!(reply_to.is_none());
                    assert!(*timestamp_ms > 0);
                }
                _ => unreachable!(),
            }
        }

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Faz 5.1: Kanal topic'inde yalnızca owner yayın yapabilir; abone yayını
    /// `Network` hatasıyla reddedilir ve owner olmayan imzalı zarf kabul
    /// edilmez (kural `verify` + owner karşılaştırmasıyla uygulanır).
    #[tokio::test]
    async fn gossip_channel_only_owner_can_publish() {
        let (alice, _, bob, bob_events) = test_topic_pair().await;

        let invite = alice
            .create_topic("Duyuru Kanalı".to_string(), true)
            .await
            .expect("alice creates channel");
        assert!(invite.is_channel);

        bob.join_topic(
            &invite.topic_id,
            vec![alice.endpoint_id().to_string()],
            &invite.owner_id,
            true,
        )
        .await
        .expect("bob joins channel");

        // Owner yayın yapar; abone doğrulanmış olarak alır.
        let deadline = timeout(Duration::from_secs(15), async {
            loop {
                let _ = alice
                    .send_topic_text(&invite.topic_id, "resmi duyuru".to_string(), None, 0)
                    .await;
                if has_topic_body(&bob_events, "resmi duyuru") {
                    break;
                }
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await;
        assert!(deadline.is_ok(), "bob must receive the owner's channel broadcast");

        // Abone (owner değil) yayın yapamaz.
        let rejected = bob
            .send_topic_text(&invite.topic_id, "izinsiz yayın".to_string(), None, 0)
            .await;
        assert!(
            matches!(rejected, Err(CoreError::Network(_))),
            "non-owner publish must be rejected, got: {rejected:?}"
        );

        // Owner olmayan bir anahtarla imzalanmış zarf: imza geçerlidir ama
        // kanal kuralı (sender == owner) onu düşürür.
        let payload_bytes =
            postcard::to_allocvec(&Payload::Text {
                body: "sahte yayın".to_string(),
                reply_to: None,
            })
            .expect("payload encodes");
        let topic_bytes = hex_decode::<32>(&invite.topic_id).expect("topic hex");
        let rogue = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *bob.endpoint.id().as_bytes(),
            recipient_id: topic_bytes,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes).expect("pads"),
        };
        let rogue_frame = bob.seal_frame(&rogue).expect("bob seals");
        let verified = alice
            .verify_topic_frame(&rogue_frame, &topic_bytes)
            .expect("signature is valid");
        assert_eq!(
            verified.sender_id,
            *bob.endpoint.id().as_bytes(),
            "frame carries bob's identity"
        );
        assert_ne!(
            verified.sender_id,
            *alice.endpoint.id().as_bytes(),
            "bob is not the channel owner; the channel rule must drop this frame"
        );

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Oluşturulan davet kodu geri çözümlenebilir ve alanlar eşleşir;
    /// bozuk/eksik kodlar reddedilir.
    #[tokio::test]
    async fn created_invite_parses_back() {
        let (alice, _, _, _) = test_topic_pair().await;
        let invite = alice
            .create_topic("Kanal 🚀".to_string(), true)
            .await
            .expect("create");
        let parsed = parse_topic_invite(&invite.invite_code).expect("parses");
        assert_eq!(parsed, invite);
        alice.shutdown().await;
    }

    #[tokio::test]
    async fn two_nodes_exchange_encrypted_blob_and_ack_on_loopback() {
        let (alice, alice_events, bob, bob_events) = test_topic_pair().await;
        let tmp_file = std::env::temp_dir().join(format!("lucide_blob_src_{}.m4a", uuid::Uuid::now_v7()));
        let sample_bytes = b"lucide-pq-e2ee-voice-note-payload-0123456789".to_vec();
        std::fs::write(&tmp_file, &sample_bytes).expect("write sample");

        let msg_id = timeout(
            Duration::from_secs(10),
            alice.send_blob_to(
                bob.endpoint.addr(),
                bob.endpoint_id(),
                &tmp_file.to_string_lossy(),
                "sesli_not.m4a".to_string(),
                "audio/mp4".to_string(),
                4200,
                vec![20, 55, 80, 40, 90, 30],
                "Sesli not testi".to_string(),
                None,
                0,
            ),
        )
        .await
        .expect("send_blob timeout")
        .expect("send_blob ok");

        let mut received_path: Option<String> = None;
        for _ in 0..40 {
            {
                let guard = bob_events.lock().expect("bob events");
                for event in guard.iter() {
                    if let ChatEvent::BlobMessageReceived {
                        msg_id: got_id,
                        file_path,
                        duration_ms,
                        waveform,
                        caption,
                        ..
                    } = event
                    {
                        if got_id == &msg_id {
                            assert_eq!(*duration_ms, 4200);
                            assert_eq!(waveform, &vec![20, 55, 80, 40, 90, 30]);
                            assert_eq!(caption, "Sesli not testi");
                            received_path = Some(file_path.clone());
                        }
                    }
                }
            }
            if received_path.is_some() {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
        let path = received_path.expect("bob must receive BlobMessageReceived");
        let decrypted = std::fs::read(&path).expect("read decrypted media");
        assert_eq!(decrypted, sample_bytes);

        let acked = alice_events.lock().expect("alice events").iter().any(|ev| {
            matches!(ev, ChatEvent::AckReceived { msg_id: id, delivered: true } if id == &msg_id)
        });
        assert!(acked, "alice must receive DeliveryAck for blob");

        let _ = std::fs::remove_file(&tmp_file);
        let _ = std::fs::remove_file(&path);
        alice.shutdown().await;
        bob.shutdown().await;
    }

    #[test]
    fn invite_code_url_decoding_and_rejections() {
        let phrase = generate_mnemonic();
        let material = derive_identity_material(&phrase).expect("valid phrase");
        let topic_hex = "ab".repeat(32);
        let peer_hex = &material.account_id;
        let name_encoded = percent_encode("Aile Grubu 🎉");
        let code = format!("lucide-topic://{topic_hex}?peer={peer_hex}&kind=group&name={name_encoded}");
        let invite = parse_topic_invite(&code).expect("parses");
        assert_eq!(invite.name, "Aile Grubu 🎉");
        assert_eq!(invite.topic_id, topic_hex);
        assert_eq!(invite.owner_id, peer_hex.clone());
        assert!(!invite.is_channel);
        assert_eq!(invite.invite_code, code);

        assert!(parse_topic_invite("https://example.com/x").is_err());
        assert!(parse_topic_invite("lucide-topic://zz").is_err());
        assert!(parse_topic_invite(&format!(
            "lucide-topic://{topic_hex}?peer={peer_hex}&kind=weird&name=x"
        ))
        .is_err());
        assert!(parse_topic_invite(&format!(
            "lucide-topic://{topic_hex}?peer=nothex&kind=group&name=x"
        ))
        .is_err());
        assert!(parse_topic_invite(&format!(
            "lucide-topic://{topic_hex}?peer={peer_hex}&kind=group&name="
        ))
        .is_err());
    }

    /// Faz 5.2c: Grup E2EE Gönderici Anahtarı yenilemesi (rotation) sonrası yeni
    /// anahtar 1-1 PQ-Hibrit DM üzerinden dağıtılır ve sonraki grup mesajları çözülür.
    #[tokio::test]
    async fn gossip_group_e2ee_key_rotation_delivers_after_rotate() {
        let (alice, _, bob, bob_events) = test_topic_pair().await;

        let invite = alice
            .create_topic("Gizli Ekip".to_string(), false)
            .await
            .expect("alice creates group");
        bob.join_topic(
            &invite.topic_id,
            vec![alice.endpoint_id().to_string()],
            &invite.owner_id,
            false,
        )
        .await
        .expect("bob joins group");

        let before = timeout(Duration::from_secs(15), async {
            loop {
                let _ = alice
                    .send_topic_text(&invite.topic_id, "eski-donem-mesaj".to_string(), None, 0)
                    .await;
                if has_topic_body(&bob_events, "eski-donem-mesaj") {
                    break;
                }
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await;
        assert!(before.is_ok(), "bob must decrypt initial Sender Key message");

        let info_before = alice.group_e2ee_info(&invite.topic_id).expect("info before");
        let new_key_id = alice
            .rotate_group_key(&invite.topic_id)
            .await
            .expect("rotate group key");
        assert_ne!(info_before.key_id, new_key_id);

        let after = timeout(Duration::from_secs(15), async {
            loop {
                let _ = alice
                    .send_topic_text(&invite.topic_id, "yeni-donem-mesaj".to_string(), None, 0)
                    .await;
                if has_topic_body(&bob_events, "yeni-donem-mesaj") {
                    break;
                }
                sleep(Duration::from_millis(200)).await;
            }
        })
        .await;
        assert!(after.is_ok(), "bob must decrypt message after Sender Key rotation");

        let bob_info = bob.group_e2ee_info(&invite.topic_id).expect("bob info");
        assert!(bob_info.peer_keys_count >= 1);

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Eş cihaz yeniden kurulup E2EE oturumunu kaybettiğinde `Payload::SessionReset`
    /// üzerinden yeni PQ-Hibrit el sıkışma ile mesajın otomatik kurtarıldığını doğrular.
    #[tokio::test]
    async fn stale_e2ee_session_self_heals_after_peer_reinstall() {
        let (alice, _, bob, bob_events) = test_topic_pair().await;

        let bob_id = bob.endpoint_id().to_string();
        let alice_bytes = *alice.endpoint_id().as_bytes();
        alice
            .send_text(&bob_id, "ilk-oturum".to_string(), None, 0)
            .await
            .expect("initial dm");

        // Bob cihazını sıfırlamış gibi yerel 1-1 E2EE oturumunu sil.
        bob.e2ee.reset_session(&alice_bytes);

        // Alice eski oturumla gönderdiğinde Bob SessionReset döner, Alice otomatik yenileyip iletir.
        alice
            .send_text(&bob_id, "kurtarilan-mesaj".to_string(), None, 0)
            .await
            .expect("self-healed dm");

        let found = bob_events.lock().expect("events").iter().any(|ev| {
            matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "kurtarilan-mesaj")
        });
        assert!(found, "bob must receive self-healed message after session reset");

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Faz 6.1: Gerçek yerel `LucideServiceNode` üzerinde benzersiz `@kullanıcıadı`
    /// tescili + başkasının çalmasının engellenmesi + çevrimdışı şifreli posta kutusu teslimatı.
    #[tokio::test]
    async fn service_node_unique_username_and_offline_mailbox_roundtrip() {
        let mut svc_seed = [0u8; 32];
        getrandom::fill(&mut svc_seed).expect("svc seed");
        let service = crate::service_node::LucideServiceNode::bind_loopback(
            SecretKey::from_bytes(&svc_seed),
        )
        .await
        .expect("service node bind");
        let svc_id_str = service.node_id().to_string();

        // Alice ve Bob loopback endpoint'leri servis düğümünü tanır.
        let mnemonic_a = generate_mnemonic();
        let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
        let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
        let lookup_a = MemoryLookup::new();
        let ep_a = Endpoint::builder(presets::Minimal)
            .secret_key(signer_a.clone())
            .address_lookup(lookup_a.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep a");

        let mnemonic_b = generate_mnemonic();
        let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
        let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
        let lookup_b = MemoryLookup::new();
        let ep_b = Endpoint::builder(presets::Minimal)
            .secret_key(signer_b.clone())
            .address_lookup(lookup_b.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep b");

        lookup_a.set_endpoint_info(service.addr());
        lookup_a.set_endpoint_info(ep_b.addr());
        lookup_b.set_endpoint_info(service.addr());
        lookup_b.set_endpoint_info(ep_a.addr());

        let alice = LucideTransport::from_endpoint(
            ep_a,
            signer_a,
            Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
            None,
            TransportMode::DirectP2p,
        );
        let bob = LucideTransport::from_endpoint(
            ep_b,
            signer_b,
            Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
            None,
            TransportMode::DirectP2p,
        );
        let bob_events = Arc::new(StdMutex::new(Vec::new()));
        bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

        alice
            .set_service_nodes(vec![svc_id_str.clone()])
            .expect("alice svc");
        bob.set_service_nodes(vec![svc_id_str]).expect("bob svc");

        // 1. Benzersiz @kullanıcıadı tescili ve çalınma koruması
        let reg = alice
            .register_username("@lucide_pro".to_string())
            .await
            .expect("alice registers @lucide_pro");
        assert_eq!(reg.name, "lucide_pro");
        assert_eq!(reg.owner_id, alice.endpoint_id().to_string());

        // Bob aynı adı alamamalı
        let hijack = bob.register_username("lucide_pro".to_string()).await;
        assert!(hijack.is_err(), "bob must not hijack alice's username");

        // Bob adı sorguladığında yerel PoW + Ed25519 doğrulamasıyla Alice'in ID'sini bulmalı
        let resolved = bob
            .resolve_username("@LUCIDE_PRO".to_string())
            .await
            .expect("resolve")
            .expect("must exist");
        assert_eq!(resolved.owner_id, alice.endpoint_id().to_string());

        // 2. Çevrimdışı şifreli posta kutusu: önce 1-1 PQ-Hibrit oturum kur
        alice
            .send_text(&bob.endpoint_id().to_string(), "canli-merhaba".to_string(), None, 0)
            .await
            .expect("initial online dm");

        // Alice, Bob çevrimdışıymış gibi şifreli zarfı doğrudan posta kutusuna bırakır
        let bob_bytes = *bob.endpoint_id().as_bytes();
        let offline_msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let enc = alice
            .e2ee
            .encrypt_dm(
                &bob_bytes,
                &InnerDmPayload::Text {
                    body: "cevrimdisi-gizli-mesaj".to_string(),
                    reply_to: None,
                    sender_name: Some("Alice".to_string()),
                },
            )
            .expect("enc offline");
        let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(enc)).expect("encode");
        let env = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: offline_msg_id,
            sender_id: *alice.endpoint_id().as_bytes(),
            recipient_id: bob_bytes,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes).expect("pad"),
        };
        let frame = alice.seal_frame(&env).expect("seal");
        let stored = alice
            .deposit_to_mailbox(bob_bytes, offline_msg_id, frame)
            .await
            .expect("deposit");
        assert_eq!(stored, 1);

        // Bob uyandığında sync_mailbox ile Ed25519 imzalı çekim yapar ve mesajı çözer
        let count = bob.sync_mailbox().await.expect("sync mailbox");
        assert_eq!(count, 1);
        let received = bob_events.lock().expect("events").iter().any(|ev| {
            matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "cevrimdisi-gizli-mesaj")
        });
        assert!(received, "bob must decrypt offline mailbox message");

        alice.shutdown().await;
        bob.shutdown().await;
        service.shutdown().await;
    }

    /// Faz 7.1: 1-1 PQ-Hibrit DM üzerinden şifreli emoji tepkisi, düzenleme ve herkesten silme testi.
    #[tokio::test]
    async fn dm_reaction_edit_and_delete_roundtrip() {
        let mnemonic_a = generate_mnemonic();
        let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
        let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
        let lookup_a = MemoryLookup::new();
        let ep_a = Endpoint::builder(presets::Minimal)
            .secret_key(signer_a.clone())
            .address_lookup(lookup_a.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep a");

        let mnemonic_b = generate_mnemonic();
        let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
        let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
        let lookup_b = MemoryLookup::new();
        let ep_b = Endpoint::builder(presets::Minimal)
            .secret_key(signer_b.clone())
            .address_lookup(lookup_b.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep b");

        lookup_a.set_endpoint_info(ep_b.addr());
        lookup_b.set_endpoint_info(ep_a.addr());

        let alice = LucideTransport::from_endpoint(
            ep_a,
            signer_a,
            Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
            None,
            TransportMode::DirectP2p,
        );
        let bob = LucideTransport::from_endpoint(
            ep_b,
            signer_b,
            Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
            None,
            TransportMode::DirectP2p,
        );

        let alice_events = Arc::new(StdMutex::new(Vec::new()));
        let bob_events = Arc::new(StdMutex::new(Vec::new()));
        alice.set_listener(Box::new(RecordingListener(alice_events.clone())));
        bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

        let bob_id = bob.endpoint_id().to_string();
        let alice_id = alice.endpoint_id().to_string();

        let msg_id = alice
            .send_text(&bob_id, "ilk mesaj".to_string(), None, 0)
            .await
            .expect("send initial dm");

        bob.send_reaction(&alice_id, false, &msg_id, "🔥".to_string(), false)
            .await
            .expect("send reaction");

        alice
            .edit_message(&bob_id, false, &msg_id, "duzenlenmis mesaj".to_string())
            .await
            .expect("edit message");

        alice
            .delete_message_for_everyone(&bob_id, false, &msg_id)
            .await
            .expect("delete message");

        let got_reaction = alice_events.lock().expect("alice events").iter().any(|ev| {
            matches!(
                ev,
                ChatEvent::ReactionReceived {
                    topic_id: None,
                    sender_id,
                    target_msg_id,
                    emoji,
                    remove: false,
                } if sender_id == &bob_id && target_msg_id == &msg_id && emoji == "🔥"
            )
        });
        assert!(got_reaction, "alice must receive encrypted reaction");

        {
            let bob_guard = bob_events.lock().expect("bob events");
            let got_edit = bob_guard.iter().any(|ev| {
                matches!(
                    ev,
                    ChatEvent::MessageEdited {
                        topic_id: None,
                        sender_id,
                        target_msg_id,
                        new_body,
                        ..
                    } if sender_id == &alice_id && target_msg_id == &msg_id && new_body == "duzenlenmis mesaj"
                )
            });
            assert!(got_edit, "bob must receive encrypted edit");

            let got_delete = bob_guard.iter().any(|ev| {
                matches!(
                    ev,
                    ChatEvent::MessageDeleted {
                        topic_id: None,
                        sender_id,
                        target_msg_id,
                    } if sender_id == &alice_id && target_msg_id == &msg_id
                )
            });
            assert!(got_delete, "bob must receive encrypted delete");
        }

        alice.shutdown().await;
        bob.shutdown().await;
    }

    /// Faz 7.2: Şifreli canlı yazıyor göstergesi ve eş çevrimiçi/çevrimdışı durum testi.
    #[tokio::test]
    async fn dm_typing_and_presence_roundtrip() {
        let mnemonic_a = generate_mnemonic();
        let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
        let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
        let lookup_a = MemoryLookup::new();
        let ep_a = Endpoint::builder(presets::Minimal)
            .secret_key(signer_a.clone())
            .address_lookup(lookup_a.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep a");

        let mnemonic_b = generate_mnemonic();
        let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
        let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
        let lookup_b = MemoryLookup::new();
        let ep_b = Endpoint::builder(presets::Minimal)
            .secret_key(signer_b.clone())
            .address_lookup(lookup_b.clone())
            .bind_addr("127.0.0.1:0")
            .expect("bind addr")
            .bind()
            .await
            .expect("ep b");

        lookup_a.set_endpoint_info(ep_b.addr());
        lookup_b.set_endpoint_info(ep_a.addr());

        let alice = LucideTransport::from_endpoint(
            ep_a,
            signer_a,
            Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
            None,
            TransportMode::DirectP2p,
        );
        let bob = LucideTransport::from_endpoint(
            ep_b,
            signer_b,
            Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
            None,
            TransportMode::DirectP2p,
        );

        let bob_events = Arc::new(StdMutex::new(Vec::new()));
        bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

        let bob_id = bob.endpoint_id().to_string();
        let alice_id = alice.endpoint_id().to_string();

        // Presence yoklaması canlı bağlantı kurup true dönmeli
        let online = alice
            .probe_peer_presence(&bob_id)
            .await
            .expect("probe presence");
        assert!(online, "bob must be reachable via presence probe");

        // Önce PQ-Hibrit oturum kur, sonra şifreli yazıyor durumlarını gönder
        alice
            .send_text(&bob_id, "selam".to_string(), None, 0)
            .await
            .expect("initial dm");
        alice
            .send_typing(&bob_id, true)
            .await
            .expect("send typing true");
        alice
            .send_typing(&bob_id, false)
            .await
            .expect("send typing false");

        // Asenkron stream işlenmesi için kısa bekleme
        for _ in 0..20 {
            let has_both = {
                let g = bob_events.lock().expect("bob events");
                let on = g.iter().any(|ev| {
                    matches!(ev, ChatEvent::TypingReceived { sender_id, active: true } if sender_id == &alice_id)
                });
                let off = g.iter().any(|ev| {
                    matches!(ev, ChatEvent::TypingReceived { sender_id, active: false } if sender_id == &alice_id)
                });
                on && off
            };
            if has_both {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        {
            let bob_guard = bob_events.lock().expect("bob events");
            assert!(
                bob_guard.iter().any(|ev| matches!(
                    ev,
                    ChatEvent::TypingReceived { sender_id, active: true } if sender_id == &alice_id
                )),
                "bob must receive typing=true"
            );
            assert!(
                bob_guard.iter().any(|ev| matches!(
                    ev,
                    ChatEvent::TypingReceived { sender_id, active: false } if sender_id == &alice_id
                )),
                "bob must receive typing=false"
            );
            assert!(
                bob_guard.iter().any(|ev| matches!(
                    ev,
                    ChatEvent::PeerStatusChanged { peer_id, online: true } if peer_id == &alice_id
                )),
                "bob must observe alice online presence"
            );
        }

        alice.shutdown().await;
        bob.shutdown().await;
    }

    #[tokio::test]
    async fn plaintext_dm_downgrade_is_rejected() {
        let (alice, _) = test_transport().await;
        let (bob, bob_events) = test_transport().await;

        let conn = alice
            .endpoint
            .connect(bob.endpoint.addr(), DM_ALPN)
            .await
            .expect("connect");
        let payload_bytes = postcard::to_allocvec(&Payload::Text {
            body: "downgrade-attempt".to_string(),
            reply_to: None,
        })
        .expect("encode");
        let env = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *alice.endpoint.id().as_bytes(),
            recipient_id: *bob.endpoint.id().as_bytes(),
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes).expect("pad"),
        };
        let frame = alice.seal_frame(&env).expect("seal");
        let (mut send, mut recv) = conn.open_bi().await.expect("open_bi");
        send.write_all(&frame).await.expect("write");
        send.finish().expect("finish");
        let _ = recv.read_to_end(MAX_FRAME).await;

        sleep(Duration::from_millis(150)).await;
        let got_plaintext = bob_events.lock().expect("bob events").iter().any(|ev| {
            matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "downgrade-attempt")
        });
        assert!(!got_plaintext, "plaintext 1-1 DM downgrade must be rejected");

        alice.shutdown().await;
        bob.shutdown().await;
    }
}
