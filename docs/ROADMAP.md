# ROADMAP.md — Lucide Faz Planı

## Faz 0 — Repo & GitHub
- [x] `.gitignore` (Rust, Gradle/Android, `.keystore`/`.jks`/`.env`/`.seed`/`.key` hariç)
- [x] `docs/STATE.md` (maks. 50 satır) ve `docs/ROADMAP.md`
- [x] `git init -b main` + ilk commit (`chore(init)`)
- [x] `gh auth status` kontrolü
- [x] Özel `lucide` GitHub reposu (`origin`) ve ilk push

## Faz 1 — İskelet & FFI (TAMAMLANDI)
- [x] `rust-core/Cargo.toml` (`lucide_core`, `cdylib` + `rlib`)
- [x] `rust-core/src/lib.rs` + `src/ffi.rs` (`LucideNode` ping / `health_check() -> String`)
- [x] `app/src/main/java/com/lucide/bridge/NativeBridge.java` (`loadLibrary`, `nativePing()`)
- [x] `cargo check` doğrulaması
- [x] Gradle + Android proje iskeleti (`app/`, `gradle/libs.versions.toml`)
- [x] Compose koyu ping ekranı (`MainActivity.kt`, `NativeBridge.nativePing()` + `UnsatisfiedLinkError`)
- [x] GitHub Actions `android-release.yml` (Rust `.so` + APK artifact + `v*`/manuel Release)
- [x] `cargo-ndk` ile Android `.so` derleme (GitHub Actions run `50514982703` yeşil)
- [x] UniFFI `LucideNode::start` / `account_id()` ping doğrulaması (JNA 5.19.1 `@aar`, CI `uniffi-bindgen`, ikinci Compose kartı)

