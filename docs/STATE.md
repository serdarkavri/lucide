# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-29 — Faz 1–9 TAMAMLANDI; CI `52372671933` (`v0.1.46`) yeşil; `network.rs` modülerleştirme Adım 3 (`gossip.rs`) tamamlandı.

## Aktif Faz
- **Faz 1–9 — TAMAMLANDI** (İskelet/FFI, UI Kabuğu, Kimlik/Depolama, PQ-Hibrit E2EE, Gossip/Blobs/Sender Keys, Servis Düğümü Mesh, Etkileşim/Presence/Bildirim, Liquid Glass/PIN/Yedekleme, Güvenlik & Kararlılık Sertleştirme)
- **Sıradaki:** `junit` + `org.json` Android birim testleri (onaylı), `AppViewModel.kt` modülerleştirme veya Android tema/şifreli medya sertleştirme

## Aktif Dosyalar
- `rust-core/src/network.rs` (1462 satır) — çekirdek `iroh` taşıma ve 1-1 DM akışı
- `rust-core/src/network/gossip.rs` (674 satır) — `/lucide/gossip/1` topic yayını, Sender Keys E2EE ve alıcı döngüsü
- `rust-core/src/network/blobs.rs` (287 satır) — `/lucide/blobs/1` BLAKE3 + ChaCha20-Poly1305 medya transferi
- `rust-core/src/network/codec.rs` (309 satır) — `EnvelopeV1`/`Payload`, padding, imza, davet ve giriş yardımcıları
- `rust-core/src/network/service_client.rs` (386 satır) — `/lucide/names/1` ve `/lucide/mailbox/1` istemcisi
- `rust-core/src/network/tests.rs` (1120 satır) — 18 ağ/E2EE/gossip/servis düğümü entegrasyon testi
- `rust-core/src/e2ee.rs` — PQ-Hibrit Double Ratchet + Sender Keys, replay koruması, `fsync` + rollback
- `rust-core/src/service_node.rs` — CRDT backdate koruması, güvenilen `--peers` sync, posta kutusu kotaları, `0600` anahtar
- `rust-core/src/ffi.rs` — UniFFI yüzeyi + `unsafe` JNI `nativePing`
- `app/src/main/kotlin/com/lucide/bridge/AppLockStore.kt` — `PinVerifyResult`, PBKDF2 üstel kilit bekleme
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — FIFO `persistExecutor`, `blockedPeers`, medya/blob temizliği, async PIN
- `app/src/main/kotlin/com/lucide/ui/screens/{AppLockScreen,SettingsScreen}.kt` + `MainActivity.kt` — async PIN ve kaldırma onayı
- `.github/workflows/android-release.yml` — `cargo clippy --locked --all-targets -- -D warnings` + `cargo test --locked` + APK + `lucide-node`
- `docs/{PROTOCOL,ROADMAP,STATE}.md` — `PROTOCOL.md` v0.8 koda %100 senkron

## Çalışan Bileşenler
- Rust: `cargo clippy --locked --all-targets -- -D warnings` → **0 hata, 0 uyarı**
- Rust: `cargo test --locked -- --test-threads=4` → **52 passed; 0 failed**
- GitHub: `serdarkavri/lucide` (`origin/main`), son yeşil CI run: `52372671933` (`0f0ed93`, release `v0.1.46`)

## Açık Riskler / Gelecek İşler
- Lokal ortamda Gradle `8.8` < AGP `8.13.2` (CI Gradle `8.14.3` ile doğrular).
- Android tarafında henüz birim/UI testi (`app/src/test/`) yok; `junit` + `org.json` eklenmesi önerilir.
- `AppViewModel.kt` (2.5k satır) ve isteğe bağlı `network.rs` `dm.rs` bölünebilir; `NativeBridge.java` ileride kaldırılabilir.
- `filesDir/media/` dosyaları TTL/silmede temizlenir ancak diskte şifreli saklama ileri fazda ele alınabilir.
- `openmls` yükseltmesi ve `IME_FLAG_NO_PERSONALIZED_LEARNING` klavye bayrağı gelecek iyileştirmeler arasındadır.

## Sıradaki Tek Görev
- Onay verilirse `gradle/libs.versions.toml` içine `junit` + `org.json` ekleyip Kotlin birim testlerine geç; ya da `AppViewModel.kt` modülerleştirme / Android tema & şifreli medya adımına başla (`DeepSeek V4.1 Flash | Effort: Max`).
