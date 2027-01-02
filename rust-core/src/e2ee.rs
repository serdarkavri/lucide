//! Faz 4.2: Post-Kuantum Hibrit E2EE (ML-KEM-768 + X25519) + Double Ratchet + Güvenlik Numarası.
//!
//! `docs/PROTOCOL.md` (ADR-002) ile uyumlu saf Rust uçtan uca şifreleme motoru:
//! - Kimlik anahtarları BIP-39 kurtarma ifadesinden deterministik türetilir:
//!   - `lucide/v1/e2ee-x25519` -> X25519 kimlik anahtar çifti
//!   - `lucide/v1/pq-mlkem768` -> NIST FIPS 203 ML-KEM-768 anahtar çifti
//! - Oturum başlangıcı (PQ-Hibrit):
//!   `HybridSharedSecret = BLAKE3_KDF("lucide-pq-v1", DH(IK_a, IK_b) || DH(EK_a, IK_b) || MLKEM768_SS || sorted(ID_a, ID_b))`
//! - Her mesaj tek kullanımlık ChaCha20-Poly1305 anahtarı ve ilişkili başlık verisi (AAD) ile şifrelenir;
//!   her karşılıklı yanıt turunda X25519 DH Ratchet adımı ile ileri gizlilik (Forward Secrecy) ve
//!   sızıntı sonrası toparlanma (Post-Compromise Security) sağlanır.
//! - Aktif oturumlar ve doğrulanmış eş anahtarları `db_key` ile ChaCha20-Poly1305 şifrelenerek
//!   `data_dir/e2ee_state_<scope>.enc` dosyasına atomik yazılır.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit, Payload as AeadPayload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use ml_kem::{
    Ciphertext, Decapsulate, DecapsulationKey, Encapsulate, EncapsulationKey, Key, KeyExport,
    MlKem768, Seed,
};
use serde::{Deserialize, Serialize};
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};
use zeroize::{Zeroize, Zeroizing};

use crate::ffi::CoreError;
use crate::identity::IdentityMaterial;

/// `docs/PROTOCOL.md` ADR-002 PQ-Hibrit kök anahtar ayırma bağlamı.
const HYBRID_KDF_CONTEXT: &str = "lucide-pq-v1";
/// SAS Güvenlik Numarası bağlamı.
const SAFETY_NUMBER_CONTEXT: &str = "lucide-safety-number-v1";
/// Tüketilmiş PQ-Hibrit el sıkışma kimliği bağlamı (replay/rollback koruması).
const INIT_ID_KDF_CONTEXT: &str = "lucide-pq-init-id-v1";
/// Kalıcı olarak saklanan azami tüketilmiş PQ el sıkışma kimliği sayısı.
const MAX_CONSUMED_INITS: usize = 512;
/// Sıra dışı gelen paketler için tek oturumda saklanan azami atlanmış mesaj anahtarı.
const MAX_SKIP: usize = 64;
/// Yerel şifreli durum dosyası nonce uzunluğu.
const STATE_NONCE_LEN: usize = 12;
/// Yerel şifreli durum dosyası Poly1305 tag uzunluğu.
const STATE_TAG_LEN: usize = 16;

/// Eşin canlı `/lucide/dm/1` üzerinden paylaştığı Ed25519-imzalı PQ PreKey paketi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PreKeyBundle {
    /// 32 bayt X25519 kimlik açık anahtarı.
    pub(crate) x25519_pk: [u8; 32],
    /// 1184 bayt FIPS 203 ML-KEM-768 kapsülleme açık anahtarı.
    pub(crate) mlkem768_ek: Vec<u8>,
}

/// İlk şifreli mesajla birlikte taşınan PQ-Hibrit oturum kurulum verisi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PqHandshakeInit {
    /// Göndericinin 32 bayt X25519 kimlik açık anahtarı.
    pub(crate) sender_x25519_id_pk: [u8; 32],
    /// Göndericinin 1184 bayt ML-KEM-768 açık anahtarı (karşılıklı Güvenlik Numarası için).
    pub(crate) sender_mlkem768_ek: Vec<u8>,
    /// Göndericinin tek seferlik ephemeral X25519 açık anahtarı.
    pub(crate) eph_x25519_pk: [u8; 32],
    /// Alıcının ML-KEM-768 açık anahtarına kapsüllenmiş 1088 bayt PQ şifreli metin.
    pub(crate) mlkem768_ct: Vec<u8>,
}

/// Wire üzerinde `Payload::EncryptedDm` içinde taşınan Double Ratchet çerçevesi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct EncryptedMessage {
    /// Oturum karşı taraftan henüz yanıt almadıysa PQ-Hibrit el sıkışma verisi taşınır.
    pub(crate) init: Option<PqHandshakeInit>,
    /// Göndericinin mevcut DH Ratchet açık anahtarı.
    pub(crate) dh_pub: [u8; 32],
    /// Bir önceki gönderim zincirindeki mesaj sayısı (`PN`).
    pub(crate) prev_chain_len: u32,
    /// Mevcut gönderim zincirindeki mesaj sıra numarası (`N`).
    pub(crate) msg_num: u32,
    /// ChaCha20-Poly1305 şifreli `postcard(InnerDmPayload)` + 16 B Poly1305 etiketi.
    pub(crate) ciphertext: Vec<u8>,
}

/// Double Ratchet şifrelemesinin içinde korunan gerçek DM yükü.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum InnerDmPayload {
    Text {
        body: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
    },
    ReadReceipt {
        target_msg_id: [u8; 16],
    },
    /// Faz 5.2b: `/lucide/blobs/1` üzerinden aktarılan şifreli fotoğraf/dosya/sesli not üstverisi.
    Attachment {
        blob_hash: [u8; 32],
        blob_key: [u8; 32],
        blob_nonce: [u8; 12],
        size_bytes: u64,
        mime: String,
        file_name: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
    },
    /// Faz 5.2c: Grup E2EE Gönderici Anahtarı dağıtımı (1-1 PQ-Hibrit DM içinden taşınır).
    SenderKeyDistribution {
        topic_id: [u8; 32],
        key_id: u32,
        chain_key: [u8; 32],
        iteration: u32,
    },
    /// Faz 7.1: Şifreli 1-1 emoji tepkisi ekleme/kaldırma.
    Reaction {
        target_msg_id: [u8; 16],
        emoji: String,
        remove: bool,
    },
    /// Faz 7.1: Gönderenin kendi 1-1 mesajını düzenlemesi.
    Edit {
        target_msg_id: [u8; 16],
        new_body: String,
    },
    /// Faz 7.1: Gönderenin kendi 1-1 mesajını herkesten silmesi.
    Delete {
        target_msg_id: [u8; 16],
    },
    /// Faz 7.2: Uçtan uca şifreli anlık yazıyor göstergesi (yalnızca canlı, posta kutusuna düşmez).
    Typing {
        active: bool,
    },
    /// Faz 13: RFC 9420 MLS grup katılımı için tek kullanımlık `KeyPackage` (1-1 PQ-Hibrit DM içinde).
    MlsKeyPackage {
        topic_id: [u8; 32],
        key_package: Vec<u8>,
    },
    /// Faz 13: RFC 9420 MLS grup yöneticisinden gelen `Welcome` + ratchet tree (1-1 PQ-Hibrit DM içinde).
    MlsWelcome {
        topic_id: [u8; 32],
        welcome: Vec<u8>,
    },
}

/// Faz 5.2c: `/lucide/gossip/1` üzerinde taşınan Sender Keys şifreli grup mesajı.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct GroupEncryptedMessage {
    /// Göndericinin bu gruptaki aktif anahtar dönemi (rotation kimliği).
    pub(crate) key_id: u32,
    /// Gönderici zincirindeki tek kullanımlık mesaj sıra numarası.
    pub(crate) iteration: u32,
    /// ChaCha20-Poly1305 şifreli `postcard(InnerGroupPayload)` + 16 B Poly1305 etiketi.
    pub(crate) ciphertext: Vec<u8>,
}

/// Faz 5.2c: Sender Keys / MLS şifrelemesinin içinde korunan grup mesaj yükü.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum InnerGroupPayload {
    Text {
        body: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
    },
    /// Faz 7.1: Şifreli grup emoji tepkisi ekleme/kaldırma.
    Reaction {
        target_msg_id: [u8; 16],
        emoji: String,
        remove: bool,
    },
    /// Faz 7.1: Gönderenin kendi grup mesajını düzenlemesi.
    Edit {
        target_msg_id: [u8; 16],
        new_body: String,
    },
    /// Faz 7.1: Gönderenin kendi grup mesajını herkesten silmesi.
    Delete {
        target_msg_id: [u8; 16],
    },
}

/// 1-1 PQ-Hibrit DM üzerinden eşlere dağıtılacak Gönderici Anahtarı anlık görüntüsü.
#[derive(Clone)]
pub(crate) struct SenderKeySnapshot {
    pub(crate) topic_id: [u8; 32],
    pub(crate) key_id: u32,
    pub(crate) chain_key: [u8; 32],
    pub(crate) iteration: u32,
}

impl Drop for SenderKeySnapshot {
    fn drop(&mut self) {
        self.chain_key.zeroize();
    }
}

/// Grup mesajı çözme hatası: eksik anahtar (tamponla + anahtar iste) vs. geçersiz/tekrar paket.
#[derive(Debug)]
pub(crate) enum GroupDecryptError {
    MissingSenderKey,
    #[allow(dead_code)]
    Failed(CoreError),
}

