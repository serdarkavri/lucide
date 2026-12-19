# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Her `main` build'inde otomatik GitHub Release + changelog eklendi.

## Aktif Faz
- **Faz 1 — İskelet & FFI** (Gradle + Compose ping ekranı, CI derleme ve otomatik Release hattı hazır)
- **Sıradaki:** UniFFI `LucideNode::start` / `account_id()` entegrasyonunu tamamla

## Aktif Dosyalar
- `gradle/libs.versions.toml` — AGP 8.13.2, Kotlin 2.2.21, Compose BOM 2025.12.01, core-ktx 1.16.0, activity-compose 1.10.1
- `settings.gradle.kts`, `build.gradle.kts`, `gradle.properties` — kök Gradle yapılandırması
- `app/build.gradle.kts` — `com.lucide`, minSdk 26, targetSdk 35, Compose + koşullu release imzalama
- `app/src/main/AndroidManifest.xml` — tek `MainActivity` launcher
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — koyu Compose ping ekranı, `UnsatisfiedLinkError` yakalama
- `app/src/main/java/com/lucide/bridge/NativeBridge.java` — `loadLibrary("lucide_core")`, `nativePing()`
- `.github/workflows/android-release.yml` — Rust `.so` + APK; `main` push'ta otomatik `v0.1.<run_number>` Release, `v*` tag'te kendi tag'i
- `rust-core/` — `lucide_core` ping iskeleti
- `docs/PROTOCOL.md` — FFI sözleşmesi v0.1 (değişmedi)

## Çalışan Bileşenler
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)
- Rust: `cargo check` başarılı (lokal, rustc 1.100.1)
- Java: `NativeBridge.java` javac 17 ile derlendi
- Yerel Android SDK/NDK, Gradle, cargo-ndk: kurulu değil (derleme CI'da)
- CI: Gradle wrapper yok; `gradle/actions/setup-gradle@v6` + Gradle 8.14.3
- Release: `paths-ignore` (`docs/**`, `*.md`), `fetch-depth: 0`, changelog önceki release tag'inden yoksa son 10 commit'ten

## Açık Buglar / Riskler
- Release imzalama opsiyonel: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` secret'ları yoksa debug APK üretilir.
- Docs-only push'lar CI tetiklemez; yeni workflow ilk kod push'unda doğrulanacak.
- UniFFI `LucideNode::start` / `account_id()` henüz ana dalda değil (yerel Rust taslağı commit dışı).

## Sıradaki Tek Görev
- UniFFI `LucideNode::start` / `account_id()` entegrasyonunu, JNA + bindgen CI adımı + Compose kartıyla tamamla.
