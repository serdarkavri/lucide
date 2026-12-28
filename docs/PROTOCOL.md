# PROTOCOL.md — Lucide Yüksek Güvenlikli P2P Teknik Sözleşmesi (v0.8)

Bu belge **Lucide** projesinin `rust-core` (`lucide_core`), `bridge` (Java/Kotlin) ve `app` (Kotlin/Compose) katmanları arasındaki **güncel kriptografi, taşıma, servis düğümü ve FFI sözleşmesidir**. Kod ve protokol değişikliği yaparken bu dosyadaki ALPN adları, güvenlik sınırları ve UniFFI imzaları esas alınır.

---

## 1. Mimari Kararlar (ADR)

### ADR-001: Taşıma Katmanı — `iroh` 1.7 + `iroh-gossip` 0.103
Android mobil ağlar (CGNAT, Wi-Fi ↔ 4G/5G geçişi, pil kısıtları) için saf Rust **`iroh`** kullanılır (C/OpenSSL yok):
- Yerleşik QUIC + UDP hole punching + uçtan uca şifreli relay fallback.
- Her düğüm Ed25519 `EndpointId` ile TLS 1.3 el sıkışmasında doğrulanır (telefon numarasız kimlik: `EndpointId == Lucide Account ID`).
- Tek `iroh::Endpoint` üzerinde `iroh::protocol::Router` ile ALPN çoklaması yapılır.

### ADR-002: Saf Rust Post-Kuantum Hibrit E2EE (`e2ee.rs`)
- **1-1 E2EE Motoru (`X25519 + ML-KEM-768 + Double Ratchet`):** Saf Rust `x25519-dalek` 3.0, NIST FIPS 203 `ml-kem` 0.3 (`MlKem768`) ve `chacha20poly1305` 0.11 ile uygulanmış özel PQ-Hibrit Double Ratchet motoru.
  - Oturum başlangıcı:
    `HybridSharedSecret = BLAKE3_KDF("lucide-pq-v1", DH(IK_a, IK_b) || DH(EK_a, IK_b) || MLKEM768_SS || sorted(ID_a, ID_b))`
  - Her mesaj tek kullanımlık ChaCha20-Poly1305 anahtarı ve 104 baytlık AAD (`sender_id || recipient_id || dh_pub || prev_chain_len || msg_num`) ile şifrelenir; karşılıklı yanıt turlarında X25519 DH Ratchet ilerler.
  - **Tekrar / Geri Sarma Koruması:** Kalıcı `consumed_inits` (son `512` `PqHandshakeInit` kimliği) ve bellek-içi `unadopted_inits` eş zamanlı el sıkışma ve eski `m1` tekrarlarıyla canlı oturumların geri sarılmasını engeller. `skip_message_keys` içinde `until < recv_count` doğrudan reddedilir.
  - **Düz Metin Downgrade Reddi:** `/lucide/dm/1` üzerinde `Payload::Text`, `Payload::TextWithProfile` ve `Payload::ReadReceipt` reddedilir; tüm 1-1 metin, okundu, medya üstverisi, tepki/düzenleme/silme ve yazıyor sinyalleri `Payload::EncryptedDm` içinde taşınır.
  - **Dayanıklı Atomik Yazım:** `e2ee_state_<scope>.enc` ve `group_e2ee_state_<scope>.enc` dosyaları `temp -> write_all -> fsync (sync_all) -> rename` sırasıyla `db_key` ile şifreli yazılır; yazma hatasında bellek içi zincir durumu geri alınır (deterministik nonce tekrar riski önlenir). Eski `PersistedE2eeStateV1` dosyaları otomatik yükseltilir.
- **Grup E2EE Motoru (Sender Keys):** Simetrik zincir (`lucide-sk-msg-v1` / `lucide-sk-chain-v1` / `lucide-sk-nonce-v1`) + 1-1 PQ-Hibrit DM üzerinden anahtar dağıtımı ve anahtar rotasyonu (`rotate_group_key`). İleride büyük gruplar için **`openmls`** (IETF RFC 9420) yükseltme yolu açıktır.
- **Sıfır Bellek İzi (`zeroize`):** Kök seed, Ed25519/X25519/ML-KEM gizli anahtarları, `db_key`, ara KDF çıktıları ve `node_key.bin` üretim tamponu `Zeroizing<T>` ile sarılır; Kotlin tarafı düz metin mnemonic'i heap üzerinde önbelleklemez.

---

## 2. Kimlik, Anahtar Hiyerarşisi ve Cihaz Sertleştirme

