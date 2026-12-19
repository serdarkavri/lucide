# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 5.1 TAMAMLANDI (iroh-gossip gruplar + Ed25519 imzalı kanallar + `lucide-topic://` davet kodu). Router ALPN çoklaması (`/lucide/dm/1` + `/lucide/gossip/1`).

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2)
- **Faz 3 — Kimlik & Şifreli Depolama: TAMAMLANDI** (3.1 + 3.2)
- **Faz 4.1 — Canlı iroh P2P: TAMAMLANDI**
- **Faz 5.1 — iroh-gossip Grup & Kanal: TAMAMLANDI**
- **Sıradaki:** Faz 4.2 — E2EE (`vodozemac` + `ml-kem` PQ-Hybrid + Güvenlik Numarası)

## Aktif Dosyalar
- `rust-core/Cargo.toml` — `iroh` 1.7 + `iroh-gossip` 0.103 (`net`, C/OpenSSL yok) + `bytes` + `futures-lite`
- `rust-core/src/network.rs` — `Router` ALPN çoklaması (DM + gossip), `TopicState`/`TopicInvite`, davet kodu üretimi/çözümü (%XX), kanal owner kuralı, `TopicMessageReceived`, `DnsResolver` DoH yedeği, relay watcher
- `rust-core/src/ffi.rs` — `create_topic`/`parse_topic_invite`/`join_topic`/`send_topic_text`; `JNI_OnLoad` Android DNS bağlamı
- `rust-core/src/identity.rs` — `IdentityMaterial.signing_seed` (== `iroh::SecretKey` seed), `hex_decode`
- `app/.../data/LocalChatStore.kt` — `Chat.topicId`/`inviteCode`/`ownerId` kalıcı JSON alanları
- `app/.../viewmodel/AppViewModel.kt` — topic oluşturma, `joinByInvite`, açılışta `rejoinTopics`, `TopicMessageReceived` işleme, gossip yayını → `DELIVERED`
- `app/.../ui/screens/ChatListScreen.kt` — FAB dialogunda "Davet" sekmesi (`lucide-topic://...` yapıştır)
- `app/.../ui/screens/ChatScreen.kt` — üst bar "Davet Kopyala" ikonu, kanalda owner olmayana salt-okunur bant
- `app/.../bridge/P2PForegroundService.java` — `ConnectivityManager.NetworkCallback` + ağ değişim tetikleyici
- `docs/PROTOCOL.md` — v0.6 (Faz 5.1 gossip semantiği + davet kodu + kanal/ grup imza kuralları)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test` → 28 test (iki düğümlü gossip grup/kanal yayını + owner kuralı + davet roundtrip + DM loopback + padding/imza)
- UniFFI: yerel `uniffi-bindgen` Kotlin bağlaması doğrulandı (CI üretir; `app/src/main/kotlin/uniffi/` gitignore'da)
- CI: `android-release.yml` — `cargo test --locked` + `cargo-ndk` aarch64 + UniFFI bindgen + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak.
- Gossip topic'leri Faz 4.2 E2EE'den önce yalnızca QUIC TLS + Ed25519 imza güvencesi taşır (uçtan uca grup şifrelemesi henüz yok).
- Kanal aboneliği davet kodundaki `owner_id`'ye güvenir; üyelik onayı/MLS Faz 5.2 yol haritasında.
- `iroh` 1.7 varsayılanı `presets::N0` (n0 DNS adres arama + varsayılan relay); self-hosted relay listesi `custom_relays` ile değiştirilebilir.
- `send_text`/`send_topic_text` 20 sn'ye kadar bloklar; Kotlin yalnızca `Dispatchers.IO` üzerinden çağırır.

## Sıradaki Tek Görev
- Faz 4.2: `vodozemac` Double Ratchet + `ml-kem` ML-KEM-768 PQ-Hybrid 1-1 E2EE + `safety_number` (`DeepSeek V4 Pro` önerilir).
