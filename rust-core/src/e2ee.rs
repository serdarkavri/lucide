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

use std::collections::HashMap;
use std::fs;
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
            return Ok(());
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

/// Disk üzerinde `db_key` ile şifrelenip saklanan E2EE oturum ve eş anahtar deposu.
#[derive(Default, Serialize, Deserialize)]
struct PersistedE2eeState {
    sessions: HashMap<[u8; 32], RatchetSession>,
    peer_bundles: HashMap<[u8; 32], PreKeyBundle>,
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

        let initial_state = match &state_path {
            Some(path) => load_encrypted_state(path, &identity.db_key).unwrap_or_default(),
            None => PersistedE2eeState::default(),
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

    /// Eşin doğrulanmış PQ PreKey paketini önbelleğe alır ve şifreli diske kaydeder.
    pub(crate) fn store_peer_bundle(
        &self,
        peer_id: [u8; 32],
        bundle: PreKeyBundle,
    ) -> Result<(), CoreError> {
        validate_mlkem768_ek(&bundle.mlkem768_ek)?;
        let mut guard = self.state.lock().expect("e2ee lock poisoned");
        guard.peer_bundles.insert(peer_id, bundle);
        self.persist_locked(&guard);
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
        guard.peer_bundles.insert(peer_id, bundle.clone());
        if guard.sessions.contains_key(&peer_id) {
            self.persist_locked(&guard);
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
        self.persist_locked(&guard);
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
        let session = guard
            .sessions
            .get_mut(peer_id)
            .ok_or_else(|| CoreError::Crypto("no active E2EE session for peer".to_string()))?;
        let encrypted = session.encrypt(&self.my_id, peer_id, plain.as_slice())?;
        self.persist_locked(&guard);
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
        if let Some(existing) = guard.sessions.get(peer_id) {
            let mut candidate = existing.clone();
            if let Ok(plain) = candidate.decrypt(peer_id, &self.my_id, msg) {
                if let Ok(decoded) = postcard::from_bytes::<InnerDmPayload>(plain.as_slice()) {
                    guard.sessions.insert(*peer_id, candidate);
                    self.persist_locked(&guard);
                    return Ok(decoded);
                }
            }
        }

        // Mevcut oturum yoksa veya eş yeni PQ-Hibrit el sıkışma başlattıysa yanıtlayıcı oturumu kur.
        let init = msg.init.as_ref().ok_or_else(|| {
            CoreError::Crypto("E2EE session missing and no PQ handshake init attached".to_string())
        })?;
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

        guard.peer_bundles.insert(
            *peer_id,
            PreKeyBundle {
                x25519_pk: init.sender_x25519_id_pk,
                mlkem768_ek: init.sender_mlkem768_ek.clone(),
            },
        );
        // Eş zamanlı başlatma durumunda deterministik kural:
        // - Mevcut oturum yoksa veya daha önce yanıt almışsa (eş cihazını sıfırlayıp yeni PQ oturumu
        //   başlatmıştır) yeni yanıtlayıcı oturumunu benimse.
        // - Her iki taraf aynı anda başlattıysa (`!cur.has_received_reply`) yalnızca `peer_id < my_id`
        //   ise karşı tarafın oturumunu benimse; böylece iki cihaz her zaman aynı oturumda birleşir.
        let adopt = match guard.sessions.get(peer_id) {
            None => true,
            Some(cur) => cur.has_received_reply || peer_id < &self.my_id,
        };
        if adopt {
            guard.sessions.insert(*peer_id, responder);
        }
        self.persist_locked(&guard);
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

    /// Şifreli E2EE durumunu atomik olarak diske yazar (temp + rename).
    fn persist_locked(&self, state: &PersistedE2eeState) {
        let Some(path) = &self.state_path else {
            return;
        };
        let Ok(raw) = postcard::to_allocvec(state) else {
            return;
        };
        let raw = Zeroizing::new(raw);
        let Ok(sealed) = encrypt_state_bytes(&self.db_key, raw.as_slice()) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("enc.tmp");
        if fs::write(&tmp, &sealed).is_ok() {
            let _ = fs::rename(&tmp, path);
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
    for chunk in bytes.chunks_exact(5) {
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

fn load_encrypted_state(path: &Path, db_key: &[u8; 32]) -> Result<PersistedE2eeState, CoreError> {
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
}