1. **Kök Sır:** 12 (veya 24) kelimelik BIP-39 kurtarma ifadesi → `Zeroizing<[u8; 64]>` seed.
2. **Donanım Koruması (`HardwareKeyStore.java`):** Android Keystore `AES/GCM/NoPadding` (256-bit) ile mnemonic şifreli saklanır.
3. **BLAKE3 Anahtar Türetimi (`identity.rs`):**
   - `"lucide-identity-ed25519-v1"` → Ed25519 kimlik / `iroh::SecretKey` (`Account ID` = 64 hex).
   - `"lucide/v1/e2ee-x25519"` → 32 B X25519 kimlik anahtarı.
   - `"lucide/v1/pq-mlkem768"` → 64 B ML-KEM-768 deterministik seed.
   - `"lucide-db-key-v1"` → 32 B yerel ChaCha20-Poly1305 depolama/yedekleme anahtarı (`db_key`).
4. **SAS Güvenlik Numarası:** `BLAKE3_KDF("lucide-safety-number-v1", sorted(ID, X25519, MLKEM))` → 60 haneli (`12 × 5`) simetrik doğrulama numarası.

---

## 3. ALPN Protokolleri ve Servis Düğümü Ağı

| ALPN | Alt Sistem | Sorumluluk |
| :--- | :--- | :--- |
| `/lucide/dm/1` | QUIC Bi-Stream | 1-1 PQ-Hibrit `EncryptedDm`, `DeliveryAck`, `PreKeyRequest/Bundle`, `ProfileRequest/Response`, `SessionReset` |
| `/lucide/gossip/1` | `iroh-gossip` | Gruplar (Sender Keys E2EE) ve Ed25519 imzalı kanallar (yalnızca owner yayın) |
| `/lucide/blobs/1` | QUIC Bi-Stream | BLAKE3 doğrulamalı, ChaCha20-Poly1305 şifreli fotoğraf/dosya/sesli not transferi (maks. `16 MiB`) |
| `/lucide/names/1` | `lucide-node` | BLAKE3 PoW + Ed25519 imzalı benzersiz `@kullanıcıadı` kayıt/sorgu (`365 gün` yenilenebilir kira) |
| `/lucide/mailbox/1` | `lucide-node` | Sıfır-bilgi çevrimdışı şifreli posta kutusu (`Deposit` + Ed25519 imzalı `Fetch`) |
| `/lucide/sync/1` | `lucide-node` | Güvenilen `--peers` düğümleri arası anti-entropy `@kullanıcıadı` anlık görüntü eşitleme |
| `/lucide/node-mesh/1` | `lucide-node` (`iroh-gossip`) | Düğümler arası gerçek zamanlı deterministik CRDT `@kullanıcıadı` çoğaltması |

### IP Gizlilik Modları (`TransportMode`) ve Trafik Doldurma
- **`DirectP2p`:** Doğrudan QUIC + UDP hole punching; gerektiğinde şifreli relay fallback.
- **`RelayOnly`:** `clear_ip_transports()` ile doğrudan UDP adayları kapatılır; tüm trafik şifreli relay üzerinden akar.
- **Padding:** `postcard(Payload)` uzunluğu sabit kovalara doldurulur (`1024 B`, `4096 B`, `16384 B`). Azami çerçeve: `16384 + 512 + 64` B (`MAX_FRAME`).

### Topluluk Servis Düğümü Güvenlik Sınırları (`service_node.rs`)
- **İsim Kayıt Defteri (`/lucide/names/1` + `/lucide/node-mesh/1`):**
  - `NAME_POW_DIFFICULTY_BITS = 16`, `NAME_LEASE_MS = 365 gün`, `MAX_NAME_RECORDS = 100_000`.
  - Geriye/ileriye dönük tarih (backdate) ad gaspını önlemek için `NameRecord::verify` gelecek zaman damgasını, canlı `Register` ve gossip `NameUpsert` ise `NAME_CLOCK_SKEW_MS = 2 dk` dışındaki kayıtları reddeder.
  - `/lucide/sync/1` anlık görüntü çekimi yalnızca operatörün `--peers` ile tanımladığı güvenilen eş düğümlerden tetiklenir.
- **Posta Kutusu (`/lucide/mailbox/1`):**
  - `MAILBOX_DEFAULT_TTL_MS = 14 gün`, `FETCH_SKEW_MS = 5 dk`, `MAX_MAILBOX_FRAME_BYTES = 64 KiB`.
  - Kotalar: alıcı başına `256`, `(gönderici, alıcı)` başına `32`, global `4096` alıcı ve `64 MiB` toplam zarf boyutu. Bir gönderici başka bir göndericinin mesajını kuyruktan düşüremez.
  - `StoredMailboxItem` şeması `sender_id` alanını içerir; eski v1 `lucide_service_store.bin` dosyaları açılışta otomatik yükseltilir.
