# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 2 TAMAMLANDI (2.2): gerçek çalışan sohbet ekranı, kalıcı mesajlar, yanıt, sabitleme, tepki, süreli mesaj (TTL) ve otomatik süre dolumu temizliği.

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2; CI doğrulaması bekleniyor)
- **Sıradaki:** Faz 3 — Rust Ed25519 + BIP-39 12/24 kelime + Java `HardwareKeyStore` + SQLCipher

## Aktif Dosyalar
- `app/src/main/kotlin/com/lucide/data/LocalChatStore.kt` — `LocalMessage` (`id`, `chatId`, `senderId`, `body`, `timestampMs`, `replyToId`, `pinned`, `reactions`, `ttlSec`, `expiresAtMs`, `status: LOCAL_SAVED/QUEUED`), `Chat` (`lastMessage`, `lastMessageAt`, `ttlSec`), `purgeExpiredMessages`, `refreshChatPreviews`, JSON mesaj kalıcılığı
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `sendMessage`, `togglePin`, `toggleReaction`, `setChatTtl`, `deleteMessage`, `openChat`/`closeChat`, `purgeExpiredMessages`; her değişiklikte anında JSON yazımı + sohbet önizleme/saat güncelleme
- `app/src/main/kotlin/com/lucide/ui/screens/ChatScreen.kt` — üst bar (geri, ad + tür, TTL seçici), sabitlenmiş mesaj bandı (tıklayınca kaydırma), Session koyu balonlar, yanıt alıntısı, saat + durum ikonu, tepki hapları, uzun basma menüsü, yanıt önizlemeli yazma çubuğu
- `app/src/main/kotlin/com/lucide/ui/screens/ChatListScreen.kt` — satır tıklaması `onOpenChat`, son mesaj + saat gösterimi
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — ChatList <-> ChatScreen geçişi, ChatScreen callback bağlantıları
- `app/src/main/kotlin/com/lucide/ui/theme/LucideIcons.kt` — Send, Reply, Pin, Smile, Trash, Clock, ChevronDown ikonları
- `app/src/main/kotlin/com/lucide/ui/theme/LucideTheme.kt` — değişmedi
- `app/src/main/kotlin/com/lucide/ui/screens/OnboardingScreen.kt` / `SettingsScreen.kt` — değişmedi
- `rust-core/src/ffi.rs` — UniFFI `LucideNode` (değişmedi, v0.2 sözleşme)
- `docs/PROTOCOL.md` — FFI/wire sözleşmesi değişmedi (v0.2)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test --locked` başarılı (3 test)
- CI: Gradle wrapper yok; `setup-gradle@v6` + Gradle 8.14.3, Rust `.so` + `uniffi-bindgen` + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak (shared storage `noexec`).
- `accountId()` Faz 3'e kadar stub; yerel JSON mesajlar Faz 3'te SQLCipher'a taşınacak.
- P2P ağ katmanı Faz 4'te; `SAVED` dışı sohbet mesajları `QUEUED` durumunda bekler.
- QR onboarding ve sesli not dalga formu ertelendi (sesli not Faz 5'te).
- Release imzalama `ANDROID_KEYSTORE_*` secret'larına bağlı; yoksa debug APK üretilir.

## Sıradaki Tek Görev
- Faz 3: Rust Ed25519 + BIP-39 12/24 kelime kurtarma ifadesi, `HardwareKeyStore.java` (Android Keystore/Biometric) ve SQLCipher mesaj/sohbet deposu.