/// Grup E2EE durum özeti (UI + UniFFI).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupE2eeInfo {
    /// Aktif dönem: MLS Epoch numarası (veya geriye dönük Sender Key kimliği).
    pub key_id: u32,
    /// Grupta doğrulanan diğer üye sayısı.
    pub peer_keys_count: u32,
    /// Aktif grup E2EE protokolü (`"MLS (RFC 9420)"` veya `"Sender Keys"`).
    pub protocol: String,
}

/// Tek bir `(topic_id, sender_id)` için simetrik zincir durumu.
#[derive(Clone, Serialize, Deserialize)]
struct SenderKeyState {
    key_id: u32,
    chain_key: [u8; 32],
    iteration: u32,
    skipped: Vec<(u32, [u8; 32])>,
}

impl Drop for SenderKeyState {
    fn drop(&mut self) {
        self.chain_key.zeroize();
        for (_, key) in &mut self.skipped {
            key.zeroize();
        }
    }
}

/// Şifreli diske yazılan grup Sender Keys deposu (`group_e2ee_state_<scope>.enc`).
/// 1-1 `e2ee_state_<scope>.enc` dosyasından ayrı tutularak eski oturumlarla %100 uyumluluk korunur.
#[derive(Default, Serialize, Deserialize)]
struct PersistedGroupE2eeState {
    outgoing: HashMap<[u8; 32], SenderKeyState>,
    incoming: HashMap<([u8; 32], [u8; 32]), SenderKeyState>,
}

/// Sıra dışı paketler için saklanan tek kullanımlık mesaj anahtarı.
#[derive(Clone, Serialize, Deserialize)]
struct SkippedKey {
    dh_pub: [u8; 32],
    msg_num: u32,
    message_key: [u8; 32],
}

impl Drop for SkippedKey {
    fn drop(&mut self) {
        self.message_key.zeroize();
    }
}

/// İki eş arasındaki Double Ratchet oturum durumu.
#[derive(Clone, Serialize, Deserialize)]
struct RatchetSession {
    dh_self_sk: [u8; 32],
    dh_self_pk: [u8; 32],
    dh_remote_pk: Option<[u8; 32]>,
    root_key: [u8; 32],
    send_chain_key: Option<[u8; 32]>,
    recv_chain_key: Option<[u8; 32]>,
    send_count: u32,
    recv_count: u32,
    prev_send_count: u32,
    skipped: Vec<SkippedKey>,
    /// Karşı taraftan ilk doğrulanmış yanıt gelene kadar ilk el sıkışma paketi eklenir.
    pending_init: Option<PqHandshakeInit>,
    has_received_reply: bool,
}

impl Drop for RatchetSession {
    fn drop(&mut self) {
        self.dh_self_sk.zeroize();
        self.root_key.zeroize();
        if let Some(ref mut ck) = self.send_chain_key {
            ck.zeroize();
        }
        if let Some(ref mut ck) = self.recv_chain_key {
            ck.zeroize();
        }
    }
}

impl RatchetSession {
    /// Başlatıcı (Alice) oturumunu PQ-Hibrit ortak sırdan kurar.
    fn init_initiator(
        shared_secret: &[u8; 32],
        peer_ratchet_pk: [u8; 32],
        init: PqHandshakeInit,
    ) -> Result<Self, CoreError> {
        let (dh_self_sk, dh_self_pk) = random_x25519_keypair()?;
        let dh_out = x25519_dh(&dh_self_sk, &peer_ratchet_pk);
        let (root_key, send_chain_key) = kdf_rk(shared_secret, &dh_out);
        Ok(Self {
            dh_self_sk: *dh_self_sk,
            dh_self_pk,
            dh_remote_pk: Some(peer_ratchet_pk),
            root_key: *root_key,
            send_chain_key: Some(*send_chain_key),
            recv_chain_key: None,
            send_count: 0,
            recv_count: 0,
            prev_send_count: 0,
            skipped: Vec::new(),
            pending_init: Some(init),
            has_received_reply: false,
        })
    }

    /// Yanıtlayıcı (Bob) oturumunu kendi X25519 kimlik anahtarı ve PQ-Hibrit ortak sırdan kurar.
    fn init_responder(
        shared_secret: &[u8; 32],
        my_x25519_sk: &[u8; 32],
        my_x25519_pk: [u8; 32],
    ) -> Self {
        Self {
            dh_self_sk: *my_x25519_sk,
            dh_self_pk: my_x25519_pk,
            dh_remote_pk: None,
            root_key: *shared_secret,
            send_chain_key: None,
            recv_chain_key: None,
            send_count: 0,
            recv_count: 0,
            prev_send_count: 0,
            skipped: Vec::new(),
            pending_init: None,
            has_received_reply: true,
        }
    }

    /// Bir sonraki giden mesajı şifreler ve gönderim zincirini bir adım ilerletir.
    fn encrypt(
        &mut self,
        sender_id: &[u8; 32],
        recipient_id: &[u8; 32],
        plaintext: &[u8],
    ) -> Result<EncryptedMessage, CoreError> {
        let send_ck = self
            .send_chain_key
            .ok_or_else(|| CoreError::Crypto("send chain not initialized".to_string()))?;
        let (next_ck, message_key) = kdf_ck(&send_ck);
        let msg_num = self.send_count;
        let prev_chain_len = self.prev_send_count;
        let dh_pub = self.dh_self_pk;
        let ad = build_associated_data(sender_id, recipient_id, &dh_pub, prev_chain_len, msg_num);
        let ciphertext = aead_encrypt(&message_key, plaintext, &ad)?;

        self.send_chain_key = Some(*next_ck);
        self.send_count = self.send_count.saturating_add(1);

        let init = if self.has_received_reply {
            None
        } else {
            self.pending_init.clone()
        };

        Ok(EncryptedMessage {
            init,
            dh_pub,
            prev_chain_len,
            msg_num,
            ciphertext,
        })
    }

    /// Gelen şifreli mesajı çözer; gerekirse DH Ratchet adımı uygular ve atlanmış anahtarları yönetir.
    fn decrypt(
        &mut self,
        sender_id: &[u8; 32],
        recipient_id: &[u8; 32],
        msg: &EncryptedMessage,
    ) -> Result<Zeroizing<Vec<u8>>, CoreError> {
        let ad = build_associated_data(
            sender_id,
            recipient_id,
            &msg.dh_pub,
            msg.prev_chain_len,
            msg.msg_num,
        );

        // 1) Önceden atlanmış anahtarlar arasında ara (sıra dışı gelen paketler).
        if let Some(pos) = self
            .skipped
            .iter()
            .position(|entry| entry.dh_pub == msg.dh_pub && entry.msg_num == msg.msg_num)
        {
            let skipped = self.skipped.remove(pos);
            let plain = aead_decrypt(&skipped.message_key, &msg.ciphertext, &ad)?;
            self.has_received_reply = true;
            self.pending_init = None;
            return Ok(plain);
        }

        // 2) Karşı taraf yeni DH Ratchet açık anahtarına geçtiyse DH Ratchet adımı uygula.
        let need_dh_ratchet = self.dh_remote_pk != Some(msg.dh_pub);
        if need_dh_ratchet {
            self.skip_message_keys(msg.prev_chain_len)?;
            self.dh_ratchet_step(msg.dh_pub)?;
        }

        // 3) Aynı zincirde eksik sıra numaraları varsa anahtarlarını sakla.
        self.skip_message_keys(msg.msg_num)?;

        let recv_ck = self
            .recv_chain_key
            .ok_or_else(|| CoreError::Crypto("receive chain not initialized".to_string()))?;
        let (next_ck, message_key) = kdf_ck(&recv_ck);
        let plain = aead_decrypt(&message_key, &msg.ciphertext, &ad)?;

        self.recv_chain_key = Some(*next_ck);
        self.recv_count = self.recv_count.saturating_add(1);
        self.has_received_reply = true;
        self.pending_init = None;
        Ok(plain)
    }

    /// Mevcut alım zincirindeki atlanmış mesaj anahtarlarını sınır dahilinde saklar.
    fn skip_message_keys(&mut self, until: u32) -> Result<(), CoreError> {
        let Some(mut recv_ck) = self.recv_chain_key else {
            return Ok(());
        };
        let Some(remote_pk) = self.dh_remote_pk else {
            return Ok(());
        };
        if until < self.recv_count {
            return Err(CoreError::Crypto(
                "replayed ratchet message number".to_string(),
            ));
        }
        let gap = (until - self.recv_count) as usize;
        if gap > MAX_SKIP {
            return Err(CoreError::Crypto(format!(
                "too many skipped ratchet messages ({gap} > {MAX_SKIP})"
            )));
        }
        while self.recv_count < until {
            let (next_ck, mk) = kdf_ck(&recv_ck);
            if self.skipped.len() >= MAX_SKIP {
                self.skipped.remove(0);
            }
            self.skipped.push(SkippedKey {
                dh_pub: remote_pk,
                msg_num: self.recv_count,
                message_key: *mk,
            });
            recv_ck = *next_ck;
            self.recv_count = self.recv_count.saturating_add(1);
        }
        self.recv_chain_key = Some(recv_ck);
        Ok(())
    }

