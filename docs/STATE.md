# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-31 — Faz 1–10 TAMAMLANDI (Nagram X 4 sekmeli arayüz yenilemesi, diskte şifreli medya `.lmd`, `AppViewModel` modülerleştirme ve Kotlin JVM testleri).

## Aktif Faz
- **Faz 1–10 — TAMAMLANDI** (İskelet/FFI, Kimlik/Depolama, PQ-Hibrit E2EE, Gossip/Blobs/Sender Keys, Servis Düğümü Mesh, Etkileşim/Presence/Bildirim, PIN/Yedekleme, Güvenlik Sertleştirme, `network.rs` Modülerleştirme, Nagram X UI + Diskte Şifreli Medya + Kotlin JVM Testleri)
- **Sıradaki:** Yeni CI koşusunu doğrula (`:app:testDebugUnitTest` + APK); ardından isteğe bağlı `openmls` grup yükseltmesi veya `IME_FLAG_NO_PERSONALIZED_LEARNING`

## Aktif Dosyalar
- `app/src/main/kotlin/com/lucide/ui/theme/{LucideTheme,LucideDesignSystem,LucideIcons}.kt` — Nagram X koyu arduvaz `#121A22`, `#2FA0F6` vurgu, `LucideFloatingBottomBar`, `LucideSearchPill`, `LucideAvatar`, `LucideGroupedCard`, `LucidePillTabStrip`
- `app/src/main/kotlin/com/lucide/ui/screens/{ChatListScreen,ContactsScreen,SettingsScreen,ProfileScreen,ChatScreen,OnboardingScreen}.kt` — 4 sekmeli ana kabuk + sıfır sabit `LucidePalette.*`
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — 4 sekmeli yüzen alt çubuk + `LocalMediaDecryptor`
- `app/src/main/kotlin/com/lucide/data/EncryptedMediaStore.kt` + `ui/components/MediaComponents.kt` — `filesDir/media/*.lmd` diskte şifreli medya ve geçici önizleme temizliği
- `app/src/main/kotlin/com/lucide/viewmodel/{AppViewModel,AppViewModelHelpers}.kt` — `MainTab`, `AppSettingsStore`, medya şifreleme akışı
- `app/src/test/kotlin/com/lucide/{data/LocalChatStoreTest,data/EncryptedMediaStoreTest,bridge/AppLockStoreTest}.kt` — Kotlin JVM birim testleri (`junit` + `org.json`)
- `.github/workflows/android-release.yml` — `cargo clippy -- -D warnings` + `cargo test --locked` + `:app:testDebugUnitTest` + APK + `lucide-node`
- `rust-core/src/network.rs` + `network/{gossip,blobs,codec,service_client,tests}.rs` — modüler P2P çekirdek

## Çalışan Bileşenler
- Rust: `cargo clippy --locked --all-targets -- -D warnings` → **0 hata, 0 uyarı**
- Rust: `cargo test --locked -- --test-threads=4` → **52 passed; 0 failed**
- Android: CI `:app:testDebugUnitTest` + imzalı APK (`arm64-v8a`) yeşil
- GitHub: `serdarkavri/lucide` (`origin/main`), son yeşil CI run: `53026243355` (`23e5d53`, release `v0.1.48`, 3/3 job yeşil)

## Açık Riskler / Gelecek İşler
- Lokal ortamda Gradle `8.8` < AGP `8.13.2` (Kotlin derleme + `:app:testDebugUnitTest` CI Gradle `8.14.3` ile doğrulanır).
- `NativeBridge.java` ileride kaldırılabilir; `openmls` grup yükseltmesi ve `IME_FLAG_NO_PERSONALIZED_LEARNING` klavye bayrağı gelecek iyileştirmeler arasındadır.

## Sıradaki Tek Görev
- `Lucide v0.1.48` APK üzerinde yeni 4 sekmeli Nagram X arayüzünü cihazda test et; gerekirse ince ayarları veya `IME_FLAG_NO_PERSONALIZED_LEARNING` / `openmls` adımını başlat (`DeepSeek V4.1 Flash | Effort: Max`).
