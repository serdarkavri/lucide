# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 4.1 TAMAMLANDI (canlı iroh QUIC P2P mesajlaşma + NAT geçişi + RelayOnly + P2PForegroundService). AppViewModel `application` referans düzeltmesi eklendi.

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2)
- **Faz 3 — Kimlik & Şifreli Depolama: TAMAMLANDI** (3.1 + 3.2)
- **Faz 4.1 — Canlı iroh P2P: TAMAMLANDI**
- **Sıradaki:** Faz 4.2 — E2EE (`vodozemac` + `ml-kem` PQ-Hybrid + Güvenlik Numarası)

## Aktif Dosyalar
- `rust-core/Cargo.toml` — `iroh` 1.7 (rustls/ring, C/OpenSSL yok), `tokio`, `serde`, `postcard` 1.2 (`alloc`), `uuid` 1.29 (`v7`)
- `rust-core/src/network.rs` — `LucideTransport`: `/lucide/dm/1` bi-stream, postcard `EnvelopeV1` + 1024/4096/16384 B padding + Ed25519 imza, `DeliveryAck`, `TransportMode` (DirectP2p/RelayOnly), `ChatEvent`/`ChatEventListener`, loopback entegrasyon testi
- `rust-core/src/identity.rs` — `IdentityMaterial.signing_seed` (== `iroh::SecretKey` seed), `hex_decode`
- `rust-core/src/ffi.rs` — `NodeConfig.transport_mode`; `attach_listener`, `send_text` (20 sn timeout), `on_network_changed`, `shutdown`, `p2p_status`; `CoreError::Network`
- `app/src/main/java/com/lucide/bridge/P2PForegroundService.java` — `ConnectivityManager.NetworkCallback` + `FOREGROUND_SERVICE_DATA_SYNC`, statik dinleyici
- `app/src/main/AndroidManifest.xml` — `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC`, servis bildirimi
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `ChatEventListener` canlı olay işleme, otomatik kişi sohbeti, `QUEUED` → `DELIVERED`, `remoteMsgIds` eşlemesi, taşıma modu tercihi; `private val application` (üye fonksiyonlarda `Context`/`Application` erişimi)
- `app/src/main/kotlin/com/lucide/ui/screens/SettingsScreen.kt` — P2P/Relay durum kartı + `DirectP2p`/`RelayOnly` seçici
- `app/src/main/kotlin/com/lucide/ui/screens/ChatScreen.kt` — `DELIVERED` çift tik ikonu
- `docs/PROTOCOL.md` — v0.5 (postcard `EnvelopeV1` + ayrık Ed25519 imza, Faz 4.1 FFI semantiği)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test` → iki düğümlü gerçek iroh loopback testi (MessageReceived + AckReceived) + padding/imza/tamper testleri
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
