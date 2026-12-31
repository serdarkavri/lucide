# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-31 — Faz 1–11 TAMAMLANDI (Gizli Klavye `IME_FLAG_NO_PERSONALIZED_LEARNING`, `NativeBridge` ham JNI temizliği, `ChatScreen` Nagram X avatar üst çubuğu).

## Aktif Faz
- **Faz 1–11 — TAMAMLANDI** (İskelet/FFI, Kimlik/Depolama, PQ-Hibrit E2EE, Gossip/Blobs/Sender Keys, Servis Düğümü Mesh, Etkileşim/Presence/Bildirim, PIN/Yedekleme, Güvenlik Sertleştirme, `network.rs` Modülerleştirme, Nagram X UI + Diskte Şifreli Medya + Kotlin Testleri, Gizli Klavye + FFI Temizliği + ChatScreen Avatar)
- **Sıradaki:** Faz 11 CI koşusunu ve release APK'sını doğrula; ardından isteğe bağlı `openmls` grup E2EE yükseltmesi veya sohbet balon/ekran ince ayarları

## Aktif Dosyalar
- `rust-core/src/ffi.rs` + `rust-core/src/lib.rs` — UniFFI köprüsü; tek `unsafe` blok Android `JNI_OnLoad`
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — 4 sekmeli yüzen alt çubuk, `LocalMediaDecryptor` ve global `IncognitoKeyboardHost` (`IME_FLAG_NO_PERSONALIZED_LEARNING`)
- `app/src/main/kotlin/com/lucide/viewmodel/{AppViewModel,AppViewModelHelpers}.kt` — `MainTab`, `AppSettingsStore` (`incognitoKeyboardEnabled` varsayılan açık), medya şifreleme akışı
- `app/src/main/kotlin/com/lucide/ui/screens/{ChatListScreen,ContactsScreen,SettingsScreen,ProfileScreen,ChatScreen,OnboardingScreen}.kt` — 4 sekmeli Nagram X kabuk, Gizli Klavye ayarı ve `ChatScreen` `LucideAvatar` üst çubuğu
- `app/src/main/kotlin/com/lucide/ui/theme/{LucideTheme,LucideDesignSystem,LucideIcons}.kt` — Nagram X koyu arduvaz `#121A22`, `#2FA0F6` vurgu
- `app/src/main/kotlin/com/lucide/data/EncryptedMediaStore.kt` + `app/src/test/kotlin/com/lucide/**` — `.lmd` şifreli medya ve JVM birim testleri
- `rust-core/src/network.rs` + `network/{gossip,blobs,codec,service_client,tests}.rs` — modüler P2P çekirdek

## Çalışan Bileşenler
- Rust: `cargo clippy --locked --all-targets -- -D warnings` → **0 hata, 0 uyarı**
- Rust: `cargo test --locked -- --test-threads=4` → **52 passed; 0 failed**
- Android: CI `:app:testDebugUnitTest` + imzalı APK (`arm64-v8a`) yeşil
- GitHub: `serdarkavri/lucide` (`origin/main`), son yeşil CI run: `53029656106` (`59744f1`, release `v0.1.49`, 3/3 job yeşil)

## Açık Riskler / Gelecek İşler
- Lokal ortamda Gradle `8.8` < AGP `8.13.2` (Kotlin derleme + `:app:testDebugUnitTest` CI Gradle `8.14.3` ile doğrulanır).
- İleride isteğe bağlı: `ChatScreen` mesaj balon renklerinin Nagram X `#2FA0F6` / `#1C2632` paletine tam uyumu veya `openmls` grup E2EE yükseltmesi.

## Sıradaki Tek Görev
- `Lucide v0.1.49` APK'da Gizli Klavye ve `ChatScreen` avatar üst çubuğunu doğrula; ardından `ChatScreen` Nagram X balon teması veya `openmls` grup E2EE yükseltmesine geç (`DeepSeek V4.1 Flash | Effort: Max`).
