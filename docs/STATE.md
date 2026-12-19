# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 1 Gradle/Compose iskeleti + GitHub Actions release hattı eklendi.

## Aktif Faz
- **Faz 1 — İskelet & FFI** (Gradle + Compose ping ekranı ve CI derleme hattı hazır)
- **Sıradaki:** CI derlemesini doğrula; UniFFI `LucideNode::start` / `account_id()` ping

## Aktif Dosyalar
- `gradle/libs.versions.toml` — AGP 8.13.2, Kotlin 2.2.21, Compose BOM 2025.12.01, core-ktx 1.16.0, activity-compose 1.10.1
- `settings.gradle.kts`, `build.gradle.kts`, `gradle.properties` — kök Gradle yapılandırması
- `app/build.gradle.kts` — `com.lucide`, minSdk 26, targetSdk 35, Compose + koşullu release imzalama
- `app/src/main/AndroidManifest.xml` — tek `MainActivity` launcher
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — koyu Compose ping ekranı, `UnsatisfiedLinkError` yakalama
- `app/src/main/java/com/lucide/bridge/NativeBridge.java` — `loadLibrary("lucide_core")`, `nativePing()`
- `.github/workflows/android-release.yml` — Rust `.so` + APK derleme, artifact ve `v*`/manuel Release
- `rust-core/` — `lucide_core` ping iskeleti (değişmedi)
- `docs/PROTOCOL.md` — FFI sözleşmesi v0.1 (değişmedi)

## Çalışan Bileşenler
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)
- Rust: `cargo check` başarılı (lokal, rustc 1.100.1)
- Java: `NativeBridge.java` javac 17 ile derlendi
- Yerel Android SDK/NDK, Gradle, cargo-ndk: kurulu değil (derleme CI'da)
- CI: Gradle wrapper yok; `gradle/actions/setup-gradle@v6` + Gradle 8.14.3 kullanılır

## Açık Buglar / Riskler
- CI henüz ilk kez çalışacak; APK/`.so` derleme sonucu push sonrası doğrulanacak.
- Release imzalama opsiyonel: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` secret'ları yoksa debug APK üretilir.
- UniFFI üretimi henüz yok (bağımlılık önerisi bekliyor).

## Sıradaki Tek Görev
- `gh run list --limit 3` ile CI sonucunu doğrula; yeşilse UniFFI `LucideNode::start` / `account_id()` sözleşmesine geç.
