# AGENTS.md — Lucide: P2P Merkeziyetsiz Mesajlaşma (Kotlin + Rust + Java · OpenCode / DeepSeek)

Bu dosya OpenCode tarafından her oturum başında otomatik okunan **Lucide** proje anayasasıdır ve özellikle **DeepSeek V4.1 Flash** ile **DeepSeek V4 Pro** modellerinin her adımda **Max Effort** derinliğiyle, en düşük kota tüketimiyle çalışması için yapılandırılmıştır.

---

## 1. Otomatik Model + Max Effort Yönlendirme Kuralı

Her görev, plan veya sonraki adım önerisinin **en üstüne** mutlaka şu satırı yaz (**Effort her zaman `Max` olarak sabitlenir**):

> **Model:** `<Model>` | **Effort:** `Max` — `<1 cümlelik gerekçe>`

| Rol | DeepSeek Modeli (OpenCode Go) | Effort | Aylık Limit | Kullanım Alanı |
| :--- | :--- | :--- | :--- | :--- |
| **Ana İş Atı (Varsayılan)** | **DeepSeek V4.1 Flash** | `Max` | 100 USD | Klasör/Gradle/Cargo iskeleti, GitHub/Git otomasyonu, Compose UI, Lucide ikon/tema, ViewModel (`StateFlow`), UniFFI/JNI köprü, yerel SQLite, `STATE.md` / `ROADMAP.md` |
| **Ağır Vites (Kurtarıcı)** | **DeepSeek V4 Pro** | `Max` | 15 USD | Kriptografi (E2EE/Double Ratchet/MLS), P2P NAT geçişi/relay/gossip mimarisi, FFI bellek güvenliği, deadlock/race-condition hataları |

**Kota kuralı:** Tüm görevler `Effort: Max` ile yürütülür; ancak `DeepSeek V4 Pro` yalnızca mimari, kriptografi veya inatçı ağ/FFI hatalarında açılır. Kritik adım bitince kullanıcıya **hemen `DeepSeek V4.1 Flash | Effort: Max`** ayarına dönmesi hatırlatılır.

---

## 2. Oturumlar Arası Kalıcı Hafıza ve Otomatik GitHub Senkronizasyonu

Proje yarıda kalsa veya cihaz değişse bile hiçbir kodun ve bağlamın kaybolmaması için her oturumda şu üç kapıyı uygula:

### A. İlk Kurulum: Otomatik GitHub Reposu Oluşturma (Tek Seferlik)
Projede henüz Git veya uzak GitHub reposu (`origin`) yoksa kod yazmaya başlamadan önce:
1. Güvenli `.gitignore` oluştur (`rust-core/target/`, `build/`, `.gradle/`, `local.properties`, `*.keystore`, `*.jks`, `.env`, `*.seed`, `*.key` kesinlikle hariç tutulur).
2. Yerel repo yoksa `git init -b main` çalıştır.
3. `gh auth status` ile GitHub CLI oturumunu kontrol et:
   - Oturum açıksa varsayılan olarak **gizli (private)** repo oluşturup ilk push'u yap:
     `gh repo create lucide --private --source=. --remote=origin --push`
   - `gh` kurulu değilse veya giriş yapılmamışsa kullanıcıya yalnızca `gh auth login` komutunu verip yerel commit ile devam et; token/şifre isteme.

### B. Oturum Başlangıcı (Start Gate)
Kod yazmadan önce sırasıyla:
1. `docs/STATE.md`, `docs/ROADMAP.md` ve `docs/PROTOCOL.md` dosyalarını oku (yoksa oluştur).
2. `git status -s` ve `git log -n 5 --oneline` çalıştır; uzak repo varsa `git fetch origin` ile geride kalınıp kalınmadığını kontrol et.
3. Bağımlılık veya sürüm varsayma; gerekiyorsa yalnızca `rust-core/Cargo.toml` ve `gradle/libs.versions.toml` dosyalarını oku.
4. Tüm repoyu tarama—yalnızca `docs/STATE.md` içindeki aktif dosyalara odaklan.

