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

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iroh::endpoint::presets;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, PublicKey, RelayMap, RelayMode, SecretKey};
use iroh::Watcher as _;
use iroh_gossip::Gossip;
use tokio::task::JoinSet;

use crate::e2ee::{E2eeManager, InnerDmPayload, InnerGroupPayload, PreKeyBundle};
use crate::ffi::CoreError;
use crate::mls::MlsManager;
mod blobs;
mod codec;
mod gossip;
mod service_client;

use blobs::BlobProtocolHandler;
use gossip::TopicState;
pub(crate) use codec::parse_topic_invite;
use codec::{
    decode_payload, pad_payload, parse_endpoint_id, sanitize_display_name,
    sanitize_reaction_emoji, short_diagnostic, unix_ms, EnvelopeV1, Payload, MAX_FRAME,
    MAX_PAYLOAD, WIRE_VERSION,
};
use crate::identity::{hex_decode, hex_encode};

/// ALPN for 1-1 direct messaging (frozen in `docs/PROTOCOL.md`).
pub(crate) const DM_ALPN: &[u8] = b"/lucide/dm/1";
/// ALPN for group/channel broadcast (`iroh-gossip`, frozen in `docs/PROTOCOL.md`).
pub(crate) const GOSSIP_ALPN: &[u8] = b"/lucide/gossip/1";
/// ALPN for BLAKE3 content-addressed encrypted media & voice-note transfers (Faz 5.2b).
pub(crate) const BLOBS_ALPN: &[u8] = b"/lucide/blobs/1";
/// Timeout for end-to-end encrypted blob upload + peer pull + DeliveryAck.
pub(crate) const BLOB_TIMEOUT: Duration = Duration::from_secs(60);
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
    /// Faz 13: RFC 9420 OpenMLS grup E2EE yöneticisi.
    pub(super) mls: Arc<MlsManager>,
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
        mls: Arc<MlsManager>,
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
        Ok(Self::from_endpoint(endpoint, signer, e2ee, mls, data_dir, mode))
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
        mls: Arc<MlsManager>,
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
            mls,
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
                    Ok(InnerDmPayload::MlsKeyPackage {
                        topic_id,
                        key_package,
                    }) => {
                        let topic_state = self
                            .topics
                            .lock()
                            .expect("topics lock poisoned")
                            .get(&topic_id)
                            .cloned();
                        let added = match topic_state.as_ref() {
                            Some(st) if !st.is_channel => {
                                // Eğer yönetici olarak eski bir grupta MLS henüz açılmadıysa oluştur.
                                if !self.mls.has_group(topic_id)
                                    && st.owner_id == self.endpoint.id()
                                {
                                    let _ = self.mls.create_group(topic_id);
                                }
                                self.mls.add_member_from_key_package(
                                    topic_id,
                                    envelope.sender_id,
                                    &key_package,
                                )
                            }
                            _ => Err(CoreError::Network("mls group not active".to_string())),
                        };
                        match added {
                            Ok(output) => {
                                self.send_delivery_ack(&envelope, send).await;
                                if let Some(st) = topic_state {
                                    st.peers.lock().expect("peers lock poisoned").insert(remote);
                                    let me = self.clone();
                                    self.spawn(async move {
                                        for commit in output.commits {
                                            let _ = me.broadcast_mls_bytes(&st, commit).await;
                                        }
                                        let _ = me
                                            .send_mls_welcome_to_peer(
                                                topic_id,
                                                remote,
                                                output.welcome,
                                            )
                                            .await;
                                    });
                                }
                            }
                            Err(_) => {
                                let _ = send.finish();
                            }
                        }
                    }
                    Ok(InnerDmPayload::MlsWelcome { topic_id, welcome }) => {
                        if self.mls.join_from_welcome(topic_id, &welcome).is_ok() {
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
                                    self.drain_pending_mls_messages(&st);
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
            Ok(Payload::MlsMessage(_)) => {
                let _ = send.finish();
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

#[cfg(test)]
use codec::percent_encode;
#[cfg(test)]
mod tests;
