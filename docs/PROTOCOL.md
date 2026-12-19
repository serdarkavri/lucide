# PROTOCOL.md — Lucide Yüksek Güvenlikli P2P Teknik Sözleşmesi (v0.6)

Bu belge **Lucide** projesinin `rust-core` (`lucide_core`), `bridge` (Java) ve `app` (Kotlin/Compose) katmanları arasındaki **dondurulmuş kriptografi, taşıma ve FFI sözleşmesidir**. DeepSeek / OpenCode ile kod yazarken bu dosyadaki ALPN adları, kripto ilkeleri, veri yapıları ve UniFFI imzaları esas alınır; sözleşme güncellenmeden çağrı tarafı değiştirilmez.

---

## 1. Mimari Kararlar (ADR)

### ADR-001: Taşıma Katmanı — `iroh` (`libp2p` yerine)
Android mobil ağlar (CGNAT, Wi-Fi ↔ 4G/5G geçişi, pil kısıtları) için **`iroh`** temel taşıma katmanıdır:
- Yerleşik QUIC + UDP hole punching + uçtan uca şifreli açık kaynak relay fallback.
- Her düğüm doğrudan Ed25519 `EndpointId` ile TLS el sıkışmasında doğrulanır (telefon numarasız kimlik).
- Tek QUIC bağlantısında ALPN ile DM (`/lucide/dm/1`), grup/kanal (`/lucide/gossip/1` — `iroh-gossip`) ve BLAKE3 medya (`/lucide/blobs/1` — `iroh-blobs`) çoklanır.

