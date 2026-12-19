//! Faz 4.1 canlı P2P taşıma katmanı (bkz. `docs/PROTOCOL.md` v0.5).
//!
//! - Saf Rust `iroh` QUIC endpoint'i; Ed25519 kimliği `iroh::SecretKey` olarak
//!   beslenir, böylece **`iroh::EndpointId` == Lucide `Account ID`** olur.
//! - ALPN `/lucide/dm/1` üzerinde çift yönlü (bi-stream) akışlar: her çerçeve
//!   `postcard` ile serileştirilir, sabit kova boyutuna (1024 / 4096 / 16384 B)
//!   doldurulur ve Ed25519 ile imzalanır.
//! - `TransportMode::DirectP2p`: doğrudan QUIC + UDP hole punching + şifreli
//!   relay yedeği. `TransportMode::RelayOnly`: IP taşıyıcıları kapatılır,
//!   tüm trafik yalnızca şifreli relay üzerinden akar (IP gizli).
//! - Mesaj kabul edilince göndericiye aynı bi-stream üzerinden `DeliveryAck`
//!   döner; `ChatEventListener` `MessageReceived` / `AckReceived` alır.
//! - `on_network_changed()` -> `Endpoint::network_change()` (Android
//!   `P2PForegroundService` burayı tetikler).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use iroh::endpoint::presets;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, EndpointId, PublicKey, RelayMap, RelayMode, SecretKey};
use iroh::Watcher as _;
use tokio::task::JoinSet;

use crate::ffi::CoreError;
use crate::identity::{hex_decode, hex_encode};