## Faz 2 — Session Tarzı UI Kabuğu (TAMAMLANDI)
### Faz 2.1 — Koyu Tema + Onboarding + Yerel Sohbet Listesi (TAMAMLANDI)
- [x] Koyu-öncelikli minimalist gizlilik teması (`LucideTheme.kt`) + özgün Lucide ikon seti (`LucideIcons.kt`)
- [x] Telefon numarasız `Account ID` onboarding: gerçek Rust `accountId`, panoya kopyalama, Core `pong` rozeti, tek seferlik + Ayarlar'dan tekrar görüntüleme
- [x] Telegram klasörlü sohbet listesi (Tümü, Kişiler, Gruplar, Kanallar), gerçek arama, boş durum, FAB yeni kişi/grup/kanal dialog
- [x] Kalıcı yerel sohbet deposu (`filesDir/lucide_local_state.json`) + otomatik "Kayıtlı Mesajlar"
- [x] Compose + MVVM + `StateFlow` ViewModel katmanı (`AppViewModel`, `LucideNode.start`/`close`)
- [ ] QR kod ile Account ID paylaşımı (Faz 5'e ertelendi)
### Faz 2.2 — Sohbet Ekranı (TAMAMLANDI)
- [x] Kalıcı mesaj modeli (`LocalMessage`: yanıt, sabitleme, tepki, TTL, `expiresAtMs`, `status: LOCAL_SAVED/QUEUED`) + `lucide_local_state.json` anında yazım
- [x] Uygulama açılışında, sohbet açılışında ve sohbet açıkken süresi dolan mesajların otomatik temizliği
- [x] `sendMessage`, `togglePin`, `toggleReaction`, `setChatTtl`, `deleteMessage` + sohbet listesinde son mesaj/saat güncelleme
- [x] `ChatScreen`: üst bar (geri, ad + tür, TTL seçici), sabitlenmiş mesaj bandı, Session koyu balonlar, yanıt alıntısı, saat/durum ikonu, tepki hapları
- [x] Uzun basma aksiyon menüsü (Yanıtla, Sabitle/Kaldır, Tepki Ekle hızlı emoji satırı, Kopyala, Sil) + yanıt önizlemeli yazma çubuğu
- [x] `ChatListScreen` -> `ChatScreen` geçişi ve geri dönüş (`MainActivity`)
- [ ] Sesli not dalga formu (Faz 5'e ertelendi)

## Faz 3 — Kimlik & Şifreli Depolama (TAMAMLANDI)
### Faz 3.1 — Gerçek Ed25519 + BIP-39 + HardwareKeyStore (TAMAMLANDI)
- [x] Saf Rust kripto crate'leri: `ed25519-dalek` 3.0, `bip39` 3.0, `blake3`, `getrandom` (C/OpenSSL yok, `cargo-ndk` uyumlu)
- [x] `generate_mnemonic()` (gerçek 12 kelimelik BIP-39) + `validate_mnemonic()` + `identity_from_mnemonic()` (BLAKE3 KDF → Ed25519 `account_id` + `db_key`)
- [x] `NodeConfig.mnemonic` ile gerçek Ed25519 `account_id()`; deterministik stub kaldırıldı; `PROTOCOL.md` v0.3
- [x] `HardwareKeyStore.java`: Android Keystore AES-256-GCM ile şifreli seed saklama (`saveEncryptedSeed`/`loadEncryptedSeed`)
- [x] İlk açılışta otomatik seed üretimi + şifreli kayıt; kurtarma ifadesi kartı (Göster/Gizle/Kopyala) ve "Mevcut 12 Kelime ile Geri Yükle" (Onboarding + Ayarlar)
### Faz 3.2 — zeroize + ChaCha20-Poly1305 Şifreli Yerel Depolama + Android Sertleştirme (TAMAMLANDI)
- [x] Saf Rust `zeroize` 1.9 + `chacha20poly1305` 0.11 (`cargo-ndk` `aarch64-linux-android` uyumlu, C/OpenSSL yok)
- [x] `identity.rs`: BIP-39 entropy/seed, signing seed, `db_key` ve phrase tamponları `Zeroizing<...>`; `SigningKey` Drop-zeroize; `LucideNode` mnemonic saklamaz
- [x] UniFFI `LucideNode::encrypt_local_data` / `decrypt_local_data` (12-bayt rastgele nonce || ChaCha20-Poly1305, `db_key`); `CoreError::Crypto`
- [x] `LocalChatStore`: `filesDir/lucide_local_state.enc` şifreli JSON; eski düz metin `lucide_local_state.json` tek seferlik şifrelenip silinir
- [x] `FLAG_SECURE` varsayılan açık + Ayarlar'da aç/kapat anahtarı; pano kopyaları 30 sn sonra otomatik temizlenir (Android 13+ `EXTRA_IS_SENSITIVE`)
- [x] `OnboardingScreen`: `statusBarsPadding()` + `navigationBarsPadding()` + `verticalScroll(rememberScrollState())` ile 12 kelime açıldığında taşma düzeltmesi
- [x] Testler: encrypt/decrypt roundtrip + rastgele nonce, bozuk/kesik/yanlış anahtar reddi, zeroize testleri (17 test)

## Faz 4 — P2P 1-1 Mesajlaşma & E2EE
- [ ] `iroh` `Endpoint` + `/lucide/dm/1` ALPN
- [ ] NAT traversal / relay fallback + `on_network_changed()` yeniden bağlanma
- [ ] X25519 + Double Ratchet (`ChaCha20-Poly1305`) 1-1 E2EE
- [ ] ACK (iletildi/okundu) ve çevrimdışı kuyruk / gönüllü şifreli mailbox

## Faz 5 — Telegram Özellikleri
- [ ] `iroh-gossip` gruplar ve Ed25519 imzalı P2P kanallar (`/lucide/gossip/1`)
- [ ] Yanıt, sabitleme, tepki, süreli/kaybolan mesajlar
- [ ] Sesli not dalga formu ve `iroh-blobs` (BLAKE3) dosya transferi (`/lucide/blobs/1`)
- [ ] Grup Sender Keys → MLS yükseltme yolu
