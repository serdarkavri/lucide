# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — APK sürümü CI `run_number` ile otomatik artıyor; imzalama `ANDROID_KEYSTORE_*` ortam değişkenleriyle tutarlı.

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI** (UniFFI `LucideNode.start` / `accountId()` / `healthCheck()` ana dalda)
- **Sıradaki:** Faz 2 — Session Android tarzı koyu UI kabuğu

## Aktif Dosyalar
- `gradle/libs.versions.toml` — AGP 8.13.2, Kotlin 2.2.21, Compose BOM 2025.12.01, JNA 5.19.1
- `settings.gradle.kts`, `build.gradle.kts`, `gradle.properties` — kök Gradle yapılandırması
- `app/build.gradle.kts` — `com.lucide`, minSdk 26, targetSdk 35, `jna@aar`; `versionCode`/`versionName` Gradle property'den (`-PversionCode`, `-PversionName`), `ANDROID_KEYSTORE_PATH` varsa release imzalama
- `app/src/main/AndroidManifest.xml` — tek `MainActivity` launcher
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — iki koyu kart: JNI `nativePing()` + UniFFI `LucideNode` (`accountId`, `healthCheck`)
- `app/src/main/java/com/lucide/bridge/NativeBridge.java` — `loadLibrary("lucide_core")`, `nativePing()`
- `.github/workflows/android-release.yml` — Rust `.so` + `uniffi-bindgen` Kotlin üretimi + APK; `-PversionCode=<run_number> -PversionName=0.1.<run_number>`, `ANDROID_KEYSTORE_BASE64` varsa imzalı `assembleRelease` + `apksigner verify`, yoksa debug fallback; `main` push'ta `v0.1.<run_number>` Release
- `rust-core/` — `lucide_core` UniFFI + JNI yüzeyi (`src/ffi.rs`, `src/bin/uniffi-bindgen.rs`), unit testler
- `docs/PROTOCOL.md` — FFI sözleşmesi v0.2

## Çalışan Bileşenler
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)
- Rust: `cargo test --locked` başarılı (lokal, rustc 1.100.1, 3 test)
- JNA: `net.java.dev.jna:jna:5.19.1@aar` Maven Central'da mevcut
- Bindgen: `uniffi-bindgen generate liblucide_core.so --language kotlin` lokalde doğrulandı (`uniffi.lucide_core`)
- Yerel Android SDK/NDK, Gradle, cargo-ndk: kurulu değil (derleme CI'da)
- CI: Gradle wrapper yok; `gradle/actions/setup-gradle@v6` + Gradle 8.14.3
- CI run `50517493462` (`feat(ffi)`) yeşil: UniFFI bindgen + JNA + Compose derlemesi doğrulandı
- Release: `paths-ignore` (`docs/**`, `*.md`), `fetch-depth: 0`, changelog önceki release tag'inden yoksa son 10 commit'ten

## Açık Buglar / Riskler
- Release imzalama opsiyonel: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` secret'ları yoksa debug APK üretilir; varsa `apksigner verify` başarısız olursa CI kırılır.
- Aynı imzalama anahtarı korunmazsa telefonda üstüne güncelleme yapılamaz (Android imza eşleşmesi).
- Kotlin Gradle derlemesi lokalde çalıştırılamadı (SDK/Gradle yok); yeni workflow değişikliği CI'da doğrulanacak.
- Üretilen `app/src/main/kotlin/uniffi/` binding dosyaları `.gitignore`'da; CI bindgen adımı üretir.
- `accountId()` Faz 3'e kadar deterministik non-kriptografik stub'dır.

## Sıradaki Tek Görev
- Faz 2: Session Android tarzı koyu UI kabuğu (tema + Lucide ikonlar, Account ID/QR onboarding, klasörlü sohbet listesi, sohbet ekranı).
