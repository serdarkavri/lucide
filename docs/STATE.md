# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 2.1: Session tarzı koyu tema, gerçek Account ID onboarding ve kalıcı yerel sohbet listesi (sahte veri yok).

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2.1 — Koyu Tema + Onboarding + Yerel Sohbet Listesi: TAMAMLANDI (CI doğrulaması bekleniyor)**
- **Sıradaki:** Faz 2.2 — Sohbet ekranı (gerçek mesaj yazma/kaydetme, yanıt, sabitleme, tepki, süreli mesaj seçici)

## Aktif Dosyalar
- `app/src/main/kotlin/com/lucide/ui/theme/LucideTheme.kt` — `LucidePalette` (`#0F1115` arka plan, `#171A21` kart, `#222733` ikincil yüzey, `#31F196` vurgu, `#F3F5F7`/`#8E97A8` metin), `LucideTheme`
- `app/src/main/kotlin/com/lucide/ui/theme/LucideIcons.kt` — bağımlılıksız özgün 24x24 çizgi ikonları (Search, Plus, Bookmark, User, Users, Megaphone, Sliders, Copy, Check, ArrowLeft, X, Lock, ChevronRight)
- `app/src/main/kotlin/com/lucide/data/LocalChatStore.kt` — `ChatKind`/`ChatFolder`/`Chat`, `filesDir/lucide_local_state.json` kalıcı JSON, `ensureSavedChat` ("Kayıtlı Mesajlar")
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `StateFlow<AppUiState>`, `LucideNode.start` + `accountId()` + `healthCheck()`, `onCleared()` içinde `close()`, onboarding bayrağı, arama/klasör, yeni kişi/grup/kanal doğrulama + kalıcılık
- `app/src/main/kotlin/com/lucide/ui/screens/OnboardingScreen.kt` — Account ID kartı, panoya kopyalama, Core `pong` rozeti, "Devam Et"; tek seferlik
- `app/src/main/kotlin/com/lucide/ui/screens/ChatListScreen.kt` — Lucide başlık + yeşil durum noktası, arama, Tümü/Kişiler/Gruplar/Kanallar sekmeleri, boş durum, FAB + Yeni Sohbet dialog
- `app/src/main/kotlin/com/lucide/ui/screens/SettingsScreen.kt` — Account ID + Core kartı, "Karşılama ekranını göster"
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — `LucideTheme` + `AppViewModel` + edge-to-edge akış
- `rust-core/src/ffi.rs` — UniFFI `LucideNode` (değişmedi, v0.2 sözleşme)
- `docs/PROTOCOL.md` — FFI sözleşmesi v0.2 (değişmedi)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test --locked` başarılı (3 test)
- CI: Gradle wrapper yok; `setup-gradle@v6` + Gradle 8.14.3, Rust `.so` + `uniffi-bindgen` + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak (shared storage `noexec`, Rust target `$HOME/.cache/lucide-target` altında).
- `accountId()` Faz 3'e kadar deterministik non-kriptografik stub; yerel sohbetler Faz 3'te SQLCipher'a taşınacak.
- Release imzalama `ANDROID_KEYSTORE_*` secret'larına bağlı; yoksa debug APK üretilir.
- Sohbet satırına dokunma şimdilik yalnız bilgilendirme Toast'u (sohbet ekranı Faz 2.2).
- QR onboarding henüz eklenmedi.

## Sıradaki Tek Görev
- Faz 2.2: Gerçek mesaj yazma/kaydetme, yanıt, sabitleme, tepki ve süreli mesaj seçici ile sohbet ekranı.
