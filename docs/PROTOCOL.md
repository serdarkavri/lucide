# PROTOCOL.md — Lucide P2P Teknik Sözleşmesi (v0.3)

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

1. **Kök Sır (Root Seed):** Cihazda üretilen 12 kelimelik (128-bit entropi) BIP-39 İngilizce kurtarma ifadesi → `Mnemonic::to_seed("")` ile 64 baytlık `MasterSecret` (PBKDF2-HMAC-SHA512, 2048 tur). 24 kelime de doğrulamada kabul edilir.
2. **Cihaz Koruması (Java Katmanı):** `HardwareKeyStore.java`, Android Keystore (StrongBox/TEE varsa donanım destekli) AES-256-GCM anahtarıyla kurtarma ifadesini şifreler; prefs'e yalnızca `iv || ciphertext` (Base64) yazılır, düz metin asla kalıcı olmaz.
3. **Türetilmiş Anahtarlar (BLAKE3 KDF, sözleşme donduruldu):**
   - `IdentityKey (Ed25519)` = `SigningKey::from_bytes(blake3::derive_key("lucide-identity-ed25519-v1", seed))` → açık anahtar = **Lucide Account ID** (64 hex) ve `iroh::EndpointId`'si.
   - `DbKey (32 bayt)` = `blake3::derive_key("lucide-db-key-v1", seed)` → yerel şifreli SQLite anahtarı (Faz 3.2).
   - `PreKey / RatchetRoot (X25519)` → Faz 4'te ayrı domain-separation context'leriyle eklenecek.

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

> **v0.3 (Faz 3.1 uygulaması):** `NodeConfig` artık `mnemonic: String` taşır; `account_id()` deterministik stub değil, BIP-39 → BLAKE3 KDF → gerçek Ed25519 açık anahtarıdır. Yeni serbest fonksiyonlar: `generate_mnemonic() -> String`, `validate_mnemonic(phrase: String) -> bool`, `identity_from_mnemonic(phrase: String) -> Result<IdentityKeys, CoreError>` (`IdentityKeys { account_id, db_key_hex }`). `CoreError` artık `InvalidMnemonic` varyantı taşır. `ChatEventListener`, `send_text`, `send_blob`, `join_topic`, `on_network_changed` ve `shutdown` sonraki fazlarda eklenecek.

```rust
// UniFFI ile Kotlin'e açılan kimlik yüzeyi (v0.3)
pub struct NodeConfig {
    pub data_dir: String,          // Uygulama içi şifreli depolama dizini
    pub mnemonic: String,          // BIP-39 İngilizce kurtarma ifadesi (12/24 kelime)
    pub custom_relays: Vec<String>,
}

pub struct IdentityKeys {
    pub account_id: String,        // Ed25519 açık anahtar, 64 lowercase hex
    pub db_key_hex: String,        // blake3 KDF türevli 32 bayt DB anahtarı, 64 hex
}

pub enum CoreError {
    InvalidConfig(String),
    InvalidMnemonic(String),
}

// Serbest fonksiyonlar:
// generate_mnemonic() -> String
// validate_mnemonic(phrase: String) -> bool
// identity_from_mnemonic(phrase: String) -> Result<IdentityKeys, CoreError>

// Ana dışa aktarılan nesne metotları:
// LucideNode::start(config: NodeConfig) -> Result<Arc<LucideNode>, CoreError>
// LucideNode::account_id(&self) -> String
// LucideNode::health_check(&self) -> String
// LucideNode::send_text(&self, peer_id: String, text: String, reply_to: Option<String>, ttl_sec: u32) -> Result<String, CoreError>   // Faz 4
// LucideNode::send_blob(&self, peer_id: String, file_path: String, mime: String) -> Result<String, CoreError>                       // Faz 5
// LucideNode::join_topic(&self, topic_id: String, bootstrap_peers: Vec<String>) -> Result<(), CoreError>                            // Faz 5
// LucideNode::on_network_changed(&self) -> Result<(), CoreError>   // P2PForegroundService.java tetikler (Faz 4)
// LucideNode::shutdown(&self)                                      // Faz 4
```

**Java Köprüsü (`NativeBridge.java` + `HardwareKeyStore.java` + `P2PForegroundService.java`) Görevi:**
- `System.loadLibrary("lucide_core")` çağrısını merkezi yönetir.
- `HardwareKeyStore` BIP-39 kurtarma ifadesini Android Keystore AES-256-GCM ile şifreler/çözer (`saveEncryptedSeed` / `loadEncryptedSeed`); düz metin seed asla `SharedPreferences` veya log'lara yazılmaz.
- Android `ConnectivityManager.NetworkCallback` üzerinden Wi-Fi ↔ Mobil Veri geçişlerini yakalayıp `LucideNode.on_network_changed()` çağrısını tetikler; böylece `iroh` soketleri donmadan yeni ağ yoluna geçer.

---

## 7. Versiyonlama ve DeepSeek Uygulama Kuralı

- Bu dosyadaki `Envelope`, `Payload` veya `LucideNode` imzası değiştiğinde önce `PROTOCOL.md` sürümü artırılır (`v0.2` → `v0.3`), ardından sırasıyla `rust-core` → UniFFI üretimi → Kotlin/Java katmanı güncellenir.
- Faz 1 hedefi yalnızca `LucideNode::start`, `account_id()` ve yerel iki cihaz/emülatör arasında `/lucide/dm/1` üzerinden ping mesajı doğrulamaktır.