    /// X25519 DH Ratchet adımı: alım zincirini yeniler, yeni yerel DH anahtar çifti üretir ve
    /// gönderim zincirini ileri taşır (Break-in Recovery).
    fn dh_ratchet_step(&mut self, new_remote_pk: [u8; 32]) -> Result<(), CoreError> {
        self.prev_send_count = self.send_count;
        self.send_count = 0;
        self.recv_count = 0;
        self.dh_remote_pk = Some(new_remote_pk);

        let dh_recv = x25519_dh(&self.dh_self_sk, &new_remote_pk);
        let (rk1, recv_ck) = kdf_rk(&self.root_key, &dh_recv);
        self.root_key = *rk1;
        self.recv_chain_key = Some(*recv_ck);

        let (new_sk, new_pk) = random_x25519_keypair()?;
        self.dh_self_sk.zeroize();
        self.dh_self_sk = *new_sk;
        self.dh_self_pk = new_pk;

        let dh_send = x25519_dh(&self.dh_self_sk, &new_remote_pk);
        let (rk2, send_ck) = kdf_rk(&self.root_key, &dh_send);
        self.root_key = *rk2;
        self.send_chain_key = Some(*send_ck);
        Ok(())
    }
}

/// Eski sürüm (v1) diske yazılan E2EE deposu (geriye uyumlu yükseltme için).
#[derive(Default, Deserialize)]
struct PersistedE2eeStateV1 {
    sessions: HashMap<[u8; 32], RatchetSession>,
    peer_bundles: HashMap<[u8; 32], PreKeyBundle>,
}

/// Disk üzerinde `db_key` ile şifrelenip saklanan E2EE oturum ve eş anahtar deposu.
#[derive(Default, Serialize, Deserialize)]
struct PersistedE2eeState {
    sessions: HashMap<[u8; 32], RatchetSession>,
    peer_bundles: HashMap<[u8; 32], PreKeyBundle>,
    consumed_inits: Vec<[u8; 32]>,
}

/// Düğüm başına tek PQ-Hibrit + Double Ratchet E2EE yöneticisi.
pub(crate) struct E2eeManager {
    my_id: [u8; 32],
    my_x25519_sk: Zeroizing<[u8; 32]>,
    my_x25519_pk: [u8; 32],
    my_mlkem_dk: DecapsulationKey<MlKem768>,
    my_mlkem_ek: Vec<u8>,
    db_key: Zeroizing<[u8; 32]>,
    state_path: Option<PathBuf>,
    state: Mutex<PersistedE2eeState>,
    unadopted_inits: Mutex<VecDeque<([u8; 32], u32)>>,
    group_state_path: Option<PathBuf>,
    group_state: Mutex<PersistedGroupE2eeState>,
}

impl E2eeManager {
    /// Kimlik materyalinden PQ-Hibrit + X25519 anahtarlarını türetir ve varsa
    /// `data_dir/e2ee_state_<scope>.enc` şifreli oturum deposunu yükler.
    pub(crate) fn new(data_dir: Option<&str>, identity: &IdentityMaterial) -> Result<Self, CoreError> {
        let my_id = crate::identity::hex_decode::<32>(&identity.account_id)
            .ok_or_else(|| CoreError::Crypto("invalid local account id hex".to_string()))?;
        let my_x25519_sk = identity.x25519_seed.clone();
        let my_x25519_pk = x25519_public_from_secret(&my_x25519_sk);

        let mlkem_seed = Seed::from(*identity.mlkem768_seed);
        let my_mlkem_dk = DecapsulationKey::<MlKem768>::from_seed(mlkem_seed);
        let my_mlkem_ek = my_mlkem_dk.encapsulation_key().to_bytes().as_slice().to_vec();

        let state_path = data_dir
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| {
                let scope = &identity.account_id[..16.min(identity.account_id.len())];
                PathBuf::from(dir).join(format!("e2ee_state_{scope}.enc"))
            });