### C. Oturum Bitişi / Otomatik Git + GitHub Güncelleme (Auto-Sync Handoff)
Çalışan ve doğrulanan (`cargo check` / `./gradlew ...`) her adımdan sonra otomatik olarak:
1. `docs/STATE.md` dosyasını **en fazla 50 satır** olacak şekilde güncelle (aktif faz, çalışan dosyalar, açık buglar, sıradaki tek görev).
2. Tamamlanan adımı `docs/ROADMAP.md` içinde `[x]` işaretle; FFI veya wire formatı değiştiyse `docs/PROTOCOL.md` dosyasını güncelle.
3. `git status -s` çıktısını kontrol ederek `.keystore`, `.jks`, `local.properties`, `.env` veya özel anahtar dosyasının sahnelenmediğinden emin ol.
4. Conventional Commit formatında commit at ve GitHub'a gönder:
   `git add -A && git commit -m "<tip>(<kapsam>): <kısa özet>" && git push origin main`
5. **Güvenlik sınırı:** Asla `git push --force` kullanma; internet/auth hatası olursa yerel commit'i koru ve tek satırla bildir.

---

## 3. DeepSeek İçin Katı Kodlama ve Anti-Halüsinasyon Kuralları

DeepSeek modellerinde maksimum kararlılık için şu kurallara istisnasız uy:
- **Önce sözleşme (Contract-First):** Kotlin veya Java kodu yazmadan önce `docs/PROTOCOL.md` içindeki `#[uniffi::export]` veya JNI imzasını kontrol et; sözleşme güncellenmeden çağrı tarafını değiştirme.
- **Küçük ve odaklı diff:** Tek turda en fazla **1–3 dosya** düzenle; çalışmakta olan dosyanın tamamını gereksiz yere yeniden yazma.
- **Kütüphane/API uydurma yasağı:** `Cargo.toml` veya `libs.versions.toml` içinde olmayan crate/paket API'si kullanma; yeni bağımlılık gerekiyorsa önce açıkça öner.
- **Doğrulamadan push etme:** Rust değişikliklerinden sonra `cargo check` / `cargo test`, Android tarafında `./gradlew :app:compileDebugKotlin` çalıştırmadan `git push` yapma (ortam müsait değilse açıkça belirt).
- **Lisans temizliği:** Tasarım dili `session-foundation/session-android` uygulamasından esinlenir (koyu-öncelikli minimalist gizlilik arayüzü, Lucide ikon seti); ancak **GPL-3.0 kodunu kopyalama**, tüm UI ve çekirdek kodu sıfırdan özgün yaz.

---

## 4. Mimari ve Dil Sorumlulukları (Kotlin + Rust + Java)

### A. Rust Çekirdeği (`rust-core/` — `lucide_core`)
- **Kimlik (Telefon Numarasız):** Ed25519 anahtar çifti + 12/24 kelimelik BIP-39 kurtarma ifadesi (`AccountId` = `iroh::EndpointId`).
- **P2P Taşıma Katmanı (`iroh`):** Tek `iroh::Endpoint` üzerinde QUIC + UDP hole punching + şifreli relay fallback; ALPN çoklamasıyla `/lucide/dm/1`, `/lucide/gossip/1` (`iroh-gossip`) ve `/lucide/blobs/1` (`iroh-blobs`, BLAKE3).
- **Uçtan Uca Şifreleme (E2EE):** 1-1 sohbetlerde X25519 + Double Ratchet (`ChaCha20-Poly1305`); gruplarda Sender Keys → MLS yolu; kanallarda Ed25519 imzalı yayın.
- **Çevrimdışı Teslimat:** Yerel şifreli SQLite (`outbox`) + gönüllü/topluluk şifreli mailbox desteği.
- **FFI Köprüsü:** Kotlin için `uniffi` (`rust-core/src/ffi.rs`); sistem servisi ve yüksek frekanslı bayt tamponları için ince JNI girişleri.

### B. Kotlin Katmanı (`app/src/main/kotlin/com/lucide/`)
- **Tasarım Sistemi (Session Android Referansı):** Koyu-öncelikli minimalist gizlilik teması, yüksek kontrastlı vurgu rengi, **Lucide** ikon seti; telefon numarasız `Account ID` / QR onboarding, Telegram klasörlü sohbet listesi (Tümü, Kişiler, Gruplar, Kanallar), yanıt/sabitleme/tepki, sesli not dalga formu, süreli mesajlar ve P2P dosya paylaşımı.
- **Durum Yönetimi:** Jetpack Compose (Material 3) + MVVM + `StateFlow` + Kotlin Coroutines. UI katmanı doğrudan kripto veya soket işlemi yapmaz.

