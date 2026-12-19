# PROTOCOL.md — Lucide P2P Teknik Sözleşmesi (v0.2)

Bu belge **Lucide** projesinin `rust-core` (`lucide_core`), `bridge` (Java) ve `app` (Kotlin/Compose) katmanları arasındaki **dondurulmuş protokol ve FFI sözleşmesidir**. DeepSeek / OpenCode ile kod yazarken bu dosyadaki ALPN adları, veri yapıları ve UniFFI imzaları esas alınır; sözleşme güncellenmeden çağrı tarafı değiştirilmez.

---

## 1. Mimari Karar (ADR-001): Neden `iroh` Seçildi?

Android mobil ağlar (CGNAT, Wi-Fi ↔ 4G/5G geçişi, pil kısıtları) ve Rust çekirdek mimarisi için **`iroh`** (`libp2p` yerine) temel taşıma katmanı olarak seçilmiştir.

| Kriter | `iroh` (Seçilen) | `libp2p` (Elenen) |
| :--- | :--- | :--- |
| **Mobil NAT & Relay** | QUIC + UDP hole punching + uçtan uca şifreli açık kaynak relay fallback yerleşik | Ağır Kademlia DHT ve manuel NAT/relay kurulumu; mobilde yüksek pil maliyeti |
| **Kimlik Modeli** | Her düğüm doğrudan Ed25519 `EndpointId` ile TLS el sıkışmasında doğrulanır (telefon numarasız Session tarzı kimlik) | PeerId ek kimlik/keşif katmanı gerektirir |
| **Çoklu Protokol** | Tek QUIC bağlantısında ALPN ile DM, `iroh-gossip` (grup/kanal) ve `iroh-blobs` (BLAKE3 medya) çoklama | Daha geniş API yüzeyi ve IPFS odaklı karmaşıklık |
| **Rust ↔ Android FFI** | Tek `tokio` çalışma zamanında `lucide_core` içine gömülüp ince bir UniFFI yüzeyiyle Kotlin/Java'ya açılır | Daha büyük ikili boyut ve zor bakım |

**Bilinen ödünleşim (Çevrimdışı Teslimat):** Saf P2P bağlantıda alıcı çevrimdışıysa doğrudan teslimat yapılamaz. Bu sınır, Bölüm 4'teki **Şifreli Çevrimdışı Kuyruk (Outbox + Gönüllü Mailbox)** katmanıyla çözülür.

---

## 2. Kimlik ve Anahtar Hiyerarşisi (Telefon Numarasız)

1. **Kök Sır (Root Seed):** Cihazda üretilen 12 veya 24 kelimelik BIP-39 kurtarma ifadesi → 32 baytlık `MasterSecret`.
2. **Cihaz Koruması (Java Katmanı):** `HardwareKeyStore.java`, Android Keystore (StrongBox/TEE varsa donanım destekli) ile `MasterSecret` ve SQLCipher veritabanı anahtarını sarar.
3. **Türetilmiş Anahtarlar (HKDF-SHA256 / BLAKE3 KDF):**
   - `IdentityKey (Ed25519)` → Açık anahtar = kullanıcının **Lucide Account ID**'si ve `iroh::EndpointId`'si (QR kod ile paylaşılır).
   - `PreKey / RatchetRoot (X25519)` → 1-1 uçtan uca şifreleme oturum anahtarı.
   - `DbKey (32 bayt)` → Yerel şifreli SQLite (SQLCipher) anahtarı.

---

## 3. Taşıma Katmanı ve ALPN Protokolleri

Tüm ağ trafiği tek bir `iroh::Endpoint` üzerinden, aşağıdaki ALPN tanımlayıcılarıyla çoklanır:

| ALPN | Alt Sistem | Sorumluluk |
| :--- | :--- | :--- |
| `/lucide/dm/1` | Özel akış (QUIC Bi-Stream) | 1-1 şifreli mesaj zarfları, iletildi/okundu ACK, yazıyor bilgisi, süreli mesaj silme sinyali |
| `/lucide/gossip/1` | `iroh-gossip` | Gruplar ve Telegram tarzı imzalı P2P kanallar (topic bazlı yayın) |
| `/lucide/blobs/1` | `iroh-blobs` (BLAKE3) | Fotoğraf, video, sesli not ve büyük dosya transferi (parçalı, duraklatılabilir, hash doğrulamalı) |

**Relay Politikası:** Varsayılan olarak açık kaynak n0 genel relay düğümleriyle başlanır; kullanıcı ayarlardan kendi (self-hosted) veya topluluk relay URL'lerini ekleyebilir. Relay yalnızca şifreli QUIC paketlerini taşır, içeriği göremez.

---

## 4. Kriptografi ve Çevrimdışı Teslimat

### A. Uygulama Katmanı Şifreleme (Taşıma Şifrelemesine Ek)
- **1-1 Sohbetler (DM):** X25519 anahtar anlaşması + Double Ratchet + AEAD (`ChaCha20-Poly1305`). İleri gizlilik (Forward Secrecy) ve kırılma sonrası kurtarma sağlar.
- **Gruplar:** Grup içi simetrik anahtar rotasyonlu **Sender Keys** (Faz 4) → ilerleyen fazda **MLS** yükseltmesine açık arayüz.
- **Kanallar (Broadcast):** Kanal sahibinin Ed25519 anahtarıyla imzalanmış yayın paketleri (herkes doğrulayabilir; özel kanallarda paylaşımlı kanal anahtarıyla şifreli).

