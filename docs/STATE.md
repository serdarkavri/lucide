# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-28 — Faz 1–8.2 tamamlandı; Adım 1 (CI derleme hatası, `blockedPeers` kaybı ve sıralı kalıcı yazma düzeltildi).

## Aktif Faz
- **Faz 1–8.2 — TAMAMLANDI** (İskelet/FFI, UI Kabuğu, Kimlik/Depolama, P2P + PQ-Hibrit E2EE, Gossip/Blobs/Sender Keys, Servis Düğümü Mesh, Etkileşim/Presence/Bildirim, Liquid Glass, PIN Kilidi, Yedekleme/Engelleme)
- **Güvenlik & Kararlılık Sertleştirme:** Adım 1/3 TAMAMLANDI
- **Sıradaki:** Adım 2 — Rust kriptografi ve servis düğümü sertleştirmesi

## Aktif Dosyalar
- `rust-core/src/{identity,e2ee,network,service_node,ffi}.rs` — kimlik, PQ-Hibrit E2EE + Sender Keys, iroh QUIC/gossip/blobs, servis düğümü istemci/sunucu, UniFFI/JNI
- `rust-core/src/bin/lucide-node.rs` — bağımsız topluluk servis düğümü ikilisi
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `importEncryptedBackup` (`ensureSavedChat`), `createChat` `blockedPeers`, FIFO `persistExecutor`
- `app/src/main/kotlin/com/lucide/data/LocalChatStore.kt` — ChaCha20-Poly1305 şifreli durum ve `.lucidebackup`
- `app/src/main/kotlin/com/lucide/bridge/{AppLockStore,MessageNotifier}.kt` — PBKDF2 PIN ve sıfır-FCM yerel bildirimler
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — navigasyon, `FLAG_SECURE`, bildirim yönlendirme
- `app/src/main/kotlin/com/lucide/ui/screens/{ChatListScreen,ChatScreen,SettingsScreen,AppLockScreen}.kt` — ana ekranlar
- `app/src/main/java/com/lucide/bridge/{HardwareKeyStore,P2PForegroundService}.java` — Android Keystore ve ağ izleme servisi

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=/tmp/lucide-analysis-target cargo test --locked` → 47/47 geçti
- CI: `android-release.yml` — `cargo test --locked` + `cargo-ndk` `arm64-v8a` + UniFFI + APK + Linux `x86_64`/`aarch64` `lucide-node`
- GitHub: `serdarkavri/lucide` (`origin/main`), son yeşil sürüm: `v0.1.41`

## Açık Buglar / Riskler
- `e2ee.rs`: statik `PqHandshakeInit` tekrar/session rollback, sessiz `save_encrypted_blob` hatası, 1-1 DM düz metin fallback.
- `service_node.rs`: CRDT backdated `registered_at_ms` ad gaspı, kimliksiz `Deposit` tahliye/DoS, `node_key.bin` izinleri.
- `network.rs:2231`: `await_holding_lock`; `ffi.rs`: 2 `clippy::not_unsafe_ptr_arg_deref` hatası (`NativeBridge.java` ölü kod).
- Android: PIN brute-force / Main-thread PBKDF2, düz metin `filesDir/media/` temizliği, 0 Kotlin testi.
- Doküman/Araç: `docs/PROTOCOL.md` (v0.6) güncel kodun gerisinde; lokal Gradle 8.8 < AGP 8.13.2 (CI 8.14.3 kullanır).

## Sıradaki Tek Görev
- Adım 2: `e2ee.rs` + `service_node.rs` + `network.rs` `await_holding_lock` / `ffi.rs` clippy sertleştirmesi (`DeepSeek V4 Pro | Effort: Max`).
