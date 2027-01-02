# ROADMAP.md — Lucide Faz Planı

## Faz 0 — Repo & GitHub
- [x] `.gitignore` (Rust, Gradle/Android, `.keystore`/`.jks`/`.env`/`.seed`/`.key` hariç)
- [x] `docs/STATE.md` (maks. 50 satır) ve `docs/ROADMAP.md`
- [x] `git init -b main` + ilk commit (`chore(init)`)
- [x] `gh auth status` kontrolü
- [x] Özel `lucide` GitHub reposu (`origin`) ve ilk push

## Faz 1 — İskelet & FFI (TAMAMLANDI)
- [x] `rust-core/Cargo.toml` (`lucide_core`, `cdylib` + `rlib`)
- [x] `rust-core/src/lib.rs` + `src/ffi.rs` (`LucideNode` ping / `health_check() -> String`)
- [x] `app/src/main/java/com/lucide/bridge/NativeBridge.java` (`loadLibrary`, `nativePing()`)
- [x] `cargo check` doğrulaması
- [x] Gradle + Android proje iskeleti (`app/`, `gradle/libs.versions.toml`)
- [x] Compose koyu ping ekranı (`MainActivity.kt`, `NativeBridge.nativePing()` + `UnsatisfiedLinkError`)
- [x] GitHub Actions `android-release.yml` (Rust `.so` + APK artifact + `v*`/manuel Release)
- [x] `cargo-ndk` ile Android `.so` derleme (GitHub Actions run `50514982703` yeşil)
- [x] UniFFI `LucideNode::start` / `account_id()` ping doğrulaması (JNA 5.19.1 `@aar`, CI `uniffi-bindgen`, ikinci Compose kartı)

