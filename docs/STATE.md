# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 3.1 TAMAMLANDI: gerçek Ed25519 + BIP-39 12 kelime + Android Keystore.

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2)
- **Faz 3.1 — Gerçek Kimlik: TAMAMLANDI** (Ed25519 + BIP-39 + `HardwareKeyStore`)
- **Sıradaki:** Faz 3.2 — Şifreli SQLite (SQLCipher) mesaj/sohbet kaydı + `outbox`

## Aktif Dosyalar
- `rust-core/src/identity.rs` — `generate_mnemonic` (12 kelime), `validate_mnemonic`, `identity_from_mnemonic` (BIP-39 seed → `blake3::derive_key("lucide-identity-ed25519-v1")` → Ed25519 `account_id` 64 hex; `db_key` = `"lucide-db-key-v1"`), `IdentityKeys { account_id, db_key_hex }`
- `rust-core/src/ffi.rs` — `NodeConfig { data_dir, mnemonic, custom_relays }`; `CoreError::InvalidMnemonic`; stub kaldırıldı
- `rust-core/Cargo.toml` — `ed25519-dalek` 3.0, `bip39` 3.0, `blake3` 1.8, `getrandom` 0.4 (tamamı saf Rust, C/OpenSSL yok)
- `app/src/main/java/com/lucide/bridge/HardwareKeyStore.java` — AndroidKeyStore AES-256-GCM, `saveEncryptedSeed`/`loadEncryptedSeed`/`deleteSeed`, prefs'e yalnız `iv || ciphertext` (Base64)
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — `prepareIdentity` (seed yoksa üret + şifrele), `restoreAccount` (validate → kaydet → core restart), `revealSeed`/`hideSeed`
- `app/src/main/kotlin/com/lucide/ui/screens/OnboardingScreen.kt` — Account ID kartı + `RecoverySeedCard` (Göster/Gizle/Kopyala) + `RestoreAccountCard` (12 kelime girişi, BIP-39 doğrulama)
- `app/src/main/kotlin/com/lucide/ui/screens/SettingsScreen.kt` — aynı iki kart Ayarlar'da
- `app/src/main/kotlin/com/lucide/ui/theme/LucideIcons.kt` — Eye, EyeOff, KeyRound eklendi
- `docs/PROTOCOL.md` — v0.3 (mnemonic NodeConfig, KDF bağlamları donduruldu)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test --locked` başarılı (10 test; BIP-39 standart vektör seed + bilinen vektör kimlik sabitleri)
- CI: `android-release.yml` — `cargo test --locked` + `cargo-ndk` aarch64 + UniFFI bindgen + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak (shared storage `noexec`).
- Keystore yazımı başarısız olursa seed yalnızca oturum belleğinde kalır (kalıcı değil) — sonraki fazda kullanıcı uyarısı eklenebilir.
- Yerel JSON mesajlar Faz 3.2'de SQLCipher'a taşınacak; `db_key_hex` bunun için hazır.
- P2P ağ katmanı Faz 4'te; `SAVED` dışı mesajlar `QUEUED` durumunda bekler.
- Release imzalama `ANDROID_KEYSTORE_*` secret'larına bağlı; yoksa debug APK üretilir.

## Sıradaki Tek Görev
- Faz 3.2: Şifreli SQLite (SQLCipher) mesaj/sohbet kaydı + `outbox` tablosu (`db_key_hex` ile).