### C. Java Katmanı (`app/src/main/java/com/lucide/bridge/`)
- `NativeBridge.java`: `System.loadLibrary("lucide_core")` ve düşük seviyeli JNI köprüsü.
- `P2PForegroundService.java`: `ConnectivityManager` ile Wi-Fi ↔ Mobil Veri geçişlerini yakalayıp `LucideNode.on_network_changed()` çağrısını tetikleyen pil dostu foreground servis.
- `HardwareKeyStore.java`: Android Keystore / Biometric ile kök sır ve veritabanı anahtarı sarma.

---

## 5. Proje Klasör Yapısı

```text
lucide/
├── AGENTS.md
├── .gitignore
├── docs/
│   ├── STATE.md                 # Canlı hafıza (maks. 50 satır)
│   ├── ROADMAP.md               # Faz bazlı ilerleme listesi
│   └── PROTOCOL.md              # Dondurulmuş iroh + E2EE + UniFFI/JNI sözleşmesi
├── rust-core/
│   ├── Cargo.toml               # crate adı: lucide_core
│   └── src/
│       ├── lib.rs
│       ├── identity.rs          # Ed25519 + Seed Phrase
│       ├── crypto.rs            # E2EE (1-1 ve grup)
│       ├── network.rs           # iroh QUIC, NAT traversal, gossip, blobs
│       ├── storage.rs           # Şifreli SQLite + outbox
│       └── ffi.rs               # UniFFI + JNI dışa aktarımları
└── app/
    └── src/main/
        ├── java/com/lucide/bridge/
        │   ├── NativeBridge.java
        │   ├── P2PForegroundService.java
        │   └── HardwareKeyStore.java
        └── kotlin/com/lucide/
            ├── ui/theme/        # Session tarzı koyu tema + renk/tipografi
            ├── ui/screens/      # Onboarding, ChatList, Chat, Channels, Settings
            ├── viewmodel/       # StateFlow tabanlı ViewModel'ler
            └── data/            # Rust FFI Repository sarmalayıcısı
```

---

## 6. Faz Bazlı Yol Haritası (`docs/ROADMAP.md` Çekirdeği)

- **Faz 0 (Repo & GitHub):** `.gitignore`, `git init`, özel `lucide` GitHub reposu (`gh repo create lucide --private`), `docs/STATE.md` ve `docs/ROADMAP.md` ilk push.
- **Faz 1 (İskelet & FFI):** Gradle + `rust-core` (`lucide_core`, `cargo-ndk`) + `NativeBridge.java` + UniFFI `LucideNode::start` ve `account_id()` ping doğrulaması.
- **Faz 2 (Session Tarzı UI Kabuğu):** Koyu gizlilik teması, Lucide ikonlar, telefon numarasız `Account ID` / QR onboarding, Telegram klasörlü sohbet listesi ve sohbet ekranı.
- **Faz 3 (Kimlik & Şifreli Depolama):** Rust Ed25519 + BIP-39 seed, `HardwareKeyStore.java`, şifreli SQLite mesaj/sohbet kaydı.
- **Faz 4 (P2P 1-1 Mesajlaşma & E2EE):** `iroh` `/lucide/dm/1`, NAT traversal/relay, 1-1 E2EE metin mesajı, ACK ve çevrimdışı kuyruk.
- **Faz 5 (Telegram Özellikleri):** `iroh-gossip` gruplar ve imzalı kanallar, yanıt/sabitleme/tepki, sesli not, `iroh-blobs` dosya transferi ve süreli mesajlar.

---

## 7. Standart Yanıt Çıktısı

Her görev tesliminde şu sırayı uygula:
1. **Model + Max Effort** etiketi (`**Model:** ... | **Effort:** Max`).
2. **Değiştirilen dosyalar** (en fazla 1–3 dosya, kısa özet).
3. **Doğrulama sonucu** (`cargo check` / `./gradlew ...`).
4. **Hafıza & GitHub senkronizasyonu** (`docs/STATE.md` güncellemesi + atılan commit ve `git push` durumu).
