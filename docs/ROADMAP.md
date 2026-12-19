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

## Faz 3 — Kimlik & Şifreli Depolama
- [ ] Rust Ed25519 kimlik + 12/24 kelimelik BIP-39 kurtarma ifadesi
- [ ] `HardwareKeyStore.java` (Android Keystore / Biometric ile anahtar sarma)
- [ ] Şifreli SQLite (SQLCipher) mesaj/sohbet kaydı + `outbox` tablosu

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