### ADR-002: Denetlenmiş E2EE + Post-Kuantum Hibrit Koruma
Kendi kripto protokolümüzü sıfırdan icat etmek yerine **bağımsız denetimden geçmiş saf Rust kütüphaneleri** + **NIST FIPS 203 Post-Kuantum (ML-KEM)** hibrit katmanı kullanılır:
- **1-1 ve Grup E2EE Motoru:** **`vodozemac`** (bağımsız denetimden geçmiş saf Rust Olm Double Ratchet + Megolm oturum motoru; C/OpenSSL bağımlılığı olmadan `cargo-ndk` ile Android'e temiz derlenir). Büyük gruplar için `E2eeEngine` soyutlaması ileride **`openmls`** (IETF RFC 9420) geçişine açık tutulur.
- **Post-Kuantum Hibrit Anahtar Anlaşması (PQ-Hybrid):** Klasik X25519 oturum başlangıcına **ML-KEM-768** (saf Rust `ml-kem`, NIST FIPS 203) ortak sırrı eklenir:
  `HybridSharedSecret = BLAKE3_KDF("lucide-pq-v1", X25519_SS || MLKEM768_SS)`
  Bu sayede *"bugün şifreli trafiği topla, yarın kuantum bilgisayarla çöz"* (Harvest Now, Decrypt Later) saldırıları engellenir.
- **Sıfır Bellek İzi (`zeroize` + `secrecy`):** Tüm özel anahtarlar, BIP-39 kurtarma ifadeleri, ara KDF çıktıları ve çözülmüş düz metin tamponları `Zeroizing<T>` / `SecretBox<T>` içinde tutulur ve kapsamdan çıkarken RAM'den sıfırlanır.

---

## 2. Kimlik, Anahtar Hiyerarşisi ve Cihaz Sertleştirme

1. **Kök Sır (Root Seed):** Cihazda üretilen 12 (veya 24) kelimelik BIP-39 kurtarma ifadesi → `Zeroizing<[u8; 64]>` BIP-39 seed.
2. **Donanım Koruması (`HardwareKeyStore.java`):** Android Keystore (`AES/GCM/NoPadding`, 256-bit, TEE/StrongBox varsa donanım destekli) ile kurtarma ifadesini ve yerel veritabanı anahtarını şifreli saklar. Düz metin seed asla `SharedPreferences` veya log'lara yazılmaz.
3. **Deterministik Anahtar Türetimi (`BLAKE3 derive_key`):**
   - `"lucide-identity-ed25519-v1"` → Ed25519 imza/kimlik anahtarı (`PublicKey` = 64 hex karakterlik **Lucide Account ID** ve `iroh::EndpointId`).
   - `"lucide/v1/e2ee-x25519"` → `vodozemac` hesap anahtarı + tek kullanımlık PreKey'ler.
   - `"lucide/v1/pq-mlkem768"` → ML-KEM-768 kapsülleme/çözme anahtar çifti.
   - `"lucide-db-key-v1"` → 32 baytlık yerel şifreli depolama (ChaCha20-Poly1305) anahtarı (`db_key`).
4. **MITM Koruması (Güvenlik Numarası / SAS):** İki cihazın `AccountId` + `ML-KEM` açık anahtar karması `BLAKE3` ile 12 haneli/QR **Güvenlik Numarası (`safety_number`)** üretir; yüksek riskli sohbetlerde karşılıklı doğrulama yapılır.

---

## 3. Taşıma Katmanı, IP Gizliliği ve ALPN Protokolleri

| ALPN | Alt Sistem | Sorumluluk |
| :--- | :--- | :--- |
| `/lucide/dm/1` | QUIC Bi-Stream | 1-1 PQ-Hibrit + `vodozemac` E2EE zarflar, ACK, yazıyor bilgisi, süreli mesaj |
| `/lucide/gossip/1` | `iroh-gossip` | Gruplar (üye imzalı yayın) ve Ed25519 imzalı P2P kanallar (yalnız owner yayın) |
| `/lucide/blobs/1` | `iroh-blobs` (BLAKE3) | Şifreli fotoğraf, video, sesli not ve parçalı dosya transferi |

### IP Gizlilik Modları (`TransportMode`)
- **`DirectP2p` (Hız Modu):** Doğrudan QUIC + UDP hole punching; gerektiğinde şifreli relay fallback.
- **`RelayOnly` (Yüksek Gizlilik Modu):** Doğrudan UDP bağlantısı kapatılır; tüm trafik yalnızca şifreli (tercihen kullanıcının seçtiği self-hosted/topluluk) relay düğümleri üzerinden akar, karşı tarafa gerçek IP adresi gösterilmez.
- **`OnionTor` (Yol Haritası — Faz 5+):** Saf Rust Tor istemcisi (`arti`) üzerinden soğan yönlendirmeli taşıma eklentisi için ayrılmış arayüz.

### Trafik Analizi Koruması (Sabit Blok Doldurma / Padding)
Şifreleme öncesi her `Payload` bayt dizisi uzunluk önekiyle birlikte en yakın sabit kova boyutuna doldurulur (**1024 B**, **4096 B** veya **16384 B**). Böylece ağ dinleyicisi kısa/uzun mesaj ayrımı yapamaz.

---

## 4. Çevrimdışı Teslimat (Outbox + Şifreli Mailbox)

1. Gönderici her mesajı yerel şifreli `outbox` tablosuna yazar ve alıcıya doğrudan (veya `RelayOnly`) QUIC ile göndermeyi dener.
2. Alıcı çevrimdışıysa, yalnızca şifreli ve doldurulmuş `Envelope` (düz metin veya gönderici kimliği açık değildir; yalnızca alıcı kör karması + TTL taşır) yerel kuyrukta bekler ve yapılandırılmışsa gönüllü şifreli mailbox düğümüne bırakılır.
3. Alıcı çevrimiçi olduğunda (`P2PForegroundService` ağ değişimini tetiklediğinde) zarfları çeker, doğrular ve `DeliveryAck` döner.

---

## 5. Wire Format (`v0.5` — `postcard` + Ed25519 İmza)

Faz 4.1'de uygulanan gerçek çerçeve (`rust-core/src/network.rs`): yük, QUIC/TLS 1.3 taşıma
şifrelemesi içinde taşınır; **1-1 E2EE (`vodozemac` + `ml-kem` PQ-Hybrid) Faz 4.2'de bu yükün
yerine geçecektir**. Her çerçeve şu düzendedir:

```text
frame := postcard(EnvelopeV1) || Ed25519Signature(64 B)
```

```rust
pub struct EnvelopeV1 {
    pub version: u8,               // 1 (wire v0.5)
    pub msg_id: [u8; 16],          // UUIDv7 (zaman sıralı)
    pub sender_id: [u8; 32],       // Ed25519 Public Key == iroh EndpointId == Account ID
    pub recipient_id: [u8; 32],    // hedef Account ID
    pub timestamp_ms: u64,         // UTC milisaniye
    pub ttl_sec: u32,              // 0 = kalıcı, >0 = süreli mesaj
    pub padded_payload: Vec<u8>,   // postcard(Payload) + sıfır dolgu -> 1024/4096/16384 B kova
}

pub enum Payload {
    Text { body: String, reply_to: Option<[u8; 16]> },
    DeliveryAck { target_msg_id: [u8; 16] },
}
```

- **İmza:** `postcard(EnvelopeV1)` baytlarının tamamı göndericinin Ed25519 anahtarıyla
  (`iroh::SecretKey::sign`, hesap anahtarının kendisi) imzalanır; alıcı `verify` ile doğrular
  ve ayrıca `sender_id == bağlantının TLS-doğrulanmış eş kimliği` kontrolünü yapar.
- **Kova doldurma:** `postcard(Payload)` uzunluğu en yakın 1024 / 4096 / 16384 B kovaya
  sıfırlarla tamamlanır; ağ dinleyicisi kısa/uzun mesaj ayrımı yapamaz. 16384 B'yi aşan
  yük reddedilir.
- **DeliveryAck:** alıcı, mesajı aldığı **aynı bi-stream** üzerinden imzalı ve doldurulmuş
  `DeliveryAck` döner; gönderici ack okuyana dek bekler ve `ChatEvent::AckReceived` üretir.
- Kabul edilen azami çerçeve: `16384 + 512 + 64` bayt (`MAX_FRAME`).

---

## 6. Rust ↔ Kotlin / Java FFI Sözleşmesi (`rust-core/src/ffi.rs` — `v0.5`)

Kotlin/Compose katmanı asla doğrudan `iroh`, `vodozemac` veya `ml-kem` türlerini görmez; yalnızca aşağıdaki UniFFI sözleşmesiyle konuşur:

```rust
pub enum TransportMode {
    DirectP2p,   // Kotlin: DIRECT_P2P — QUIC + UDP hole punching + şifreli relay yedeği
    RelayOnly,   // Kotlin: RELAY_ONLY — IP taşıyıcıları kapalı, yalnızca şifreli relay
}

pub struct NodeConfig {
    pub data_dir: String,
    pub mnemonic: String,             // HardwareKeyStore.java tarafından çözülen BIP-39 (Rust tarafında zeroize edilir)
    pub transport_mode: TransportMode,
    pub custom_relays: Vec<String>,
}

pub enum ChatEvent {
    PeerStatusChanged { peer_id: String, online: bool },
    MessageReceived { sender_id: String, msg_id: String, text: String, reply_to: Option<String>, timestamp_ms: u64, ttl_sec: u32 },
    TopicMessageReceived { topic_id: String, msg_id: String, sender_id: String, body: String, reply_to: Option<String>, timestamp_ms: u64, ttl_sec: u32 },
    AckReceived { msg_id: String, delivered: bool },
    Error { message: String },
}

pub struct TopicInvite {
    pub topic_id: String,     // 64 hex (32 bayt gossip TopicId)
    pub invite_code: String,  // lucide-topic://<topic_hex>?peer=<owner_id>&kind=group|channel&name=<url_encoded>
    pub owner_id: String,     // kanallarda tek meşru yayıncı
    pub is_channel: bool,
    pub name: String,
}

// UniFFI callback interface (Kotlin ChatEventListener uygular):
// fn on_event(&self, event: ChatEvent)

// Serbest UniFFI fonksiyonları:
// generate_mnemonic() -> String
// validate_mnemonic(phrase: String) -> bool

// LucideNode metotları:
// LucideNode::start(config: NodeConfig) -> Result<Arc<LucideNode>, CoreError>
// LucideNode::account_id(&self) -> String
// LucideNode::health_check(&self) -> String
// LucideNode::attach_listener(&self, listener: Box<dyn ChatEventListener>)
// LucideNode::encrypt_local_data(&self, plaintext: Vec<u8>) -> Result<Vec<u8>, CoreError>
// LucideNode::decrypt_local_data(&self, ciphertext: Vec<u8>) -> Result<Vec<u8>, CoreError>
// LucideNode::safety_number(&self, peer_id: String) -> Result<String, CoreError>  (Faz 4.2)
// LucideNode::send_text(&self, peer_id: String, text: String, reply_to: Option<String>, ttl_sec: u32) -> Result<String, CoreError>
// LucideNode::create_topic(&self, name: String, is_channel: bool) -> Result<TopicInvite, CoreError>   (Faz 5.1)
// LucideNode::parse_topic_invite(&self, code: String) -> Result<TopicInvite, CoreError>               (Faz 5.1)
// LucideNode::join_topic(&self, topic_id: String, bootstrap_peers: Vec<String>, owner_id: String, is_channel: bool) -> Result<(), CoreError>  (Faz 5.1)
// LucideNode::send_topic_text(&self, topic_id: String, text: String, reply_to: Option<String>, ttl_sec: u32) -> Result<String, CoreError>      (Faz 5.1)
// LucideNode::send_blob(&self, peer_id: String, file_path: String, mime: String) -> Result<String, CoreError>  (Faz 5)
// LucideNode::on_network_changed(&self)
// LucideNode::p2p_status(&self) -> String
// LucideNode::transport_mode(&self) -> TransportMode
// LucideNode::shutdown(&self)

// CoreError: InvalidConfig(String) | InvalidMnemonic(String) | Crypto(String) | Network(String)
```

### Faz 4.1 Canlı P2P Semantiği
- `start`, mnemonic'ten türetilen Ed25519 seed'ini doğrudan `iroh::SecretKey` olarak kullanır; **`iroh::EndpointId` == Lucide `Account ID`** (64 hex). Taşıma modu `RelayOnly` ise `clear_ip_transports()` ile doğrudan UDP adayları kapatılır; `custom_relays` boş değilse `RelayMode::Custom` kullanılır.
- `send_text`: eşe canlı QUIC bağlantısı açıp imzalı/doldurulmuş çerçeveyi gönderir, `DeliveryAck` okuyana dek bekler (20 sn zaman aşımı). Başarıda 32 hex `msg_id` döner; eş çevrimdışıysa `CoreError::Network` döner ve Kotlin mesajı `QUEUED` durumunda tutar; ack sonrası `DELIVERED` olur.
- `attach_listener` sonrası olaylar core worker thread'lerinde gelir; Kotlin uygulaması olayları ana dispatcher'a taşımalıdır (AppViewModel bunu yapar). Kurulum anında mevcut relay durumu anında `PeerStatusChanged` olarak döner; sonraki değişimler relay izleme görevinden gelir.
- `p2p_status()` tek satır tanı döndürür: bağlıysa aktif relay URL'si, değilse kısa hata nedeni (ör. `DirectP2p · relay: https://...` / `RelayOnly · relay yok · <kısa neden>`).
- `on_network_changed`: Android `P2PForegroundService` (`ConnectivityManager.NetworkCallback`) Wi-Fi ↔ 4.5G/5G geçişlerinde tetikler; Rust tarafı `Endpoint::network_change()` çağırır. Ayarlar'daki "Yenile" butonu aynı yolu kullanır.
- Android DNS: `/etc/resolv.conf` yoktur; `JNI_OnLoad` → `install_android_jni_context` sistem DNS adlarını JNI üzerinden sağlar, `DnsResolver` Cloudflare/Google DoH yedekleriyle kurulur.

### Faz 5.1 Canlı Gossip Semantiği (Grup + Kanal)
- **Çoklama:** Tek `iroh::Endpoint` üzerinde `iroh::protocol::Router` ile `/lucide/dm/1` (DM bi-stream handler) ve `/lucide/gossip/1` (`iroh-gossip` 0.103 aktörü, `max_message_size = MAX_FRAME`) birlikte çalışır; endpoint kabul döngüsünü Router devralır, `Endpoint::accept()` çağrılmaz.
- **TopicId:** Her Grup/Kanal için 32 bayt rastgele `TopicId` (64 hex). Gossip katılımı `bootstrap_peers` (en az owner Account ID'si) ile başlar; adres çözümü endpoint'in n0 DNS adres arama servislerinden yapılır.
- **Davet Kodu:** `lucide-topic://<topic_hex>?peer=<owner_account_id>&kind=group|channel&name=<url_encoded>`; `parse_topic_invite` kodu doğrular (hex uzunlukları, Ed25519 açık anahtar, kind, %XX-kodlu UTF-8 ad) ve çözümler. Oluşturan kodla birlikte `topicId` + `ownerId` + `isChannel` döner.
- **Wire format:** Topic yayınları DM ile aynı `EnvelopeV1` çerçevesini kullanır; `recipient_id` alanı `topic_id` baytlarını taşır. Alıcı önce imzayı ve `recipient_id == topic_id` koşulunu doğrular.
- **Kanal kuralı:** Kanal mesajları yalnızca oluşturanın (owner) Ed25519 anahtarıyla imzalanır; aboneler `sender_id == owner_id` kontrolünü yapar, sahte/izinsiz zarfları düşer. `send_topic_text` owner olmayan abonede `CoreError::Network` döner (Kotlin UI yazma kutusu yerine salt-okunur bant gösterir).
- **Grup kuralı:** Katılan her üye kendi Ed25519 anahtarıyla imzalı mesaj yayınlar; doğrulanmış yayınlar tüm bağlı üyelere `ChatEvent::TopicMessageReceived { topic_id, msg_id, sender_id, body, reply_to, timestamp_ms, ttl_sec }` olarak düşer.
- **Yeniden katılım:** Kotlin, Grup/Kanal kayıtlarında `topicId`/`inviteCode`/`ownerId` saklar; uygulama açılışında kayıtlı topic'lere `join_topic` ile otomatik (idempotent) yeniden katılır.

### Yerel Şifreli Depolama (`v0.4` — Faz 3.2)
- `LucideNode`, başlatmada mnemonic'ten türetilen 32 baytlık `db_key`'i `Zeroizing<[u8; 32]>` olarak tutar; mnemonic'i saklamaz ve başlatma sonunda bellekten siler.
- `encrypt_local_data`: 12 bayt OS RNG rastgele nonce üretir, `ChaCha20Poly1305` (key = `db_key`) ile şifreler ve `nonce (12 B) || ciphertext || Poly1305 tag (16 B)` döndürür.
- `decrypt_local_data`: 12 baytlık nonce'u ayırır, 28 bayttan kısa veya kimlik doğrulaması bozuk girdiyi `CoreError::Crypto` ile reddeder.
- Android `LocalChatStore`: JSON durumu `LucideNode.encryptLocalData` ile şifreleyip `filesDir/lucide_local_state.enc` dosyasına yazar; açılışta `decryptLocalData` ile çözer. Eski düz metin `filesDir/lucide_local_state.json` varsa bir kez şifreli `.enc` dosyasına taşınıp silinir.

---

## 7. Android Uç Nokta Sertleştirme ve Doğrulama Standartları

- **Ekran & Klavye:** `WindowManager.LayoutParams.FLAG_SECURE` varsayılan açık (Ayarlar'dan yönetilebilir), `IME_FLAG_NO_PERSONALIZED_LEARNING` aktif, panoya kopyalanan seed/mesaj 30 sn sonra otomatik temizlenir.
- **Sürekli Test:** Her PR/push'ta `cargo test` (BIP-39/Ed25519 determinizm, `vodozemac` roundtrip, ML-KEM-768 kapsülleme, padding kova boyutu ve `zeroize` testleri) zorunludur; büyük değişikliklerde `cargo-fuzz` ve bağımsız güvenlik denetimi hedeflenir.
