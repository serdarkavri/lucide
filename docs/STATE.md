# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Android DNS/relay tanısı: `JNI_OnLoad` + DoH yedeği, `home_relay_status()` watcher, anlık `PeerStatusChanged`, Ayarlar kartında aktif relay URL'si/hata + Yenile butonu.

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2)
- **Faz 3 — Kimlik & Şifreli Depolama: TAMAMLANDI** (3.1 + 3.2)
- **Faz 4.1 — Canlı iroh P2P: TAMAMLANDI**
- **Sıradaki:** Faz 4.2 — E2EE (`vodozemac` + `ml-kem` PQ-Hybrid + Güvenlik Numarası)

## Aktif Dosyalar
- `rust-core/src/network.rs` — `DnsResolver` (sistem varsayılanı + Cloudflare/Google DoH yedeği), `home_relay_status()` watcher → `RelaySnapshot` (url/error/connected), `status()` tek satır tanı, `attach_listener` anında `PeerStatusChanged`
- `rust-core/src/ffi.rs` — `JNI_OnLoad` → `install_android_jni_context` (Android'de `/etc/resolv.conf` yok; sistem DNS JNI üzerinden), `p2p_status()` tanı metni
- `rust-core/src/identity.rs` — `IdentityMaterial.signing_seed` (== `iroh::SecretKey` seed), `hex_decode`
- `app/src/main/java/com/lucide/bridge/P2PForegroundService.java` — `ConnectivityManager.NetworkCallback` + `FOREGROUND_SERVICE_DATA_SYNC`, statik dinleyici
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `refreshNetwork()`, `PeerStatusChanged` → canlı `p2pStatus` güncelleme, canlı olay işleme, `QUEUED` → `DELIVERED`
- `app/src/main/kotlin/com/lucide/ui/screens/SettingsScreen.kt` — P2P & RELAY kartı: tek satır aktif relay URL'si/hata + Yenile butonu (`onNetworkChanged`), mod seçici
- `app/src/main/kotlin/com/lucide/ui/theme/LucideIcons.kt` — `RefreshCw` ikonu
- `docs/PROTOCOL.md` — v0.5 (postcard `EnvelopeV1` + ayrık Ed25519 imza, Faz 4.1 FFI semantiği)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test` → 24 test (iki düğümlü iroh loopback + anlık PeerStatusChanged + padding/imza/tamper)
- UniFFI: yerel `uniffi-bindgen` Kotlin bağlaması doğrulandı (CI üretir; `app/src/main/kotlin/uniffi/` gitignore'da)
- CI: `android-release.yml` — `cargo test --locked` + `cargo-ndk` aarch64 + UniFFI bindgen + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak.
- `iroh` 1.7 varsayılanı `presets::N0` (n0 DNS adres arama + varsayılan relay); self-hosted relay listesi `custom_relays` ile değiştirilebilir.
- Faz 4.1 yükü QUIC TLS içinde taşınır; gerçek 1-1 E2EE Faz 4.2'de (şimdilik güven sınırı taşıma katmanıdır).
- RelayOnly modunda eş çevrimiçi değilse veya relay erişilemezse gönderim `Network` hatası döner; mesaj `QUEUED` bekler, çevrimdışı mailbox henüz yok.
- `send_text` 20 sn'ye kadar bloklar; Kotlin yalnızca `Dispatchers.IO` üzerinden çağırır.

## Sıradaki Tek Görev
- Faz 4.2: `vodozemac` Double Ratchet + `ml-kem` ML-KEM-768 PQ-Hybrid 1-1 E2EE + `safety_number` (`DeepSeek V4 Pro` önerilir).