/// ALPN for 1-1 direct messaging (frozen in `docs/PROTOCOL.md`).
pub(crate) const DM_ALPN: &[u8] = b"/lucide/dm/1";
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
        msg_id: String,
        text: String,
        reply_to: Option<String>,
        timestamp_ms: u64,
        ttl_sec: u32,
    },
    /// Gönderdiğimiz mesaj için DeliveryAck alındı.
    AckReceived {
        msg_id: String,
        delivered: bool,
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
            .alpns(vec![DM_ALPN.to_vec()])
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
        Ok(Self::from_endpoint(endpoint, signer, mode))
    }

    /// Önceden bağlanmış bir endpoint üzerinden taşıma katmanını kurar
    /// (testler loopback builder'ı buradan geçirir).
    fn from_endpoint(endpoint: Endpoint, signer: SecretKey, mode: TransportMode) -> Arc<Self> {
        let transport = Arc::new(Self {
            endpoint,
            signer,
            mode,
            listener: Mutex::new(None),
            tasks: Mutex::new(JoinSet::new()),
            managed_conns: Mutex::new(HashSet::new()),
            relay: Mutex::new(RelaySnapshot::default()),
            closed: AtomicBool::new(false),
        });
        let acceptor = transport.clone();
        transport.spawn(async move { acceptor.accept_loop().await });
        let watcher = transport.clone();
        transport.spawn(async move { watcher.relay_watch_task().await });
        transport
    }

    /// Canlı olay dinleyicisini kurar (Kotlin `ChatEventListener`).
    /// Kurulum anında mevcut relay durumunu `PeerStatusChanged` ile anında
    /// bildirir; sonraki değişimler relay izleme görevinden gelir.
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
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let payload_bytes = postcard::to_allocvec(&Payload::Text {
            body: text,
            reply_to,
        })
        .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id,
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: *peer.as_bytes(),
            timestamp_ms: unix_ms(),
            ttl_sec,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;

        let conn = self.endpoint.connect(addr, DM_ALPN).await.map_err(|error| {
            CoreError::Network(format!("peer unreachable: {error}"))
        })?;
        self.ensure_conn_task(&conn, peer);
        let (mut send, mut recv) = conn.open_bi().await.map_err(|error| {
            CoreError::Network(format!("stream open failed: {error}"))
        })?;
        send.write_all(&frame)
            .await
            .map_err(|error| CoreError::Network(format!("send failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("stream finish failed: {error}")))?;

        let ack_frame = recv
            .read_to_end(MAX_FRAME)
            .await
            .map_err(|error| CoreError::Network(format!("delivery ack failed: {error}")))?;
        let ack_envelope = self.verify_frame(&ack_frame)?;
        if ack_envelope.sender_id != *peer.as_bytes() {
            return Err(CoreError::Network("ack sender mismatch".to_string()));
        }
        match decode_payload(&ack_envelope)? {
            Payload::DeliveryAck { target_msg_id } => {
                if target_msg_id != msg_id {
                    return Err(CoreError::Network("ack target mismatch".to_string()));
                }
                let msg_id_hex = hex_encode(&msg_id);
                self.emit(ChatEvent::AckReceived {
                    msg_id: msg_id_hex.clone(),
                    delivered: true,
                });
                Ok(msg_id_hex)
            }
            _ => Err(CoreError::Network("unexpected reply to message".to_string())),
        }
    }

    /// Android ağ geçişlerinde `Endpoint::network_change()` çağrısını iletir.
    pub(crate) async fn network_change(&self) {
        self.endpoint.network_change().await;
    }

    /// Endpoint'i kapatır ve tüm taşıma görevlerini durdurur.
    pub(crate) async fn shutdown(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.tasks.lock().expect("tasks lock poisoned").abort_all();
        self.endpoint.close().await;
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

    /// Gelen bağlantıları kabul eden ana döngü.
    async fn accept_loop(self: Arc<Self>) {
        loop {
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            let incoming = match self.endpoint.accept().await {
                Some(incoming) => incoming,
                None => break,
            };
            match incoming.await {
                Ok(conn) => {
                    let remote = conn.remote_id();
                    let me = self.clone();
                    self.spawn(async move { me.handle_conn(conn, remote).await });
                }
                Err(_) => continue,
            }
        }
    }

    /// Bir bağlantı üzerindeki tüm gelen bi-stream'ları işler.
    async fn handle_conn(self: Arc<Self>, conn: Connection, remote: EndpointId) {
        loop {
            match conn.accept_bi().await {
                Ok((send, recv)) => {
                    let me = self.clone();
                    self.spawn(async move { me.handle_stream(send, recv, remote).await });
                }
                Err(_) => break,
            }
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
            Ok(Payload::Text { body, reply_to }) => {
                self.emit(ChatEvent::MessageReceived {
                    sender_id: hex_encode(&envelope.sender_id),
                    msg_id: hex_encode(&envelope.msg_id),
                    text: body,
                    reply_to: reply_to.map(|reply| hex_encode(&reply)),
                    timestamp_ms: envelope.timestamp_ms,
                    ttl_sec: envelope.ttl_sec,
                });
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
            Ok(Payload::DeliveryAck { target_msg_id }) => {
                self.emit(ChatEvent::AckReceived {
                    msg_id: hex_encode(&target_msg_id),
                    delivered: true,
                });
            }
            Err(_) => {}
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
        if envelope.recipient_id != *self.endpoint.id().as_bytes() {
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
        self.tasks
            .lock()
            .expect("tasks lock poisoned")
            .spawn(future);
    }

    fn emit(&self, event: ChatEvent) {
        if let Some(listener) = self.listener.lock().expect("listener lock poisoned").as_ref() {
            listener.on_event(event);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{derive_identity_material, generate_mnemonic};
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
        let transport = LucideTransport::from_endpoint(endpoint, signer, TransportMode::DirectP2p);
        let events = Arc::new(StdMutex::new(Vec::new()));
        transport.set_listener(Box::new(RecordingListener(events.clone())));
        (transport, events)
    }

    /// `attach_listener` anında kendi `PeerStatusChanged` durumunu bildirmeli
    /// ve `status()` tek satır tanı metni döndürmeli.
    #[tokio::test]
    async fn attach_listener_emits_immediate_peer_status() {
        let (transport, events) = test_transport().await;
        let own = transport.endpoint.id().to_string();

        let guard = events.lock().expect("events");
        assert!(
            guard.iter().any(|event| matches!(
                event,
                ChatEvent::PeerStatusChanged { peer_id, .. } if *peer_id == own
            )),
            "initial PeerStatusChanged must be delivered synchronously"
        );
        drop(guard);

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

        let bob_guard = bob_events.lock().expect("events");
        let received = bob_guard
            .iter()
            .find_map(|event| match event {
                ChatEvent::MessageReceived { .. } => Some(event),
                _ => None,
            })
            .expect("bob must have a MessageReceived");
        match received {
            ChatEvent::MessageReceived {
                sender_id,
                msg_id: received_id,
                text,
                reply_to,
                timestamp_ms,
                ttl_sec,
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
        drop(bob_guard);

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
}