### B. Çevrimdışı Teslimat (Outbox + Şifreli Mailbox)
1. Gönderici her mesajı yerel SQLite `outbox` tablosuna yazar ve alıcıya doğrudan QUIC üzerinden göndermeyi dener.
2. Alıcı çevrimdışıysa, uygulama katmanında şifrelenmiş `Envelope` (düz metin içermez, yalnızca alıcı `AccountId` karması + TTL taşır) yerel kuyrukta bekler ve yapılandırılmışsa topluluk/gönüllü şifreli mailbox düğümüne bırakılır.
3. Alıcı çevrimiçi olduğunda (`P2PForegroundService` ağ değişimini tetiklediğinde) bekleyen zarfları çeker, doğrular ve `Ack` döner; `Ack` alındığında yerel outbox temizlenir.

---

## 5. Wire Format (Mesaj Zarfı Sözleşmesi)

Serileştirme formatı: **`postcard`** (kompakt, `no_std` uyumlu, hızlı) + ilk bayt protokol sürümü (`0x01`).

```rust
pub struct Envelope {
    pub version: u8,              // 1
    pub msg_id: [u8; 16],         // UUIDv7 (zaman sıralı)
    pub sender_id: [u8; 32],      // Ed25519 Public Key
    pub recipient_id: [u8; 32],   // AccountId veya TopicId
    pub timestamp_ms: u64,        // UTC milisaniye
    pub ttl_sec: u32,             // 0 = kalıcı, >0 = süreli/kaybolan mesaj
    pub ciphertext: Vec<u8>,      // ChaCha20-Poly1305 şifreli Payload
    pub signature: [u8; 64],      // Ed25519 imza
}

pub enum Payload {
    Text { body: String, reply_to: Option<[u8; 16]> },
    Reaction { target_msg_id: [u8; 16], emoji: String },
    PinMessage { target_msg_id: [u8; 16], pinned: bool },
    VoiceNote { blob_hash: [u8; 32], duration_ms: u32, waveform: Vec<u8> },
    MediaBlob { blob_hash: [u8; 32], mime: String, file_name: String, size_bytes: u64 },
    DeliveryAck { target_msg_id: [u8; 16], kind: AckKind }, // Delivered | Read
}
```

---

## 6. Rust ↔ Kotlin / Java FFI Sözleşmesi (`rust-core/src/ffi.rs`)

Kotlin/Compose katmanı **asla** doğrudan `iroh` veya kripto türlerini görmez; yalnızca aşağıdaki yüksek seviye UniFFI sözleşmesiyle konuşur:

> **v0.2 (Faz 1 uygulaması):** `lucide_core` şu an `LucideNode::start(config: NodeConfig) -> Result<Arc<LucideNode>, CoreError>`, `account_id() -> String` ve `health_check() -> String` yüzeyini dışa aktarır (`CoreError::InvalidConfig`). `account_id()` Faz 3'e kadar deterministik stub'dır. `ChatEventListener`, `send_text`, `send_blob`, `join_topic`, `on_network_changed` ve `shutdown` sonraki fazlarda eklenecek; dinleyici parametresi `start` imzasına Faz 4'te geri eklenecektir.

```rust
// UniFFI ile Kotlin'e açılacak temel düğüm yüzeyi (v0.1)
pub struct NodeConfig {
    pub data_dir: String,          // Uygulama içi şifreli depolama dizini
    pub db_key_hex: String,        // HardwareKeyStore.java'dan gelen anahtar
    pub custom_relays: Vec<String>,
}

pub enum ChatEvent {
    PeerStatusChanged { online: bool, relay_connected: bool },
    MessageReceived { chat_id: String, msg_id: String, sender_id: String, body: String, timestamp_ms: u64 },
    AckReceived { msg_id: String, is_read: bool },
    BlobProgress { blob_hash: String, transferred: u64, total: u64 },
    Error { code: String, message: String },
}

// Ana dışa aktarılan fonksiyonlar / nesne metotları:
// LucideNode::start(config: NodeConfig, listener: Box<dyn ChatEventListener>) -> Result<Arc<LucideNode>, CoreError>
// LucideNode::account_id(&self) -> String
// LucideNode::send_text(&self, peer_id: String, text: String, reply_to: Option<String>, ttl_sec: u32) -> Result<String, CoreError>
// LucideNode::send_blob(&self, peer_id: String, file_path: String, mime: String) -> Result<String, CoreError>
// LucideNode::join_topic(&self, topic_id: String, bootstrap_peers: Vec<String>) -> Result<(), CoreError>
// LucideNode::on_network_changed(&self) -> Result<(), CoreError>   // P2PForegroundService.java tetikler
// LucideNode::shutdown(&self)
```

**Java Köprüsü (`NativeBridge.java` + `P2PForegroundService.java`) Görevi:**
- `System.loadLibrary("lucide_core")` çağrısını merkezi yönetir.
- Android `ConnectivityManager.NetworkCallback` üzerinden Wi-Fi ↔ Mobil Veri geçişlerini yakalayıp `LucideNode.on_network_changed()` çağrısını tetikler; böylece `iroh` soketleri donmadan yeni ağ yoluna geçer.

---

## 7. Versiyonlama ve DeepSeek Uygulama Kuralı

- Bu dosyadaki `Envelope`, `Payload` veya `LucideNode` imzası değiştiğinde önce `PROTOCOL.md` sürümü artırılır (`v0.1` → `v0.2`), ardından sırasıyla `rust-core` → UniFFI üretimi → Kotlin/Java katmanı güncellenir.
- Faz 1 hedefi yalnızca `LucideNode::start`, `account_id()` ve yerel iki cihaz/emülatör arasında `/lucide/dm/1` üzerinden ping mesajı doğrulamaktır.
