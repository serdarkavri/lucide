# PROTOCOL.md — Lucide Yüksek Güvenlikli P2P Teknik Sözleşmesi (v0.4)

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
| `/lucide/gossip/1` | `iroh-gossip` | Megolm/MLS grupları ve Ed25519 imzalı P2P kanallar |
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

## 5. Wire Format (`v0.4` — `postcard` + Sürüm Baytı)

```rust
pub struct Envelope {
    pub version: u8,                  // 4 (v0.4)
    pub msg_id: [u8; 16],             // UUIDv7 (zaman sıralı)
    pub sender_id: [u8; 32],          // Ed25519 Public Key
    pub recipient_id: [u8; 32],       // AccountId veya TopicId
    pub timestamp_ms: u64,            // UTC milisaniye
    pub ttl_sec: u32,                 // 0 = kalıcı, >0 = süreli mesaj
    pub kem_ciphertext: Option<Vec<u8>>, // İlk PQ-Hibrit oturum kurulumunda ML-KEM-768 ciphertext
    pub padded_ciphertext: Vec<u8>,   // Sabit blok boyutlu (1K/4K/16K) vodozemac + PQ AEAD yükü
    pub signature: [u8; 64],          // Ed25519 imza (tüm başlık + yük üzerinde)
}

pub enum Payload {
    Text { body: String, reply_to: Option<[u8; 16]> },
    Reaction { target_msg_id: [u8; 16], emoji: String },
    PinMessage { target_msg_id: [u8; 16], pinned: bool },
    VoiceNote { blob_hash: [u8; 32], file_key: [u8; 32], duration_ms: u32, waveform: Vec<u8> },
    MediaBlob { blob_hash: [u8; 32], file_key: [u8; 32], mime: String, file_name: String, size_bytes: u64 },
    DeliveryAck { target_msg_id: [u8; 16], kind: AckKind }, // Delivered | Read
}
```

---

## 6. Rust ↔ Kotlin / Java FFI Sözleşmesi (`rust-core/src/ffi.rs` — `v0.4`)

Kotlin/Compose katmanı asla doğrudan `iroh`, `vodozemac` veya `ml-kem` türlerini görmez; yalnızca aşağıdaki UniFFI sözleşmesiyle konuşur:

```rust
pub enum TransportMode {
    DirectP2p,
    RelayOnly,
}

pub struct NodeConfig {
    pub data_dir: String,
    pub mnemonic: String,             // HardwareKeyStore.java tarafından çözülen BIP-39 (Rust tarafında zeroize edilir)
    pub transport_mode: TransportMode,
    pub custom_relays: Vec<String>,
}

// Serbest UniFFI fonksiyonları:
// generate_mnemonic() -> String
// validate_mnemonic(phrase: String) -> bool

// LucideNode metotları:
// LucideNode::start(config: NodeConfig, listener: Option<Box<dyn ChatEventListener>>) -> Result<Arc<LucideNode>, CoreError>
// LucideNode::account_id(&self) -> String
// LucideNode::health_check(&self) -> String
// LucideNode::encrypt_local_data(&self, plaintext: Vec<u8>) -> Result<Vec<u8>, CoreError>
// LucideNode::decrypt_local_data(&self, ciphertext: Vec<u8>) -> Result<Vec<u8>, CoreError>
// LucideNode::safety_number(&self, peer_id: String) -> Result<String, CoreError>
// LucideNode::send_text(&self, peer_id: String, text: String, reply_to: Option<String>, ttl_sec: u32) -> Result<String, CoreError>
// LucideNode::send_blob(&self, peer_id: String, file_path: String, mime: String) -> Result<String, CoreError>
// LucideNode::join_topic(&self, topic_id: String, bootstrap_peers: Vec<String>) -> Result<(), CoreError>
// LucideNode::on_network_changed(&self) -> Result<(), CoreError>
// LucideNode::shutdown(&self)

// CoreError: InvalidConfig(String) | InvalidMnemonic(String) | Crypto(String)
```

### Yerel Şifreli Depolama (`v0.4` — Faz 3.2)
- `LucideNode`, başlatmada mnemonic'ten türetilen 32 baytlık `db_key`'i `Zeroizing<[u8; 32]>` olarak tutar; mnemonic'i saklamaz ve başlatma sonunda bellekten siler.
- `encrypt_local_data`: 12 bayt OS RNG rastgele nonce üretir, `ChaCha20Poly1305` (key = `db_key`) ile şifreler ve `nonce (12 B) || ciphertext || Poly1305 tag (16 B)` döndürür.
- `decrypt_local_data`: 12 baytlık nonce'u ayırır, 28 bayttan kısa veya kimlik doğrulaması bozuk girdiyi `CoreError::Crypto` ile reddeder.
- Android `LocalChatStore`: JSON durumu `LucideNode.encryptLocalData` ile şifreleyip `filesDir/lucide_local_state.enc` dosyasına yazar; açılışta `decryptLocalData` ile çözer. Eski düz metin `filesDir/lucide_local_state.json` varsa bir kez şifreli `.enc` dosyasına taşınıp silinir.

---

## 7. Android Uç Nokta Sertleştirme ve Doğrulama Standartları

- **Ekran & Klavye:** `WindowManager.LayoutParams.FLAG_SECURE` varsayılan açık (Ayarlar'dan yönetilebilir), `IME_FLAG_NO_PERSONALIZED_LEARNING` aktif, panoya kopyalanan seed/mesaj 30 sn sonra otomatik temizlenir.
- **Sürekli Test:** Her PR/push'ta `cargo test` (BIP-39/Ed25519 determinizm, `vodozemac` roundtrip, ML-KEM-768 kapsülleme, padding kova boyutu ve `zeroize` testleri) zorunludur; büyük değişikliklerde `cargo-fuzz` ve bağımsız güvenlik denetimi hedeflenir.