        let group_state_path = data_dir
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| {
                let scope = &identity.account_id[..16.min(identity.account_id.len())];
                PathBuf::from(dir).join(format!("group_e2ee_state_{scope}.enc"))
            });

        let initial_state = match &state_path {
            Some(path) => load_e2ee_state(path, &identity.db_key).unwrap_or_default(),
            None => PersistedE2eeState::default(),
        };
        let initial_group_state = match &group_state_path {
            Some(path) => load_encrypted_blob(path, &identity.db_key).unwrap_or_default(),
            None => PersistedGroupE2eeState::default(),
        };

        Ok(Self {
            my_id,
            my_x25519_sk,
            my_x25519_pk,
            my_mlkem_dk,
            my_mlkem_ek,
            db_key: identity.db_key.clone(),
            state_path,
            state: Mutex::new(initial_state),
            unadopted_inits: Mutex::new(VecDeque::new()),
            group_state_path,
            group_state: Mutex::new(initial_group_state),
        })
    }

    /// Bu cihazın canlı `PreKeyRequest` yanıtında paylaşacağı PQ + X25519 açık anahtar paketi.
    pub(crate) fn local_bundle(&self) -> PreKeyBundle {
        PreKeyBundle {
            x25519_pk: self.my_x25519_pk,
            mlkem768_ek: self.my_mlkem_ek.clone(),
        }
    }

    /// Eş için aktif Double Ratchet oturumu kurulu mu?
    pub(crate) fn has_session(&self, peer_id: &[u8; 32]) -> bool {
        self.state
            .lock()
            .expect("e2ee lock poisoned")
            .sessions
            .contains_key(peer_id)
    }

    /// Eş cihaz yeniden kurulduğunda veya oturum senkronu bozulduğunda
    /// eski 1-1 Double Ratchet oturumunu temizler (sonraki mesaj yeni PQ-Hibrit el sıkışma başlatır).
    pub(crate) fn reset_session(&self, peer_id: &[u8; 32]) {
        let mut guard = self.state.lock().expect("e2ee lock poisoned");
        if guard.sessions.remove(peer_id).is_some() {
            let _ = self.persist_locked(&guard);
        }
    }

    /// Eşin doğrulanmış PQ PreKey paketini önbelleğe alır ve şifreli diske kaydeder.
    pub(crate) fn store_peer_bundle(
        &self,
        peer_id: [u8; 32],
        bundle: PreKeyBundle,
    ) -> Result<(), CoreError> {
        validate_mlkem768_ek(&bundle.mlkem768_ek)?;
        let mut guard = self.state.lock().expect("e2ee lock poisoned");
        let prev_bundle = guard.peer_bundles.insert(peer_id, bundle);
        if let Err(err) = self.persist_locked(&guard) {
            match prev_bundle {
                Some(old) => {
                    guard.peer_bundles.insert(peer_id, old);
                }
                None => {
                    guard.peer_bundles.remove(&peer_id);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    /// Eşin PreKey paketiyle PQ-Hibrit (X25519 + ML-KEM-768) oturumunu başlatır (idempotent).
    pub(crate) fn ensure_outbound_session(
        &self,
        peer_id: [u8; 32],
        bundle: PreKeyBundle,
    ) -> Result<(), CoreError> {
        let ek = validate_mlkem768_ek(&bundle.mlkem768_ek)?;
        let mut guard = self.state.lock().expect("e2ee lock poisoned");
        let prev_bundle = guard.peer_bundles.insert(peer_id, bundle.clone());
        if guard.sessions.contains_key(&peer_id) {
            if let Err(err) = self.persist_locked(&guard) {
                match prev_bundle {
                    Some(old) => {
                        guard.peer_bundles.insert(peer_id, old);
                    }
                    None => {
                        guard.peer_bundles.remove(&peer_id);
                    }
                }
                return Err(err);
            }
            return Ok(());
        }

        let (eph_sk, eph_pk) = random_x25519_keypair()?;
        let dh1 = x25519_dh(&self.my_x25519_sk, &bundle.x25519_pk);
        let dh2 = x25519_dh(&eph_sk, &bundle.x25519_pk);
        let (mlkem_ct, mlkem_ss_arr) = ek.encapsulate();
        let mut mlkem_ss = Zeroizing::new([0u8; 32]);
        mlkem_ss.copy_from_slice(mlkem_ss_arr.as_slice());

        let hybrid_secret = kdf_hybrid_root(&dh1, &dh2, &mlkem_ss, &self.my_id, &peer_id);
        let init = PqHandshakeInit {
            sender_x25519_id_pk: self.my_x25519_pk,
            sender_mlkem768_ek: self.my_mlkem_ek.clone(),
            eph_x25519_pk: eph_pk,
            mlkem768_ct: mlkem_ct.as_slice().to_vec(),
        };
        let session = RatchetSession::init_initiator(&hybrid_secret, bundle.x25519_pk, init)?;
        guard.sessions.insert(peer_id, session);
        if let Err(err) = self.persist_locked(&guard) {
            guard.sessions.remove(&peer_id);
            match prev_bundle {
                Some(old) => {
                    guard.peer_bundles.insert(peer_id, old);
                }
                None => {
                    guard.peer_bundles.remove(&peer_id);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    /// Aktif Double Ratchet oturumuyla `InnerDmPayload` şifreler ve durumu diske kaydeder.
    pub(crate) fn encrypt_dm(
        &self,
        peer_id: &[u8; 32],
        payload: &InnerDmPayload,
    ) -> Result<EncryptedMessage, CoreError> {
        let plain = Zeroizing::new(
            postcard::to_allocvec(payload)
                .map_err(|error| CoreError::Crypto(format!("inner payload encode failed: {error}")))?,
        );
        let mut guard = self.state.lock().expect("e2ee lock poisoned");
        let prev = guard
            .sessions
            .get(peer_id)
            .cloned()
            .ok_or_else(|| CoreError::Crypto("no active E2EE session for peer".to_string()))?;
        let mut candidate = prev.clone();
        let encrypted = candidate.encrypt(&self.my_id, peer_id, plain.as_slice())?;
        guard.sessions.insert(*peer_id, candidate);
        if let Err(err) = self.persist_locked(&guard) {
            guard.sessions.insert(*peer_id, prev);
            return Err(err);
        }
        Ok(encrypted)
    }

    /// Gelen `EncryptedMessage` paketini çözer; gerekiyorsa `PqHandshakeInit` ile
    /// yanıtlayıcı oturumunu kurar ve eşin PQ açık anahtarını doğrular.
    pub(crate) fn decrypt_dm(
        &self,
        peer_id: &[u8; 32],
        msg: &EncryptedMessage,
    ) -> Result<InnerDmPayload, CoreError> {
        let mut guard = self.state.lock().expect("e2ee lock poisoned");

        // Önce mevcut oturumla çözmeyi dene (özellikle yanıt gelmiş oturumlarda).
        if let Some(existing) = guard.sessions.get(peer_id).cloned() {
            let mut candidate = existing.clone();
            if let Ok(plain) = candidate.decrypt(peer_id, &self.my_id, msg) {
                if let Ok(decoded) = postcard::from_bytes::<InnerDmPayload>(plain.as_slice()) {
                    guard.sessions.insert(*peer_id, candidate);
                    if let Err(err) = self.persist_locked(&guard) {
                        guard.sessions.insert(*peer_id, existing);
                        return Err(err);
                    }
                    return Ok(decoded);
                }
            }
        }

        // Mevcut oturum yoksa veya eş yeni PQ-Hibrit el sıkışma başlattıysa yanıtlayıcı oturumu kur.
        let init = msg.init.as_ref().ok_or_else(|| {
            CoreError::Crypto("E2EE session missing and no PQ handshake init attached".to_string())
        })?;
        let init_id = handshake_init_id(peer_id, init);
        if guard.consumed_inits.contains(&init_id) {
            return Err(CoreError::Crypto("replayed PQ handshake init".to_string()));
        }
        validate_mlkem768_ek(&init.sender_mlkem768_ek)?;
        let ct = Ciphertext::<MlKem768>::try_from(init.mlkem768_ct.as_slice())
            .map_err(|_| CoreError::Crypto("invalid ML-KEM-768 ciphertext length".to_string()))?;
        let mlkem_ss_arr = self.my_mlkem_dk.decapsulate(&ct);
        let mut mlkem_ss = Zeroizing::new([0u8; 32]);
        mlkem_ss.copy_from_slice(mlkem_ss_arr.as_slice());

        let dh1 = x25519_dh(&self.my_x25519_sk, &init.sender_x25519_id_pk);
        let dh2 = x25519_dh(&self.my_x25519_sk, &init.eph_x25519_pk);
        let hybrid_secret = kdf_hybrid_root(&dh1, &dh2, &mlkem_ss, &self.my_id, peer_id);

        let mut responder =
            RatchetSession::init_responder(&hybrid_secret, &self.my_x25519_sk, self.my_x25519_pk);
        let plain = responder.decrypt(peer_id, &self.my_id, msg)?;
        let decoded = postcard::from_bytes::<InnerDmPayload>(plain.as_slice())
            .map_err(|error| CoreError::Crypto(format!("inner payload decode failed: {error}")))?;

        // Eş zamanlı başlatma durumunda deterministik kural:
        // - Mevcut oturum yoksa veya daha önce yanıt almışsa (eş cihazını sıfırlayıp yeni PQ oturumu
        //   başlatmıştır) yeni yanıtlayıcı oturumunu benimse.
        // - Her iki taraf aynı anda başlattıysa (`!cur.has_received_reply`) yalnızca `peer_id < my_id`
        //   ise karşı tarafın oturumunu benimse; böylece iki cihaz her zaman aynı oturumda birleşir.
        let adopt = match guard.sessions.get(peer_id) {
            None => true,
            Some(cur) => cur.has_received_reply || peer_id < &self.my_id,
        };
        if !adopt {
            let mut unadopted = self
                .unadopted_inits
                .lock()
                .expect("unadopted_inits lock poisoned");
            if unadopted.contains(&(init_id, msg.msg_num)) {
                return Err(CoreError::Crypto(
                    "replayed unadopted PQ handshake init".to_string(),
                ));
            }
            if unadopted.len() >= MAX_CONSUMED_INITS {
                unadopted.pop_front();
            }
            unadopted.push_back((init_id, msg.msg_num));
        }

        let prev_bundle = guard.peer_bundles.insert(
            *peer_id,
            PreKeyBundle {
                x25519_pk: init.sender_x25519_id_pk,
                mlkem768_ek: init.sender_mlkem768_ek.clone(),
            },
        );
        let prev_session = if adopt {
            guard.sessions.insert(*peer_id, responder)
        } else {
            None
        };
        let prev_consumed = if adopt {
            let snapshot = guard.consumed_inits.clone();
            if guard.consumed_inits.len() >= MAX_CONSUMED_INITS {
                guard.consumed_inits.remove(0);
            }
            guard.consumed_inits.push(init_id);
            Some(snapshot)
        } else {
            None
        };
        if let Err(err) = self.persist_locked(&guard) {
            if let Some(old_consumed) = prev_consumed {
                guard.consumed_inits = old_consumed;
            }
            if adopt {
                match prev_session {
                    Some(old) => {
                        guard.sessions.insert(*peer_id, old);
                    }
                    None => {
                        guard.sessions.remove(peer_id);
                    }
                }
            }
            match prev_bundle {
                Some(old) => {
                    guard.peer_bundles.insert(*peer_id, old);
                }
                None => {
                    guard.peer_bundles.remove(peer_id);
                }
            }
            return Err(err);
        }
        Ok(decoded)
    }

    /// Eşin PQ açık anahtarı önbellekteyse 60 haneli SAS Güvenlik Numarasını döndürür.
    pub(crate) fn safety_number_cached(&self, peer_id: &[u8; 32]) -> Option<String> {
        let guard = self.state.lock().expect("e2ee lock poisoned");
        let peer_bundle = guard.peer_bundles.get(peer_id)?;
        Some(compute_safety_number(
            &self.my_id,
            &self.my_x25519_pk,
            &self.my_mlkem_ek,
            peer_id,
            &peer_bundle.x25519_pk,
            &peer_bundle.mlkem768_ek,
        ))
    }

    /// UI güvenlik kartı için insan okunur E2EE oturum durumu.
    pub(crate) fn status_for_peer(&self, peer_id: &[u8; 32]) -> String {
        let guard = self.state.lock().expect("e2ee lock poisoned");
        if guard.sessions.contains_key(peer_id) {
            "PQ-Hibrit E2EE aktif · ML-KEM-768 + Double Ratchet".to_string()
        } else if guard.peer_bundles.contains_key(peer_id) {
            "PQ anahtarı doğrulandı · İlk mesajda Double Ratchet kurulacak".to_string()
        } else {
            "PQ-Hibrit E2EE · İlk temasta otomatik kurulacak".to_string()
        }
    }

    /// Şifreli E2EE durumunu atomik olarak diske yazar (temp + fsync + rename).
    fn persist_locked(&self, state: &PersistedE2eeState) -> Result<(), CoreError> {
        let Some(path) = &self.state_path else {
            return Ok(());
        };
        save_encrypted_blob(path, &self.db_key, state)
    }

    fn persist_group_locked(&self, state: &PersistedGroupE2eeState) -> Result<(), CoreError> {
        let Some(path) = &self.group_state_path else {
            return Ok(());
        };
        save_encrypted_blob(path, &self.db_key, state)
    }

    /// Faz 5.2c: Belirtilen grup için yerel Gönderici Anahtarını döndürür veya oluşturur.
    pub(crate) fn get_or_create_sender_key(
        &self,
        topic_id: [u8; 32],
    ) -> Result<SenderKeySnapshot, CoreError> {
        let mut guard = self.group_state.lock().expect("group e2ee lock poisoned");
        if let Some(existing) = guard.outgoing.get(&topic_id) {
            return Ok(SenderKeySnapshot {
                topic_id,
                key_id: existing.key_id,
                chain_key: existing.chain_key,
                iteration: existing.iteration,
            });
        }
        let created = new_sender_key_state(0)?;
        let snapshot = SenderKeySnapshot {
            topic_id,
            key_id: created.key_id,
            chain_key: created.chain_key,
            iteration: created.iteration,
        };
        guard.outgoing.insert(topic_id, created);
        if let Err(err) = self.persist_group_locked(&guard) {
            guard.outgoing.remove(&topic_id);
            return Err(err);
        }
        Ok(snapshot)
    }

    /// Faz 5.2c: Grup Gönderici Anahtarını yeni rastgele dönem (`key_id`) ve zincirle yeniler.
    pub(crate) fn rotate_sender_key(
        &self,
        topic_id: [u8; 32],
    ) -> Result<SenderKeySnapshot, CoreError> {
        let mut guard = self.group_state.lock().expect("group e2ee lock poisoned");
        let prev = guard.outgoing.get(&topic_id).cloned();
        let prev_id = prev.as_ref().map(|s| s.key_id).unwrap_or(0);
        let created = new_sender_key_state(prev_id)?;
        let snapshot = SenderKeySnapshot {
            topic_id,
            key_id: created.key_id,
            chain_key: created.chain_key,
            iteration: created.iteration,
        };
        guard.outgoing.insert(topic_id, created);
        if let Err(err) = self.persist_group_locked(&guard) {
            match prev {
                Some(old) => {
                    guard.outgoing.insert(topic_id, old);
                }
                None => {
                    guard.outgoing.remove(&topic_id);
                }
            }
            return Err(err);
        }
        Ok(snapshot)
    }

    /// Faz 5.2c: Bir grup üyesinin 1-1 PQ-Hibrit DM üzerinden gönderdiği Gönderici Anahtarını kaydeder.
    pub(crate) fn store_peer_sender_key(
        &self,
        topic_id: [u8; 32],
        sender_id: [u8; 32],
        key_id: u32,
        chain_key: [u8; 32],
        iteration: u32,
    ) -> Result<(), CoreError> {
        if key_id == 0 {
            return Err(CoreError::Crypto("invalid sender key id 0".to_string()));
        }
        let mut guard = self.group_state.lock().expect("group e2ee lock poisoned");
        let map_key = (topic_id, sender_id);
        let prev = guard.incoming.get(&map_key).cloned();
        if let Some(existing) = &prev {
            if existing.key_id == key_id && existing.iteration >= iteration {
                // Aynı dönemde geriye sarmayı reddet (tekrar saldırısını ve atlanmış anahtar kaybını önler).
                return Ok(());
            }
        }
        guard.incoming.insert(
            map_key,
            SenderKeyState {
                key_id,
                chain_key,
                iteration,
                skipped: Vec::new(),
            },
        );
        if let Err(err) = self.persist_group_locked(&guard) {
            match prev {
                Some(old) => {
                    guard.incoming.insert(map_key, old);
                }
                None => {
                    guard.incoming.remove(&map_key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    /// Faz 5.2c: Grup mesajını yerel Sender Key simetrik zinciriyle şifreler ve zinciri ilerletir.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn encrypt_group(
        &self,
        topic_id: [u8; 32],
        inner: &InnerGroupPayload,
    ) -> Result<GroupEncryptedMessage, CoreError> {
        let mut guard = self.group_state.lock().expect("group e2ee lock poisoned");
        let prev = guard.outgoing.get(&topic_id).cloned();
        let mut working = match &prev {
            Some(existing) => existing.clone(),
            None => new_sender_key_state(0)?,
        };
        let iteration = working.iteration;
        let key_id = working.key_id;
        let next_iter = iteration
            .checked_add(1)
            .ok_or_else(|| CoreError::Crypto("sender key iteration overflow; rotate key".to_string()))?;
        let (msg_key, nonce, next_chain) =
            derive_sender_key_step(&working.chain_key, &topic_id, &self.my_id, key_id, iteration);
        let msg_key = Zeroizing::new(msg_key);
        let aad = group_aad(&topic_id, &self.my_id, key_id, iteration);
        let plaintext = Zeroizing::new(
            postcard::to_allocvec(inner)
                .map_err(|error| CoreError::Crypto(format!("group payload encode failed: {error}")))?,
        );
        let cipher = ChaCha20Poly1305::new_from_slice(msg_key.as_slice())
            .map_err(|_| CoreError::Crypto("group cipher init failed".to_string()))?;
        let ciphertext = cipher
            .encrypt(
                &Nonce::from(nonce),
                AeadPayload {
                    msg: plaintext.as_slice(),
                    aad: &aad,
                },
            )
            .map_err(|_| CoreError::Crypto("group encrypt failed".to_string()))?;
        working.chain_key.zeroize();
        working.chain_key = next_chain;
        working.iteration = next_iter;
        guard.outgoing.insert(topic_id, working);
        if let Err(err) = self.persist_group_locked(&guard) {
            match prev {
                Some(old) => {
                    guard.outgoing.insert(topic_id, old);
                }
                None => {
                    guard.outgoing.remove(&topic_id);
                }
            }
            return Err(err);
        }
        Ok(GroupEncryptedMessage {
            key_id,
            iteration,
            ciphertext,
        })
    }

    /// Faz 5.2c: Eşin gönderdiği `GroupEncryptedMessage` çerçevesini çözer (ileri gizlilik + sıra dışı destek).
    pub(crate) fn decrypt_group(
        &self,
        topic_id: [u8; 32],
        sender_id: [u8; 32],
        msg: &GroupEncryptedMessage,
    ) -> Result<InnerGroupPayload, GroupDecryptError> {
        let mut guard = self.group_state.lock().expect("group e2ee lock poisoned");
        let map_key = (topic_id, sender_id);
        let Some(existing) = guard.incoming.get(&map_key).cloned() else {
            return Err(GroupDecryptError::MissingSenderKey);
        };
        if existing.key_id != msg.key_id {
            return Err(GroupDecryptError::MissingSenderKey);
        }

        let mut working = existing.clone();
        let aad = group_aad(&topic_id, &sender_id, msg.key_id, msg.iteration);

        // 1. Önce sıra dışı gelen mesajlar için saklanan tek kullanımlık anahtarlara bak.
        if let Some(pos) = working.skipped.iter().position(|(it, _)| *it == msg.iteration) {
            let (_, raw_key) = working.skipped.remove(pos);
            let msg_key = Zeroizing::new(raw_key);
            let nonce = derive_sender_key_nonce(&msg_key, &topic_id, &sender_id, msg.key_id, msg.iteration);
            let inner = decrypt_group_aead(&msg_key, &nonce, &aad, &msg.ciphertext)
                .map_err(GroupDecryptError::Failed)?;
            guard.incoming.insert(map_key, working);
            if let Err(err) = self.persist_group_locked(&guard) {
                guard.incoming.insert(map_key, existing);
                return Err(GroupDecryptError::Failed(err));
            }
            return Ok(inner);
        }

        if msg.iteration < working.iteration {
            return Err(GroupDecryptError::Failed(CoreError::Crypto(
                "replayed or expired group message".to_string(),
            )));
        }

        let delta = (msg.iteration - working.iteration) as usize;
        if delta > MAX_SKIP {
            return Err(GroupDecryptError::Failed(CoreError::Crypto(
                "too many skipped group messages".to_string(),
            )));
        }

        // 2. Aradaki atlanan adımları ileri sar ve tek kullanımlık mesaj anahtarlarını sakla.
        while working.iteration < msg.iteration {
            let cur_iter = working.iteration;
            let (mk, _, next_chain) =
                derive_sender_key_step(&working.chain_key, &topic_id, &sender_id, working.key_id, cur_iter);
            if working.skipped.len() >= MAX_SKIP {
                working.skipped.remove(0);
            }
            working.skipped.push((cur_iter, mk));
            working.chain_key.zeroize();
            working.chain_key = next_chain;
            working.iteration = cur_iter + 1;
        }

        let (msg_key, nonce, next_chain) = derive_sender_key_step(
            &working.chain_key,
            &topic_id,
            &sender_id,
            working.key_id,
            msg.iteration,
        );
        let msg_key = Zeroizing::new(msg_key);
        let inner = decrypt_group_aead(&msg_key, &nonce, &aad, &msg.ciphertext)
            .map_err(GroupDecryptError::Failed)?;

        working.chain_key.zeroize();
        working.chain_key = next_chain;
        working.iteration = msg.iteration.saturating_add(1);
        guard.incoming.insert(map_key, working);
        if let Err(err) = self.persist_group_locked(&guard) {
            guard.incoming.insert(map_key, existing);
            return Err(GroupDecryptError::Failed(err));
        }
        Ok(inner)
    }

    /// Faz 5.2c: Belirli bir grup için yerel Sender Key dönemi ve bilinen eş anahtar sayısını döndürür.
    pub(crate) fn group_e2ee_info(&self, topic_id: [u8; 32]) -> GroupE2eeInfo {
        let guard = self.group_state.lock().expect("group e2ee lock poisoned");
        let key_id = guard.outgoing.get(&topic_id).map(|s| s.key_id).unwrap_or(0);
        let peer_keys_count = guard
            .incoming
            .keys()
            .filter(|(tid, _)| *tid == topic_id)
            .count() as u32;
        GroupE2eeInfo {
            key_id,
            peer_keys_count,
            protocol: "Sender Keys".to_string(),
        }
    }
}

/// 1184 baytlık FIPS 203 ML-KEM-768 açık anahtarını doğrular ve çözümler.
fn validate_mlkem768_ek(bytes: &[u8]) -> Result<EncapsulationKey<MlKem768>, CoreError> {
    let key_arr = Key::<EncapsulationKey<MlKem768>>::try_from(bytes)
        .map_err(|_| CoreError::Crypto("invalid ML-KEM-768 public key length".to_string()))?;
    EncapsulationKey::<MlKem768>::new(&key_arr)
        .map_err(|_| CoreError::Crypto("invalid ML-KEM-768 public key encoding".to_string()))
}

fn random_x25519_keypair() -> Result<(Zeroizing<[u8; 32]>, [u8; 32]), CoreError> {
    let mut sk = Zeroizing::new([0u8; 32]);
    getrandom::fill(sk.as_mut())
        .map_err(|error| CoreError::Crypto(format!("x25519 rng failed: {error}")))?;
    let pk = x25519_public_from_secret(&sk);
    Ok((sk, pk))
}

fn x25519_public_from_secret(sk_bytes: &[u8; 32]) -> [u8; 32] {
    let secret = X25519StaticSecret::from(*sk_bytes);
    X25519PublicKey::from(&secret).to_bytes()
}

fn x25519_dh(sk_bytes: &[u8; 32], pk_bytes: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let secret = X25519StaticSecret::from(*sk_bytes);
    let public = X25519PublicKey::from(*pk_bytes);
    Zeroizing::new(secret.diffie_hellman(&public).to_bytes())
}

/// `HybridSharedSecret = BLAKE3_KDF("lucide-pq-v1", dh1 || dh2 || mlkem_ss || sorted_ids)`
fn kdf_hybrid_root(
    dh1: &[u8; 32],
    dh2: &[u8; 32],
    mlkem_ss: &[u8; 32],
    id_a: &[u8; 32],
    id_b: &[u8; 32],
) -> Zeroizing<[u8; 32]> {
    let mut hasher = blake3::Hasher::new_derive_key(HYBRID_KDF_CONTEXT);
    hasher.update(dh1);
    hasher.update(dh2);
    hasher.update(mlkem_ss);
    if id_a <= id_b {
        hasher.update(id_a);
        hasher.update(id_b);
    } else {
        hasher.update(id_b);
        hasher.update(id_a);
    }
    Zeroizing::new(*hasher.finalize().as_bytes())
}

/// Double Ratchet Root Key KDF: `(root_key, dh_out) -> (next_root_key, next_chain_key)`.
fn kdf_rk(root_key: &[u8; 32], dh_out: &[u8; 32]) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
    let mut out = Zeroizing::new([0u8; 64]);
    let mut hasher = blake3::Hasher::new_keyed(root_key);
    hasher.update(b"lucide-dr-rk-v1");
    hasher.update(dh_out);
    hasher.finalize_xof().fill(&mut *out);
    let mut rk = Zeroizing::new([0u8; 32]);
    let mut ck = Zeroizing::new([0u8; 32]);
    rk.copy_from_slice(&out[..32]);
    ck.copy_from_slice(&out[32..]);
    (rk, ck)
}

/// Double Ratchet Chain Key KDF: `chain_key -> (next_chain_key, message_key)`.
fn kdf_ck(chain_key: &[u8; 32]) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
    let mut out = Zeroizing::new([0u8; 64]);
    let mut hasher = blake3::Hasher::new_keyed(chain_key);
    hasher.update(b"lucide-dr-ck-v1");
    hasher.finalize_xof().fill(&mut *out);
    let mut next_ck = Zeroizing::new([0u8; 32]);
    let mut mk = Zeroizing::new([0u8; 32]);
    next_ck.copy_from_slice(&out[..32]);
    mk.copy_from_slice(&out[32..]);
    (next_ck, mk)
}

fn build_associated_data(
    sender_id: &[u8; 32],
    recipient_id: &[u8; 32],
    dh_pub: &[u8; 32],
    prev_chain_len: u32,
    msg_num: u32,
) -> [u8; 104] {
    let mut ad = [0u8; 104];
    ad[0..32].copy_from_slice(sender_id);
    ad[32..64].copy_from_slice(recipient_id);
    ad[64..96].copy_from_slice(dh_pub);
    ad[96..100].copy_from_slice(&prev_chain_len.to_be_bytes());
    ad[100..104].copy_from_slice(&msg_num.to_be_bytes());
    ad
}

fn derive_message_nonce(message_key: &[u8; 32]) -> [u8; 12] {
    let hash = blake3::keyed_hash(message_key, b"lucide-dr-nonce-v1");
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&hash.as_bytes()[..12]);
    nonce
}

fn aead_encrypt(message_key: &[u8; 32], plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, CoreError> {
    let cipher = ChaCha20Poly1305::new_from_slice(message_key)
        .map_err(|_| CoreError::Crypto("cipher init failed".to_string()))?;
    let nonce = Nonce::from(derive_message_nonce(message_key));
    cipher
        .encrypt(&nonce, AeadPayload { msg: plaintext, aad })
        .map_err(|_| CoreError::Crypto("DM encryption failed".to_string()))
}

fn aead_decrypt(
    message_key: &[u8; 32],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let cipher = ChaCha20Poly1305::new_from_slice(message_key)
        .map_err(|_| CoreError::Crypto("cipher init failed".to_string()))?;
    let nonce = Nonce::from(derive_message_nonce(message_key));
    let plain = cipher
        .decrypt(&nonce, AeadPayload { msg: ciphertext, aad })
        .map_err(|_| CoreError::Crypto("DM authentication failed".to_string()))?;
    Ok(Zeroizing::new(plain))
}

/// İki eşin Ed25519 + X25519 + ML-KEM-768 açık anahtarlarından simetrik 60 haneli
/// (12 x 5 hane) SAS Güvenlik Numarası üretir.
fn compute_safety_number(
    id_a: &[u8; 32],
    x25519_a: &[u8; 32],
    mlkem_a: &[u8],
    id_b: &[u8; 32],
    x25519_b: &[u8; 32],
    mlkem_b: &[u8],
) -> String {
    let mut hasher = blake3::Hasher::new_derive_key(SAFETY_NUMBER_CONTEXT);
    if id_a <= id_b {
        hasher.update(id_a);
        hasher.update(x25519_a);
        hasher.update(mlkem_a);
        hasher.update(id_b);
        hasher.update(x25519_b);
        hasher.update(mlkem_b);
    } else {
        hasher.update(id_b);
        hasher.update(x25519_b);
        hasher.update(mlkem_b);
        hasher.update(id_a);
        hasher.update(x25519_a);
        hasher.update(mlkem_a);
    }
    let mut bytes = [0u8; 60];
    hasher.finalize_xof().fill(&mut bytes);
    let mut groups = Vec::with_capacity(12);
    for chunk in bytes.as_chunks::<5>().0 {
        let value = ((chunk[0] as u64) << 32)
            | ((chunk[1] as u64) << 24)
            | ((chunk[2] as u64) << 16)
            | ((chunk[3] as u64) << 8)
            | (chunk[4] as u64);
        groups.push(format!("{:05}", value % 100_000));
    }
    format!(
        "{} {} {} {}\n{} {} {} {}\n{} {} {} {}",
        groups[0],
        groups[1],
        groups[2],
        groups[3],
        groups[4],
        groups[5],
        groups[6],
        groups[7],
        groups[8],
        groups[9],
        groups[10],
        groups[11],
    )
}

fn encrypt_state_bytes(db_key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut nonce_bytes = [0u8; STATE_NONCE_LEN];
    getrandom::fill(&mut nonce_bytes)
        .map_err(|error| CoreError::Crypto(format!("state nonce rng failed: {error}")))?;
    let cipher = ChaCha20Poly1305::new_from_slice(db_key)
        .map_err(|_| CoreError::Crypto("state cipher init failed".to_string()))?;
    let ct = cipher
        .encrypt(&Nonce::from(nonce_bytes), plaintext)
        .map_err(|_| CoreError::Crypto("state encryption failed".to_string()))?;
    let mut out = Vec::with_capacity(STATE_NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn handshake_init_id(peer_id: &[u8; 32], init: &PqHandshakeInit) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(INIT_ID_KDF_CONTEXT);
    hasher.update(peer_id);
    hasher.update(&init.sender_x25519_id_pk);
    hasher.update(&init.eph_x25519_pk);
    hasher.update(&init.mlkem768_ct);
    *hasher.finalize().as_bytes()
}

fn save_encrypted_blob<T: Serialize>(
    path: &Path,
    db_key: &[u8; 32],
    value: &T,
) -> Result<(), CoreError> {
    let raw = Zeroizing::new(
        postcard::to_allocvec(value)
            .map_err(|error| CoreError::Crypto(format!("state encode failed: {error}")))?,
    );
    let sealed = encrypt_state_bytes(db_key, raw.as_slice())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| CoreError::Crypto(format!("state dir create failed: {error}")))?;
    }
    let tmp = path.with_extension("enc.tmp");
    let mut file = fs::File::create(&tmp)
        .map_err(|error| CoreError::Crypto(format!("state temp create failed: {error}")))?;
    file.write_all(&sealed)
        .map_err(|error| CoreError::Crypto(format!("state write failed: {error}")))?;
    file.sync_all()
        .map_err(|error| CoreError::Crypto(format!("state fsync failed: {error}")))?;
    drop(file);
    fs::rename(&tmp, path)
        .map_err(|error| CoreError::Crypto(format!("state rename failed: {error}")))?;
    Ok(())
}

fn load_e2ee_state(path: &Path, db_key: &[u8; 32]) -> Result<PersistedE2eeState, CoreError> {
    if let Ok(state) = load_encrypted_blob::<PersistedE2eeState>(path, db_key) {
        return Ok(state);
    }
    let v1: PersistedE2eeStateV1 = load_encrypted_blob(path, db_key)?;
    Ok(PersistedE2eeState {
        sessions: v1.sessions,
        peer_bundles: v1.peer_bundles,
        consumed_inits: Vec::new(),
    })
}

fn load_encrypted_blob<T: serde::de::DeserializeOwned>(
    path: &Path,
    db_key: &[u8; 32],
) -> Result<T, CoreError> {
    let raw = fs::read(path).map_err(|error| CoreError::Crypto(error.to_string()))?;
    if raw.len() < STATE_NONCE_LEN + STATE_TAG_LEN {
        return Err(CoreError::Crypto("e2ee state too short".to_string()));
    }
    let (nonce_slice, ct) = raw.split_at(STATE_NONCE_LEN);
    let mut nonce_arr = [0u8; STATE_NONCE_LEN];
    nonce_arr.copy_from_slice(nonce_slice);
    let cipher = ChaCha20Poly1305::new_from_slice(db_key)
        .map_err(|_| CoreError::Crypto("state cipher init failed".to_string()))?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(&Nonce::from(nonce_arr), ct)
            .map_err(|_| CoreError::Crypto("e2ee state decrypt failed".to_string()))?,
    );
    postcard::from_bytes(plain.as_slice())
        .map_err(|error| CoreError::Crypto(format!("e2ee state decode failed: {error}")))
}

fn new_sender_key_state(exclude_key_id: u32) -> Result<SenderKeyState, CoreError> {
    let mut chain_key = [0u8; 32];
    getrandom::fill(&mut chain_key)
        .map_err(|error| CoreError::Crypto(format!("sender key rng failed: {error}")))?;
    let mut id_bytes = [0u8; 4];
    let mut key_id = 0u32;
    for _ in 0..8 {
        getrandom::fill(&mut id_bytes)
            .map_err(|error| CoreError::Crypto(format!("sender key id rng failed: {error}")))?;
        let candidate = u32::from_le_bytes(id_bytes);
        if candidate != 0 && candidate != exclude_key_id {
            key_id = candidate;
            break;
        }
    }
    if key_id == 0 {
        key_id = exclude_key_id.wrapping_add(1).max(1);
    }
    Ok(SenderKeyState {
        key_id,
        chain_key,
        iteration: 0,
        skipped: Vec::new(),
    })
}

fn derive_sender_key_step(
    chain_key: &[u8; 32],
    topic_id: &[u8; 32],
    sender_id: &[u8; 32],
    key_id: u32,
    iteration: u32,
) -> ([u8; 32], [u8; 12], [u8; 32]) {
    let mut ikm = [0u8; 104];
    ikm[0..32].copy_from_slice(chain_key);
    ikm[32..64].copy_from_slice(topic_id);
    ikm[64..96].copy_from_slice(sender_id);
    ikm[96..100].copy_from_slice(&key_id.to_le_bytes());
    ikm[100..104].copy_from_slice(&iteration.to_le_bytes());

    let msg_key = blake3::derive_key("lucide-sk-msg-v1", &ikm);
    let next_chain = blake3::derive_key("lucide-sk-chain-v1", &ikm);
    let nonce = derive_sender_key_nonce(&msg_key, topic_id, sender_id, key_id, iteration);
    ikm.zeroize();
    (msg_key, nonce, next_chain)
}

fn derive_sender_key_nonce(
    msg_key: &[u8; 32],
    topic_id: &[u8; 32],
    sender_id: &[u8; 32],
    key_id: u32,
    iteration: u32,
) -> [u8; 12] {
    let mut ikm = [0u8; 104];
    ikm[0..32].copy_from_slice(msg_key);
    ikm[32..64].copy_from_slice(topic_id);
    ikm[64..96].copy_from_slice(sender_id);
    ikm[96..100].copy_from_slice(&key_id.to_le_bytes());
    ikm[100..104].copy_from_slice(&iteration.to_le_bytes());
    let full = blake3::derive_key("lucide-sk-nonce-v1", &ikm);
    ikm.zeroize();
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&full[..12]);
    nonce
}

fn group_aad(topic_id: &[u8; 32], sender_id: &[u8; 32], key_id: u32, iteration: u32) -> [u8; 72] {
    let mut aad = [0u8; 72];
    aad[0..32].copy_from_slice(topic_id);
    aad[32..64].copy_from_slice(sender_id);
    aad[64..68].copy_from_slice(&key_id.to_le_bytes());
    aad[68..72].copy_from_slice(&iteration.to_le_bytes());
    aad
}

fn decrypt_group_aead(
    msg_key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<InnerGroupPayload, CoreError> {
    let cipher = ChaCha20Poly1305::new_from_slice(msg_key)
        .map_err(|_| CoreError::Crypto("group cipher init failed".to_string()))?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                &Nonce::from(*nonce),
                AeadPayload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| CoreError::Crypto("group decrypt authentication failed".to_string()))?,
    );
    postcard::from_bytes(plain.as_slice())
        .map_err(|error| CoreError::Crypto(format!("group payload decode failed: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{derive_identity_material, generate_mnemonic, hex_decode};

    fn test_manager(dir: Option<&str>) -> (E2eeManager, [u8; 32], String) {
        let mnemonic = generate_mnemonic();
        let mat = derive_identity_material(&mnemonic).expect("valid mnemonic");
        let id = hex_decode::<32>(&mat.account_id).expect("32-byte id");
        let mgr = E2eeManager::new(dir, &mat).expect("e2ee manager");
        (mgr, id, mnemonic)
    }

    #[test]
    fn pq_hybrid_double_ratchet_roundtrip_and_ping_pong() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, bob_id, _) = test_manager(None);

        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("alice init");

        // Alice -> Bob (2 messages before Bob replies)
        let m1 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "Merhaba PQ-Hibrit!".to_string(),
                    reply_to: None,
                    sender_name: Some("alice".to_string()),
                },
            )
            .expect("encrypt m1");
        assert!(m1.init.is_some());

        let m2 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "İkinci mesaj".to_string(),
                    reply_to: None,
                    sender_name: Some("alice".to_string()),
                },
            )
            .expect("encrypt m2");

        match bob.decrypt_dm(&alice_id, &m1).expect("bob decrypt m1") {
            InnerDmPayload::Text { body, sender_name, .. } => {
                assert_eq!(body, "Merhaba PQ-Hibrit!");
                assert_eq!(sender_name.as_deref(), Some("alice"));
            }
            _ => panic!("expected text"),
        }
        match bob.decrypt_dm(&alice_id, &m2).expect("bob decrypt m2") {
            InnerDmPayload::Text { body, .. } => assert_eq!(body, "İkinci mesaj"),
            _ => panic!("expected text"),
        }

        // Bob -> Alice (triggers DH Ratchet!)
        let r1 = bob
            .encrypt_dm(
                &alice_id,
                &InnerDmPayload::Text {
                    body: "Yanıt geldi!".to_string(),
                    reply_to: None,
                    sender_name: Some("bob".to_string()),
                },
            )
            .expect("bob encrypt r1");
        assert!(r1.init.is_none());

        match alice.decrypt_dm(&bob_id, &r1).expect("alice decrypt r1") {
            InnerDmPayload::Text { body, .. } => assert_eq!(body, "Yanıt geldi!"),
            _ => panic!("expected text"),
        }

        // Alice -> Bob after ratchet step: DH key must have rotated & init cleared.
        let m3 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "Ratchet sonrası mesaj".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("alice encrypt m3");
        assert!(m3.init.is_none());
        assert_ne!(m3.dh_pub, m1.dh_pub);

        match bob.decrypt_dm(&alice_id, &m3).expect("bob decrypt m3") {
            InnerDmPayload::Text { body, .. } => assert_eq!(body, "Ratchet sonrası mesaj"),
            _ => panic!("expected text"),
        }
    }

    #[test]
    fn out_of_order_messages_decrypt_via_skipped_keys() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, bob_id, _) = test_manager(None);

        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("init");

        let e0 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "msg-0".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("e0");
        let e1 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "msg-1".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("e1");
        let e2 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "msg-2".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("e2");

        // Receive out-of-order: e2 -> e0 -> e1
        for (enc, expected) in [(&e2, "msg-2"), (&e0, "msg-0"), (&e1, "msg-1")] {
            match bob.decrypt_dm(&alice_id, enc).expect("decrypt") {
                InnerDmPayload::Text { body, .. } => assert_eq!(body, expected),
                _ => panic!("expected text"),
            }
        }
    }

    #[test]
    fn tampered_ciphertext_or_header_is_rejected() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, bob_id, _) = test_manager(None);
        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("init");

        let enc = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "gizli".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("enc");

        let mut bad_ct = enc.clone();
        bad_ct.ciphertext[0] ^= 0xFF;
        assert!(matches!(
            bob.decrypt_dm(&alice_id, &bad_ct),
            Err(CoreError::Crypto(_))
        ));

        let mut bad_num = enc.clone();
        bad_num.msg_num = 99;
        assert!(matches!(
            bob.decrypt_dm(&alice_id, &bad_num),
            Err(CoreError::Crypto(_))
        ));
    }

    #[test]
    fn safety_number_is_symmetric_and_detects_mitm() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, bob_id, _) = test_manager(None);

        alice
            .store_peer_bundle(bob_id, bob.local_bundle())
            .expect("store bob");
        bob.store_peer_bundle(alice_id, alice.local_bundle())
            .expect("store alice");

        let sn_a = alice.safety_number_cached(&bob_id).expect("sn a");
        let sn_b = bob.safety_number_cached(&alice_id).expect("sn b");
        assert_eq!(sn_a, sn_b);
        let digits: String = sn_a.chars().filter(|c| c.is_ascii_digit()).collect();
        assert_eq!(digits.len(), 60);

        // MITM: Eve replaces Bob's ML-KEM key with Eve's key -> Safety Number MUST change.
        let (eve, _, _) = test_manager(None);
        let mitm_sn = compute_safety_number(
            &alice_id,
            &alice.my_x25519_pk,
            &alice.my_mlkem_ek,
            &bob_id,
            &bob.my_x25519_pk,
            &eve.my_mlkem_ek,
        );
        assert_ne!(sn_a, mitm_sn);
    }

    #[test]
    fn encrypted_session_state_persists_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "lucide_e2ee_test_{}",
            uuid::Uuid::now_v7()
        ));
        let dir_str = dir.to_string_lossy().to_string();

        let (alice, alice_id, alice_mnemonic) = test_manager(Some(&dir_str));
        let (bob, bob_id, bob_mnemonic) = test_manager(Some(&dir_str));

        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("init");
        let m1 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "ilk oturum".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("m1");
        let _ = bob.decrypt_dm(&alice_id, &m1).expect("bob decrypt m1");

        // Reload both managers from encrypted disk state using same mnemonics.
        let alice_mat = derive_identity_material(&alice_mnemonic).expect("mat");
        let bob_mat = derive_identity_material(&bob_mnemonic).expect("mat");
        let alice2 = E2eeManager::new(Some(&dir_str), &alice_mat).expect("reload alice");
        let bob2 = E2eeManager::new(Some(&dir_str), &bob_mat).expect("reload bob");

        assert!(alice2.has_session(&bob_id));
        assert!(bob2.has_session(&alice_id));
        assert_eq!(
            alice2.safety_number_cached(&bob_id),
            bob2.safety_number_cached(&alice_id)
        );

        let r1 = bob2
            .encrypt_dm(
                &alice_id,
                &InnerDmPayload::Text {
                    body: "yeniden başlatma sonrası yanıt".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("bob2 reply");
        match alice2.decrypt_dm(&bob_id, &r1).expect("alice2 decrypt") {
            InnerDmPayload::Text { body, .. } => {
                assert_eq!(body, "yeniden başlatma sonrası yanıt");
            }
            _ => panic!("expected text"),
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sender_keys_roundtrip_out_of_order_and_replay_rejection() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, _, _) = test_manager(None);
        let topic_id = [0x42u8; 32];

        let snap = alice
            .get_or_create_sender_key(topic_id)
            .expect("alice sender key");
        bob.store_peer_sender_key(topic_id, alice_id, snap.key_id, snap.chain_key, snap.iteration)
            .expect("bob stores sender key");

        let c0 = alice
            .encrypt_group(
                topic_id,
                &InnerGroupPayload::Text {
                    body: "mesaj-0".to_string(),
                    reply_to: None,
                    sender_name: Some("Alice".to_string()),
                },
            )
            .expect("enc 0");
        let c1 = alice
            .encrypt_group(
                topic_id,
                &InnerGroupPayload::Text {
                    body: "mesaj-1".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("enc 1");
        let c2 = alice
            .encrypt_group(
                topic_id,
                &InnerGroupPayload::Text {
                    body: "mesaj-2".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("enc 2");

        // Sıra dışı teslimat: önce 2, sonra 0, sonra 1
        match bob.decrypt_group(topic_id, alice_id, &c2).expect("dec 2") {
            InnerGroupPayload::Text { body, .. } => assert_eq!(body, "mesaj-2"),
            other => panic!("unexpected group payload: {other:?}"),
        }
        match bob.decrypt_group(topic_id, alice_id, &c0).expect("dec 0") {
            InnerGroupPayload::Text { body, sender_name, .. } => {
                assert_eq!(body, "mesaj-0");
                assert_eq!(sender_name.as_deref(), Some("Alice"));
            }
            other => panic!("unexpected group payload: {other:?}"),
        }
        match bob.decrypt_group(topic_id, alice_id, &c1).expect("dec 1") {
            InnerGroupPayload::Text { body, .. } => assert_eq!(body, "mesaj-1"),
            other => panic!("unexpected group payload: {other:?}"),
        }

        // Aynı mesaj tekrar gelirse reddedilmeli (replay koruması)
        assert!(matches!(
            bob.decrypt_group(topic_id, alice_id, &c1),
            Err(GroupDecryptError::Failed(_))
        ));
    }

    #[test]
    fn sender_keys_rotation_requires_new_key_and_recovers() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, _, _) = test_manager(None);
        let topic_id = [0x99u8; 32];

        let snap1 = alice.get_or_create_sender_key(topic_id).expect("snap1");
        bob.store_peer_sender_key(topic_id, alice_id, snap1.key_id, snap1.chain_key, snap1.iteration)
            .expect("store 1");

        let snap2 = alice.rotate_sender_key(topic_id).expect("rotate");
        assert_ne!(snap1.key_id, snap2.key_id);

        let after_rotate = alice
            .encrypt_group(
                topic_id,
                &InnerGroupPayload::Text {
                    body: "yeni-donem".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("enc after rotate");

        // Bob eski dönemde kaldığı için MissingSenderKey döner (tamponlanır + yeni anahtar istenir)
        assert!(matches!(
            bob.decrypt_group(topic_id, alice_id, &after_rotate),
            Err(GroupDecryptError::MissingSenderKey)
        ));

        // Yeni anahtar ulaşınca çözülür
        bob.store_peer_sender_key(topic_id, alice_id, snap2.key_id, snap2.chain_key, snap2.iteration)
            .expect("store 2");
        match bob.decrypt_group(topic_id, alice_id, &after_rotate).expect("dec after rotate") {
            InnerGroupPayload::Text { body, .. } => assert_eq!(body, "yeni-donem"),
            other => panic!("unexpected group payload: {other:?}"),
        }
    }

    #[test]
    fn sender_keys_persist_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "lucide_group_e2ee_test_{}",
            uuid::Uuid::now_v7()
        ));
        let dir_str = dir.to_string_lossy().to_string();
        let mnemonic = generate_mnemonic();
        let mat = derive_identity_material(&mnemonic).expect("mat");
        let topic_id = [0x7Au8; 32];

        let mgr1 = E2eeManager::new(Some(&dir_str), &mat).expect("mgr1");
        let snap1 = mgr1.get_or_create_sender_key(topic_id).expect("key1");
        let _ = mgr1
            .encrypt_group(
                topic_id,
                &InnerGroupPayload::Text {
                    body: "ilk".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("enc1");
        drop(mgr1);

        let mgr2 = E2eeManager::new(Some(&dir_str), &mat).expect("mgr2");
        let snap2 = mgr2.get_or_create_sender_key(topic_id).expect("key2");
        assert_eq!(snap1.key_id, snap2.key_id);
        assert_eq!(snap2.iteration, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn replayed_pq_handshake_init_is_rejected_and_does_not_rollback_session() {
        let (alice, alice_id, _) = test_manager(None);
        let (bob, bob_id, _) = test_manager(None);

        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("init");
        let m1 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "m1".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("m1");
        assert!(m1.init.is_some());
        let _ = bob.decrypt_dm(&alice_id, &m1).expect("bob decrypt m1");

        let r1 = bob
            .encrypt_dm(
                &alice_id,
                &InnerDmPayload::Text {
                    body: "r1".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("r1");
        let _ = alice.decrypt_dm(&bob_id, &r1).expect("alice decrypt r1");

        let m2 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "m2".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("m2");
        assert!(m2.init.is_none());
        let _ = bob.decrypt_dm(&alice_id, &m2).expect("bob decrypt m2");

        // Eski el sıkışma zarfı (m1) tekrar verilirse reddedilmeli ve oturumu geri sarmamalı.
        assert!(matches!(
            bob.decrypt_dm(&alice_id, &m1),
            Err(CoreError::Crypto(_))
        ));

        // Canlı oturum bozulmadan devam etmeli.
        let m3 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "m3".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("m3");
        match bob.decrypt_dm(&alice_id, &m3).expect("bob decrypt m3") {
            InnerDmPayload::Text { body, .. } => assert_eq!(body, "m3"),
            _ => panic!("expected text"),
        }
    }

    #[test]
    fn replayed_pq_handshake_init_remains_blocked_after_restart() {
        let dir = std::env::temp_dir().join(format!(
            "lucide_e2ee_replay_test_{}",
            uuid::Uuid::now_v7()
        ));
        let dir_str = dir.to_string_lossy().to_string();

        let (alice, alice_id, _) = test_manager(Some(&dir_str));
        let (bob, bob_id, bob_mnemonic) = test_manager(Some(&dir_str));

        alice
            .ensure_outbound_session(bob_id, bob.local_bundle())
            .expect("init");
        let m1 = alice
            .encrypt_dm(
                &bob_id,
                &InnerDmPayload::Text {
                    body: "ilk-zarf".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("m1");
        let _ = bob.decrypt_dm(&alice_id, &m1).expect("bob decrypt m1");
        drop(bob);

        let bob_mat = derive_identity_material(&bob_mnemonic).expect("bob mat");
        let bob2 = E2eeManager::new(Some(&dir_str), &bob_mat).expect("reload bob");
        assert!(matches!(
            bob2.decrypt_dm(&alice_id, &m1),
            Err(CoreError::Crypto(_))
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