- **Anahtar Dosyası:** `node_key.bin` Unix sistemlerde `0600` izniyle oluşturulur ve `fsync` edilir.

---

## 4. Wire Format (`v1` — `postcard` + Ed25519 İmza)

```text
frame := postcard(EnvelopeV1) || Ed25519Signature(64 B)
```

- `EnvelopeV1`: `{ version: u8 (1), msg_id: [u8; 16], sender_id: [u8; 32], recipient_id: [u8; 32], timestamp_ms: u64, ttl_sec: u32, padded_payload: Vec<u8> }`.
- `InnerDmPayload`: `Text | ReadReceipt | Attachment | SenderKeyDistribution | Reaction | Edit | Delete | Typing`.
- `InnerGroupPayload`: `Text | Reaction | Edit | Delete`.
- Gossip davet kodu: `lucide-topic://<topic_hex>?peer=<owner_account_id>&kind=group|channel&name=<url_encoded>`.

---

## 5. Rust ↔ Kotlin / Java UniFFI Sözleşmesi (`rust-core/src/ffi.rs`)

- **Serbest fonksiyonlar:** `generate_mnemonic() -> String`, `validate_mnemonic(phrase: String) -> bool`, `identity_from_mnemonic(phrase: String) -> Result<IdentityKeys, CoreError>`.
- **`NodeConfig`:** `{ data_dir, mnemonic, transport_mode, custom_relays }`.
- **`CoreError`:** `InvalidConfig | InvalidMnemonic | Crypto | Network`.
- **`TransportMode`:** `DirectP2p | RelayOnly`.
- **`ChatEvent`:** `PeerStatusChanged`, `MessageReceived`, `BlobMessageReceived`, `TopicMessageReceived`, `AckReceived`, `ReadReceived`, `ReactionReceived`, `MessageEdited`, `MessageDeleted`, `TypingReceived`, `Error`.
- **`LucideNode` metotları:**
  - Kimlik/durum: `start`, `account_id`, `health_check`, `attach_listener`, `set_display_name`, `lookup_peer_name`, `p2p_status`, `transport_mode`, `on_network_changed`, `shutdown`.
  - Yerel şifreleme: `encrypt_local_data`, `decrypt_local_data`.
  - E2EE & 1-1: `safety_number`, `e2ee_status`, `send_text`, `send_blob`, `send_read_receipt`, `send_typing`, `probe_peer_presence`.
  - Grup/Kanal & etkileşim: `create_topic`, `parse_topic_invite`, `join_topic`, `send_topic_text`, `rotate_group_key`, `group_e2ee_info`, `send_reaction`, `edit_message`, `delete_message_for_everyone`.
  - Servis düğümü: `set_service_nodes`, `register_username`, `resolve_username`, `sync_mailbox`.

---

## 6. Yerel Depolama, Yedekleme ve Android Sertleştirme

- **Şifreli Uygulama Durumu (`LocalChatStore.kt`):** `filesDir/lucide_local_state_<scope>.enc` (`12 B nonce || ChaCha20-Poly1305 ciphertext || 16 B tag`, `db_key` ile). Yazımlar `AppViewModel` içinde tek iş parçacıklı FIFO `persistExecutor` üzerinden sıralanır; `blockedPeers` tüm anlık görüntülerde korunur.
- **Yedekleme (`.lucidebackup`):** `LUCIDBK1` başlığı + `db_key` ile şifreli JSON (sıfır bulut).
- **Uygulama Kilidi (`AppLockStore.kt` + `AppLockScreen.kt`):** PBKDF2-HMAC-SHA256 (`120_000` iterasyon, 16 B tuz, sabit zamanlı karşılaştırma), `Dispatchers.Default` üzerinde arka plan doğrulama, ardışık hatalı denemelerde üstel bekleme (`5 -> 30s`, `6 -> 60s`, `7 -> 5dk`, `8+ -> 15dk`), PIN kapatırken mevcut PIN doğrulaması ve maskeli sayısal klavye.
- **Medya & Sır Hijyeni:** Süresi dolan/silinen/temizlenen mesajlara ait `filesDir/media/` dosyaları güvenli canonical-path kontrolüyle silinir; `filesDir/blobs/` önbelleği açılışta `24 saat` eşiğiyle budanır. `FLAG_SECURE` varsayılan açık, pano kopyaları 30 sn sonra temizlenir (`EXTRA_IS_SENSITIVE`).
- **CI Doğrulama Kapısı:** `.github/workflows/android-release.yml` her push'ta `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, `cargo-ndk` (`arm64-v8a`), `uniffi-bindgen`, Gradle APK (`debug`/`release`) ve Linux `x86_64`/`aarch64` `lucide-node` derlemelerini çalıştırır.