## Faz 2 — Session Tarzı UI Kabuğu (TAMAMLANDI)
### Faz 2.1 — Koyu Tema + Onboarding + Yerel Sohbet Listesi (TAMAMLANDI)
- [x] Koyu-öncelikli minimalist gizlilik teması (`LucideTheme.kt`) + özgün Lucide ikon seti (`LucideIcons.kt`)
- [x] Telefon numarasız `Account ID` onboarding: gerçek Rust `accountId`, panoya kopyalama, Core `pong` rozeti, tek seferlik + Ayarlar'dan tekrar görüntüleme
- [x] Telegram klasörlü sohbet listesi (Tümü, Kişiler, Gruplar, Kanallar), gerçek arama, boş durum, FAB yeni kişi/grup/kanal dialog
- [x] Kalıcı yerel sohbet deposu (`filesDir/lucide_local_state.json`) + otomatik "Kayıtlı Mesajlar"
- [x] Compose + MVVM + `StateFlow` ViewModel katmanı (`AppViewModel`, `LucideNode.start`/`close`)
- [x] QR kod ile Account ID ve davet kodu paylaşımı + çevrimdışı kamera tarama (Faz 5.2a)
### Faz 2.2 — Sohbet Ekranı (TAMAMLANDI)
- [x] Kalıcı mesaj modeli (`LocalMessage`: yanıt, sabitleme, tepki, TTL, `expiresAtMs`, `status: LOCAL_SAVED/QUEUED`) + `lucide_local_state.json` anında yazım
- [x] Uygulama açılışında, sohbet açılışında ve sohbet açıkken süresi dolan mesajların otomatik temizliği
- [x] `sendMessage`, `togglePin`, `toggleReaction`, `setChatTtl`, `deleteMessage` + sohbet listesinde son mesaj/saat güncelleme
- [x] `ChatScreen`: üst bar (geri, ad + tür, TTL seçici), sabitlenmiş mesaj bandı, Session koyu balonlar, yanıt alıntısı, saat/durum ikonu, tepki hapları
- [x] Uzun basma aksiyon menüsü (Yanıtla, Sabitle/Kaldır, Tepki Ekle hızlı emoji satırı, Kopyala, Sil) + yanıt önizlemeli yazma çubuğu
- [x] `ChatListScreen` -> `ChatScreen` geçişi ve geri dönüş (`MainActivity`)
- [ ] Sesli not dalga formu (Faz 5'e ertelendi)

## Faz 3 — Kimlik & Şifreli Depolama (TAMAMLANDI)
### Faz 3.1 — Gerçek Ed25519 + BIP-39 + HardwareKeyStore (TAMAMLANDI)
- [x] Saf Rust kripto crate'leri: `ed25519-dalek` 3.0, `bip39` 3.0, `blake3`, `getrandom` (C/OpenSSL yok, `cargo-ndk` uyumlu)
- [x] `generate_mnemonic()` (gerçek 12 kelimelik BIP-39) + `validate_mnemonic()` + `identity_from_mnemonic()` (BLAKE3 KDF → Ed25519 `account_id` + `db_key`)
- [x] `NodeConfig.mnemonic` ile gerçek Ed25519 `account_id()`; deterministik stub kaldırıldı; `PROTOCOL.md` v0.3
- [x] `HardwareKeyStore.java`: Android Keystore AES-256-GCM ile şifreli seed saklama (`saveEncryptedSeed`/`loadEncryptedSeed`)
- [x] İlk açılışta otomatik seed üretimi + şifreli kayıt; kurtarma ifadesi kartı (Göster/Gizle/Kopyala) ve "Mevcut 12 Kelime ile Geri Yükle" (Onboarding + Ayarlar)
### Faz 3.2 — zeroize + ChaCha20-Poly1305 Şifreli Yerel Depolama + Android Sertleştirme (TAMAMLANDI)
- [x] Saf Rust `zeroize` 1.9 + `chacha20poly1305` 0.11 (`cargo-ndk` `aarch64-linux-android` uyumlu, C/OpenSSL yok)
- [x] `identity.rs`: BIP-39 entropy/seed, signing seed, `db_key` ve phrase tamponları `Zeroizing<...>`; `SigningKey` Drop-zeroize; `LucideNode` mnemonic saklamaz
- [x] UniFFI `LucideNode::encrypt_local_data` / `decrypt_local_data` (12-bayt rastgele nonce || ChaCha20-Poly1305, `db_key`); `CoreError::Crypto`
- [x] `LocalChatStore`: `filesDir/lucide_local_state.enc` şifreli JSON; eski düz metin `lucide_local_state.json` tek seferlik şifrelenip silinir
- [x] `FLAG_SECURE` varsayılan açık + Ayarlar'da aç/kapat anahtarı; pano kopyaları 30 sn sonra otomatik temizlenir (Android 13+ `EXTRA_IS_SENSITIVE`)
- [x] `OnboardingScreen`: `statusBarsPadding()` + `navigationBarsPadding()` + `verticalScroll(rememberScrollState())` ile 12 kelime açıldığında taşma düzeltmesi
- [x] Testler: encrypt/decrypt roundtrip + rastgele nonce, bozuk/kesik/yanlış anahtar reddi, zeroize testleri (17 test)

## Faz 4 — P2P 1-1 Mesajlaşma & E2EE
### Faz 4.1 — Canlı iroh QUIC + NAT Geçişi + RelayOnly (TAMAMLANDI)
- [x] `iroh` 1.7 `Endpoint` + `/lucide/dm/1` ALPN; Ed25519 seed doğrudan `iroh::SecretKey` (`EndpointId` == `Account ID`)
- [x] `TransportMode::DirectP2p` / `RelayOnly` (`clear_ip_transports()`: doğrudan UDP kapalı, yalnızca şifreli relay)
- [x] 1024/4096/16384 B sabit kova padding + Ed25519 imzalı postcard çerçeveleri (`EnvelopeV1` v0.5)
- [x] Canlı `send_text` + aynı bi-stream üzerinde `DeliveryAck`; eş çevrimdışıysa hata → Kotlin `QUEUED`
- [x] UniFFI `ChatEventListener` + `ChatEvent` (MessageReceived/AckReceived/PeerStatusChanged/Error) + `attach_listener`/`on_network_changed`/`shutdown`/`p2p_status`
- [x] İki yerel düğüm loopback iroh entegrasyon testi (`MessageReceived` + `AckReceived` doğrulanır)
- [x] `P2PForegroundService` (`ConnectivityManager.NetworkCallback`, `FOREGROUND_SERVICE_DATA_SYNC`) + manifest izinleri
- [x] AppViewModel canlı olay işleme: gelen mesaj otomatik kişi sohbeti, `QUEUED` → `DELIVERED`, `.enc` kaydı
- [x] SettingsScreen P2P/Relay durum kartı + `DirectP2p` / `RelayOnly` seçici

### Faz 4.2 — E2EE + PQ-Hybrid (TAMAMLANDI)
- [x] Saf Rust X25519 + ChaCha20-Poly1305 Double Ratchet 1-1 E2EE (sıra dışı paket desteği + şifreli oturum kaydı)
- [x] `ml-kem` 0.3 NIST FIPS 203 ML-KEM-768 PQ-Hybrid anahtar anlaşması (`HybridSharedSecret`)
- [x] 60 haneli Güvenlik Numarası (`safety_number`) SAS doğrulaması + ChatScreen doğrulama kartı
- [x] Canlı `ReadReceipt` (çift yeşil tik) ve çevrimdışı `QUEUED` otomatik yeniden deneme

## Faz 5 — Telegram Özellikleri
### Faz 5.1 — iroh-gossip Grup & Kanal + Davet Kodu (TAMAMLANDI)
- [x] `iroh-gossip` 0.103 (`iroh` 1.7 uyumlu, C/OpenSSL yok) + tek endpoint üzerinde `/lucide/dm/1` + `/lucide/gossip/1` ALPN çoklaması (`iroh::protocol::Router`)
- [x] 32 bayt `TopicId` + `lucide-topic://<topic_hex>?peer=<owner>&kind=group|channel&name=<url_encoded>` davet kodu üretimi/çözümü
- [x] Kanal kuralı: yalnız owner Ed25519 imzalı yayın; aboneler owner olmayan zarfları düşer
- [x] Grup kuralı: her üye kendi anahtarıyla imzalı yayın; `ChatEvent::TopicMessageReceived`
- [x] UniFFI: `create_topic` / `parse_topic_invite` / `join_topic` / `send_topic_text` + iki düğümlü gossip entegrasyon testleri
- [x] Android: FAB "Davet Kodu ile Katıl", otomatik yeniden katılım, üst bar "Davet Kopyala", kanalda owner olmayana salt-okunur bant
### Faz 5.2 — Medya, QR ve Grup E2EE (TAMAMLANDI)
- [x] Sesli not dalga formu ve `/lucide/blobs/1` (BLAKE3 + ChaCha20-Poly1305) şifreli fotoğraf/dosya transferi (Faz 5.2b)
- [x] Grup E2EE — Sender Keys (simetrik zincir + 1-1 PQ-Hibrit DM anahtar dağıtımı + key rotation) (Faz 5.2c)
- [ ] Grup Sender Keys → MLS yükseltme yolu

## Faz 6 — Topluluk Servis Düğümü Ağı (`lucide-node`)
### Faz 6.1 — `/lucide/names/1` + `/lucide/mailbox/1` + `lucide-node` (TAMAMLANDI)
- [x] Saf Rust bağımsız `lucide-node` servis düğümü ikilisi (sıfır yeni crate, VPS/Raspberry Pi/Termux uyumlu)
- [x] `/lucide/names/1`: Ed25519 imzalı + BLAKE3 Proof-of-Work anti-squatting benzersiz `@kullanıcıadı` kayıt defteri (1 yıllık yenilenebilir kira, uygulama silinse bile çalınamaz)
- [x] `/lucide/mailbox/1`: Sıfır-bilgi (zero-knowledge) çevrimdışı şifreli posta kutusu + Ed25519 imzalı `Fetch` + çevrimdışı DM otomatik bırakma
- [x] UniFFI: `set_service_nodes`, `register_username`, `resolve_username`, `sync_mailbox` + loopback servis düğümü entegrasyon testleri
### Faz 6.2 — Android Servis Düğümleri, `@kullanıcıadı` Tescil ve Çevrimdışı Senkron Arayüzü (TAMAMLANDI)
- [x] Ayarlar → Topluluk Servis Düğümleri yönetimi ve benzersiz `@kullanıcıadı` tescil/yenileme kartı
- [x] Yeni Sohbet penceresinde `@kullanıcıadı` ile doğrudan kişi bulma ve ekleme
- [x] Uygulama açılışında ve ağ değişiminde otomatik `sync_mailbox()` arka plan çekimi
### Faz 6.3 — Düğümler Arası Gossip Mesh, Deterministik CRDT & VPS Yayını (TAMAMLANDI)
- [x] `lucide-node` düğümleri arası gerçek zamanlı `iroh-gossip` (`/lucide/node-mesh/1`) + `/lucide/sync/1` anti-entropy `@kullanıcıadı` çoğaltması
- [x] Deterministik CRDT çakışma çözümü (varış sırasından bağımsız tek sahip yakınsaması) + düğüm kapanışına dayanıklılık testi
- [x] `lucide-node` CLI `--data-dir`, `--peers` / `LUCIDE_PEERS`, `--private` modları ve Linux `x86_64` / `aarch64` CI ikilileri + `docs/SERVICE_NODE.md`

## Faz 7 — Zengin Mesaj Etkileşimleri
### Faz 7.1 — Şifreli P2P Tepkiler, Düzenleme ve Herkesten Silme (TAMAMLANDI)
- [x] `InnerDmPayload` ve `InnerGroupPayload` geriye uyumlu `Reaction`, `Edit`, `Delete` varyantları (sıfır yeni crate)
- [x] 1-1 PQ-Hibrit DM (+ çevrimdışı `/lucide/mailbox/1` yedeği) ve Grup E2EE (Sender Keys) üzerinden şifreli tepki, düzenleme ve herkesten silme
- [x] Ed25519 gönderici kimliği doğrulaması: yalnızca mesajın gerçek sahibi kendi mesajını düzenleyebilir veya herkesten silebilir
- [x] `ChatScreen`: "Düzenle" aksiyonu, "DÜZENLENİYOR" yazma çubuğu, "Herkesten Sil" etiketi ve balonda "düzenlendi · " göstergesi
### Faz 7.2 — Canlı Yazıyor… (Typing Indicator) & Çevrimiçi Durum (Presence) (TAMAMLANDI)
- [x] `InnerDmPayload::Typing { active }` (sıfır merkezi sunucu, yalnızca canlı E2EE, posta kutusuna düşmez) + `ChatEvent::TypingReceived`
- [x] `handle_conn` gerçek zamanlı eş bağlantı açılış/kapanışında `PeerStatusChanged` + sohbet açılışında `probe_peer_presence`
- [x] `ChatScreen` üst çubukta canlı `"yazıyor…"`, yeşil noktalı `"çevrimiçi"` ve `"son görülme HH:mm"` göstergeleri
- [x] Ayarlar → "Yazıyor ve Çevrimiçi Durumu" gizlilik anahtarı (kapatıldığında sinyal ve yoklama durdurulur)
### Faz 7.3 — Yerel Bildirimler & Sohbet İçi Mesaj Arama (TAMAMLANDI)
- [x] `MessageNotifier`: Sıfır FCM / Google Play Services ile yerel Android mesaj bildirimleri (`lucide_messages` kanalı, kilit ekranında içerik daima gizli, tıklayınca doğrudan ilgili sohbete atlama)
- [x] Ayarlar → "Yerel Mesaj Bildirimleri" ve "Bildirimde Mesaj Önizlemesi" gizlilik anahtarları + Android 13+ `POST_NOTIFICATIONS` izni
- [x] `ChatScreen`: Üst çubuktan açılan sohbet içi mesaj/dosya arama çubuğu, eşleşme sayacı (`1/N`), yukarı/aşağı atlama ve vurgulu balon kenarlığı

## Faz 8 — Sohbet Yönetimi, Görünüm & Cihaz İçi Gizlilik Kilidi
### Faz 8.0 — UpChord Esinli Liquid Glass & Material 3 Expressive+ Arayüzü (TAMAMLANDI)
- [x] `LucideDesignSystem.kt` + `LucideTheme.kt`: Liquid Glass, Material 3 Expressive, Material 3 Expressive+ ve Klasik Lucide canlı geçiş
- [x] Kayan cam klasör seçici (`LucideSegmentedPillBar`), aurora arka plan, yaylı dokunma tepkisi ve Android 12+ dinamik vurgu renkleri
### Faz 8.1 — Sohbet Yönetimi & Cihaz İçi PIN Kilidi (TAMAMLANDI)
- [x] Okunmamış mesaj rozeti (`unreadCount`), sohbeti başa sabitleme (`pinned`) ve sohbet bazlı bildirim susturma (`muted`) + uzun basma sohbet menüsü
- [x] Mesaj iletme (`İlet`): sohbet içi uzun basma menüsünden seçili metni başka sohbete tek dokunuşla iletme
- [x] Sıfır Play Services cihaz içi 6 haneli gizlilik PIN kilidi (`AppLockStore` PBKDF2-HMAC-SHA256 + `AppLockScreen` Liquid Glass/Expressive+ tuş takımı)
### Faz 8.2 — Şifreli Yedekleme (.lucidebackup), Kişi Engelleme & Sohbet Temizleme (TAMAMLANDI)
- [x] `LocalChatStore.exportEncryptedBackup` / `importEncryptedBackup`: 12-kelime kimlikten türetilen Rust ChaCha20-Poly1305 `db_key` ile şifreli `.lucidebackup` dışa/içe aktarma (sıfır bulut, Android SAF)
- [x] Cihaz içi engelleme listesi (`blockedPeers`): engellenen `Account ID` kaynaklı DM/medya/yazıyor sinyallerini sessizce düşürme + Ayarlar'dan engel kaldırma
- [x] Sohbet uzun basma menüsüne **Mesaj geçmişini temizle**, **Sohbeti sil** ve **Kişiyi engelle / Engeli kaldır** aksiyonları

## Faz 9 — Güvenlik & Kararlılık Sertleştirme (TAMAMLANDI)
- [x] `AppViewModel.kt`: `importEncryptedBackup` derleme hatası (`ensureSavedChat`), `createChat` `blockedPeers` kaybı ve FIFO `persistExecutor` sıralı yazım düzeltildi (`381d3e4`)
- [x] `e2ee.rs`: Kalıcı `consumed_inits` + bellek-içi `unadopted_inits` replay/session-rollback koruması, `skip_message_keys` replay reddi, `fsync` atomik yazım ve hata durumunda durum geri alma (`3c482ad`)
- [x] `service_node.rs`: `NAME_CLOCK_SKEW_MS` (2 dk) backdate ad gaspı koruması, güvenilen `--peers` `/lucide/sync/1`, `MAX_NAME_RECORDS`, gönderici bazlı/global posta kutusu kotaları + v1 migrasyon, `node_key.bin` `0600` + `Zeroizing` (`bbdc3df`)
- [x] `network.rs` + `ffi.rs`: 1-1 DM düz metin downgrade reddi, `shutdown` `await_holding_lock` deadlock düzeltmesi, `nativePing` `unsafe` imzası ve sıfır-uyarı `cargo clippy` (`bbdc3df`)
- [x] Android gizlilik sertleştirmesi: PBKDF2 PIN üstel bekleme + arka plan doğrulama + kapatırken PIN onayı + maskeli giriş, heap `currentMnemonic` kaldırma, `filesDir/media/` ve 24 sa `filesDir/blobs/` temizliği (`7a9bf66`, `6443bb2`)
- [x] CI: `android-release.yml` içine `cargo clippy --locked --all-targets -- -D warnings` kapısı eklendi ve `docs/PROTOCOL.md` v0.8 senkronize edildi

## Faz 10 — Nagram X Arayüz Yenileme, Diskte Şifreli Medya & Kotlin Testleri (TAMAMLANDI)
- [x] `rust-core/src/network/`: 4.157 satırlık `network.rs` `service_client.rs`, `blobs.rs`, `codec.rs`, `gossip.rs` ve `tests.rs` alt modüllerine ayrıldı (`network.rs` 1.462 satır)
- [x] Diskte şifreli medya (`EncryptedMediaStore.kt`): `filesDir/media/*.lmd` (`LUCIDMD1` + ChaCha20-Poly1305 `db_key`), bellek-içi görsel çözme, geçici oynatma önbelleği temizliği (`LocalMediaDecryptor`)
- [x] `AppViewModel.kt` modülerleştirme (`AppViewModelHelpers.kt`: `MainTab`, `AppSettingsStore`, saf doğrulama/hata yardımcıları)
- [x] Kotlin JVM birim testleri (`junit` + `org.json`): `LocalChatStoreTest`, `EncryptedMediaStoreTest`, `AppLockStoreTest` + CI `:app:testDebugUnitTest` kapısı
- [x] Tam arayüz yenileme (Nagram X koyu arduvaz `#121A22` + `#2FA0F6` + 4 sekmeli yüzen cam alt çubuk): `ChatListScreen`, yeni `ContactsScreen`, gruplanmış `SettingsScreen`, yeni `ProfileScreen` ve tüm ekranlarda sıfır sabit `LucidePalette.*` (`LocalLucideTokens`)

## Faz 11 — Gizli Klavye, FFI Temizliği & Sohbet Üst Çubuk Cilası (TAMAMLANDI)
- [x] Kullanılmayan `NativeBridge.java` ve ham `unsafe` JNI `nativePing` kodu kaldırıldı (`rust-core/src/ffi.rs` içinde yalnızca Android DNS için zorunlu `JNI_OnLoad` kaldı)
- [x] Global Gizli Klavye (`EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING`): `MainActivity` `IncognitoKeyboardHost` (`InterceptPlatformTextInput`) varsayılan açık + Ayarlar → **Gizlilik ve Güvenlik** aç/kapa anahtarı (`AppSettingsStore`)
- [x] `ChatScreen` üst çubuğuna `38.dp` Nagram X `LucideAvatar` (Kayıtlı Mesajlar rozeti ve çevrimiçi noktası) eklendi

## Faz 12 — Nagram X Balon Uyumu & Sekme/Buton/Seçenek Animasyonları (TAMAMLANDI)
- [x] Nagram X balon paleti (`LucideStyleTokens`: `outgoingBubble`, `outgoingQuote`, `outgoingMeta`, `outgoingAccent` + `ChatScreen` eski yeşil sabitlerinin temizlenmesi ve arama vurgu kenarlık animasyonu)
- [x] Sekme & ekran geçişleri: `LucideFloatingBottomBar` kayan cam aktif kapsül + yaylı ikon ölçek/yükselme, `MainActivity` 4 sekme ve sohbet aç/kapa `AnimatedContent`, `ChatListScreen` klasör geçişi, `ProfileScreen` sekme geçişi ve `SettingsScreen` alt sayfa kayma geçişi
- [x] Buton & seçenek animasyonları: `lucideInteractiveScale` / `lucideBouncyClick` yaylı basma (`ChatScreen` Gönder↔Mikrofon `AnimatedContent`, yanıt/düzenleme/arama/sabitleme `AnimatedVisibility`, FAB'lar, `ContactsScreen` dönen sıralama butonu, `SettingsScreen` stil/vurgu rengi/taşıma modu renk+ölçek+tik animasyonları)

## Faz 13 — RFC 9420 OpenMLS Grup E2EE Yükseltmesi (TAMAMLANDI)
- [x] Saf-Rust `openmls 0.10.0` + `openmls_rust_crypto 0.7.0` + `openmls_basic_credential 0.7.0` bağımlılıkları (`MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519`, sıfır C/OpenSSL bağımlılığı)
- [x] `rust-core/src/mls.rs` (`MlsManager`): Lucide Ed25519 `Account ID` ile deterministik `BasicCredential` + `SignatureKeyPair` eşlemesi, TreeKEM `self_update` (PCS) + üye ekleme/çıkarma, sahte `KeyPackage`/gönderici çapraz doğrulaması ve `mls_state_<scope>.enc` atomik ChaCha20-Poly1305 kalıcılığı
- [x] P2P taşıma entegrasyonu: 1-1 PQ-Hibrit DM + çevrimdışı posta kutusu üzerinden `MlsKeyPackage` / `MlsWelcome` akışı, `/lucide/gossip/1` üzerinde `Payload::MlsMessage`, `pending_mls` tamponlama ve `docs/PROTOCOL.md` v0.9 + Android `GroupE2eeDialog` MLS Epoch arayüzü


