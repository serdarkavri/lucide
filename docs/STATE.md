# STATE.md — Lucide Canlı Hafıza

> Son güncelleme: 2026-12-19 — Faz 3 TAMAMLANDI (3.2: zeroize + ChaCha20-Poly1305 şifreli yerel depolama + Android sertleştirme).

## Aktif Faz
- **Faz 1 — İskelet & FFI: TAMAMLANDI**
- **Faz 2 — Session Tarzı UI Kabuğu: TAMAMLANDI** (2.1 + 2.2)
- **Faz 3 — Kimlik & Şifreli Depolama: TAMAMLANDI** (3.1 + 3.2)
- **Sıradaki:** Faz 4 — Canlı internet P2P (`iroh` + `P2PForegroundService` + E2EE)

## Aktif Dosyalar
- `rust-core/Cargo.toml` — `zeroize` 1.9, `chacha20poly1305` 0.11 (`zeroize` feature), `bip39` `zeroize` feature; tümü saf Rust, `cargo-ndk` uyumlu
- `rust-core/src/identity.rs` — `derive_identity_material` (`Zeroizing` BIP-39 seed, signing seed, `db_key`), `IdentityKeys`, `generate_mnemonic`, `validate_mnemonic`
- `rust-core/src/ffi.rs` — `LucideNode.db_key: Zeroizing<[u8; 32]>`; `encrypt_local_data`/`decrypt_local_data` (12-bayt rastgele nonce || ChaCha20-Poly1305); `CoreError::Crypto`; mnemonic başlatmada silinir
- `app/src/main/kotlin/com/lucide/data/LocalChatStore.kt` — `filesDir/lucide_local_state.enc` şifreli JSON; eski `.json` tek seferlik şifrelenip silinir
- `app/src/main/kotlin/com/lucide/viewmodel/AppViewModel.kt` — core başlar → `.enc` çözülür; `encryptLocalData`/`decryptLocalData` sarmalayıcıları; `secureScreenEnabled` prefs
- `app/src/main/kotlin/com/lucide/MainActivity.kt` — `FLAG_SECURE` varsayılan açık; state ile senkron
- `app/src/main/kotlin/com/lucide/ui/screens/SettingsScreen.kt` — `FLAG_SECURE` aç/kapat anahtarı; güncel şifreli depolama metni
- `app/src/main/kotlin/com/lucide/ui/screens/OnboardingScreen.kt` — `copyToClipboard` 30 sn sonra temizlik + Android 13+ `EXTRA_IS_SENSITIVE`; padding + scroll mevcut
- `docs/PROTOCOL.md` — v0.4 (`encrypt_local_data`/`decrypt_local_data`, yerel depolama formatı)

## Çalışan Bileşenler
- Rust: `CARGO_TARGET_DIR=$HOME/.cache/lucide-target cargo test` → 17 test başarılı (roundtrip, rastgele nonce, tampered/truncated/wrong-key reddi, zeroize)
- UniFFI: yerel `uniffi-bindgen` Kotlin imzaları doğrulandı (`encryptLocalData`/`decryptLocalData`, `CoreException.Crypto`)
- CI: `android-release.yml` — `cargo test --locked` + `cargo-ndk` aarch64 + UniFFI bindgen + APK
- GitHub: özel `serdarkavri/lucide` reposu (`origin`, `main`)

## Açık Buglar / Riskler
- Lokal Gradle/Android SDK yok; Kotlin derlemesi CI'da doğrulanacak.
- Keystore yazımı başarısız olursa seed yalnızca oturum belleğinde kalır.
- Farklı mnemonic ile geri yükleme yeni `db_key` üretir; eski `.enc` çözülemez ve yeni durumla değiştirilir.
- P2P ağ katmanı Faz 4'te; `SAVED` dışı mesajlar `QUEUED` durumunda bekler.

## Sıradaki Tek Görev
- Faz 4: `iroh` Endpoint + `/lucide/dm/1` + NAT traversal/relay + `P2PForegroundService` + E2EE (`DeepSeek V4 Pro` önerilir).
