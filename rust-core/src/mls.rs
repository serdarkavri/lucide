//! Faz 13: IETF RFC 9420 MLS (`openmls 0.10`) grup E2EE motoru.
//!
//! - **Şifre takımı:** `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519` (saf Rust, C/OpenSSL yok).
//! - **Kimlik bağlama:** Her üyenin MLS `BasicCredential` kimliği ve Ed25519 yaprak imza
//!   anahtarı doğrudan BIP-39'dan türetilen 32 baytlık Lucide `Account ID` (`EndpointId`) ile
//!   birebir eşlenir; `KeyPackage` ve gelen `PrivateMessage` kimlikleri dış `EnvelopeV1`
//!   imzasıyla çapraz doğrulanır.
//! - **Merkeziyetsiz P2P akışı:** `use_ratchet_tree_extension(true)` sayesinde merkezi
//!   teslimat sunucusu olmadan tek bir `Welcome` paketi (1-1 PQ-Hibrit DM üzerinden) ile
//!   yeni üye gruba katılır; `Commit` ve `ApplicationMessage` çerçeveleri `/lucide/gossip/1`
//!   üzerinden `PrivateMessage` olarak yayınlanır.
//! - **Post-Compromise Security (PCS) & Forward Secrecy:** `self_update_group` TreeKEM
//!   yaprak anahtarlarını yeniler ve yeni epoch'a geçer; `remove_member` çıkarılan üyenin
//!   sonraki epoch mesajlarını çözmesini kriptografik olarak engeller.
//! - **Şifreli atomik kalıcılık:** Tüm `MemoryStorage` anahtar/epoch deposu ve aktif grup
//!   listesi `db_key` (`ChaCha20-Poly1305`, rastgele 12 B nonce) ile şifrelenip
//!   `temp -> write_all -> sync_all -> rename` sırasıyla `mls_state_<scope>.enc` dosyasına yazılır.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use openmls::prelude::tls_codec::{Deserialize as TlsDeserialize, Serialize as TlsSerialize};
use openmls::prelude::*;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::e2ee::{GroupE2eeInfo, InnerGroupPayload};
use crate::ffi::CoreError;
use crate::identity::IdentityMaterial;

/// Lucide'in kullandığı RFC 9420 MLS şifre takımı (X25519 + ChaCha20-Poly1305 + SHA-256 + Ed25519).
pub(crate) const LUCIDE_MLS_CIPHERSUITE: Ciphersuite =
    Ciphersuite::MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519;

/// Şifreli MLS durum dosyası sürümü.
const MLS_STORE_VERSION: u8 = 1;
/// Ağ gecikmelerinde önceki epoch'tan geç gelen mesajları çözebilmek için saklanan geçmiş epoch sayısı.
const MLS_MAX_PAST_EPOCHS: usize = 4;
/// Sıra dışı teslim edilen uygulama mesajları için ileri pencere.
const MLS_OUT_OF_ORDER_TOLERANCE: u32 = 16;

/// `mls_state_<scope>.enc` dosyasına `db_key` ile şifrelenerek yazılan anlık görüntü.
#[derive(Serialize, Deserialize)]
struct PersistedMlsState {
    version: u8,
    storage_entries: Vec<(Vec<u8>, Vec<u8>)>,
    group_topics: Vec<[u8; 32]>,
}

/// Bir üye ekleme (`add_members`) çıktısı: mevcut üyelere yayınlanacak Commit'ler +
/// yeni üyeye 1-1 PQ-Hibrit DM ile iletilecek `Welcome`.
pub(crate) struct MlsAddMemberOutput {
    /// Mevcut grup üyelerine `/lucide/gossip/1` üzerinden yayınlanacak Commit çerçeveleri
    /// (üye yeniden katılıyorsa önce eski yaprağı kaldıran Commit, ardından Add Commit'i).
    pub(crate) commits: Vec<Vec<u8>>,
    /// Yeni üyeye 1-1 PQ-Hibrit DM ile gönderilecek TLS-serileştirilmiş `Welcome` mesajı.
    pub(crate) welcome: Vec<u8>,
    /// Güncel MLS epoch numarası.
    #[allow(dead_code)]
    pub(crate) epoch: u64,
}

/// Gelen bir MLS mesajı işlendiğinde ortaya çıkan sonuç.
pub(crate) enum MlsIncomingOutcome {
    /// Uygulama mesajı çözüldü ve gönderici kimliği doğrulandı.
    Application(InnerGroupPayload),
    /// Grup commit'i birleştirildi ve yeni epoch'a geçildi.
    EpochAdvanced {
        #[allow(dead_code)]
        epoch: u64,
    },
    /// Tekil öneri (Proposal) saklandı.
    ProposalStored,
}

/// Gelen MLS mesajı işleme hatası (tamponlama vs. kalıcı red ayrımı için).
#[derive(Debug)]
pub(crate) enum MlsProcessError {
    /// Cihaz henüz bu MLS grubuna katılmadı (`Welcome` bekleniyor).
    NotInGroup,
    /// Mesaj/Commit farklı (genellikle bir sonraki) epoch'tan erken ulaştı; tamponla.
    WrongEpoch,
    /// Geçersiz imza, kimlik uyuşmazlığı, tekrar veya bozuk çerçeve.
    #[allow(dead_code)]
    Failed(CoreError),
}

struct MlsInner {
    provider: OpenMlsRustCrypto,
    groups: HashMap<[u8; 32], MlsGroup>,
}

/// İş parçacığı güvenli (`Send + Sync`) OpenMLS yöneticisi.
pub(crate) struct MlsManager {
    own_id: [u8; 32],
    credential_with_key: CredentialWithKey,
    signer: SignatureKeyPair,
    db_key: Zeroizing<[u8; 32]>,
    state_path: Option<PathBuf>,
    inner: Mutex<MlsInner>,
}

impl MlsManager {
    /// BIP-39 kimliğinden deterministik Ed25519 MLS kimliği kurar ve varsa
    /// `mls_state_<scope>.enc` şifreli deposunu diskten geri yükler.
    pub(crate) fn new(
        data_dir: Option<&str>,
        identity: &IdentityMaterial,
    ) -> Result<Self, CoreError> {
        let own_id = ed25519_dalek::SigningKey::from_bytes(&identity.signing_seed)
            .verifying_key()
            .to_bytes();
        let credential = BasicCredential::new(own_id.to_vec());
        let signer = SignatureKeyPair::from_raw(
            SignatureScheme::ED25519,
            identity.signing_seed.to_vec(),
            own_id.to_vec(),
        );
        let credential_with_key = CredentialWithKey {
            credential: credential.into(),
            signature_key: signer.public().into(),
        };

        let scope: String = identity.account_id.chars().take(16).collect();
        let state_path = data_dir
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| PathBuf::from(dir).join(format!("mls_state_{scope}.enc")));

        let provider = OpenMlsRustCrypto::default();
        let mut groups = HashMap::new();

        if let Some(ref path) = state_path {
            if let Some(persisted) = load_encrypted_mls_state(path, &identity.db_key)? {
                {
                    let mut values = provider
                        .storage()
                        .values
                        .write()
                        .expect("openmls storage lock poisoned");
                    for (k, v) in persisted.storage_entries {
                        values.insert(k, v);
                    }
                }
                for topic_id in persisted.group_topics {
                    let group_id = GroupId::from_slice(&topic_id);
                    if let Ok(Some(group)) = MlsGroup::load(provider.storage(), &group_id) {
                        groups.insert(topic_id, group);
                    }
                }
            }
        }

        // İmza anahtarını depoda hazır bulundur.
        signer
            .store(provider.storage())
            .map_err(|error| CoreError::Crypto(format!("mls signer store failed: {error}")))?;

        Ok(Self {
            own_id,
            credential_with_key,
            signer,
            db_key: identity.db_key.clone(),
            state_path,
            inner: Mutex::new(MlsInner { provider, groups }),
        })
    }

    fn create_config() -> MlsGroupCreateConfig {
        MlsGroupCreateConfig::builder()
            .ciphersuite(LUCIDE_MLS_CIPHERSUITE)
            .use_ratchet_tree_extension(true)
            .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .max_past_epochs(MLS_MAX_PAST_EPOCHS)
            .sender_ratchet_configuration(SenderRatchetConfiguration::new(
                MLS_OUT_OF_ORDER_TOLERANCE,
                1000,
            ))
            .build()
    }

    fn join_config() -> MlsGroupJoinConfig {
        MlsGroupJoinConfig::builder()
            .wire_format_policy(PURE_CIPHERTEXT_WIRE_FORMAT_POLICY)
            .max_past_epochs(MLS_MAX_PAST_EPOCHS)
            .sender_ratchet_configuration(SenderRatchetConfiguration::new(
                MLS_OUT_OF_ORDER_TOLERANCE,
                1000,
            ))
            .use_ratchet_tree_extension(true)
            .build()
    }

    /// Bu cihazın `topic_id` MLS grubunda aktif üye olup olmadığını döndürür.
    pub(crate) fn has_group(&self, topic_id: [u8; 32]) -> bool {
        self.inner
            .lock()
            .expect("mls lock poisoned")
            .groups
            .contains_key(&topic_id)
    }

    /// Yeni bir MLS grubu oluşturur (`GroupId == topic_id`, idempotent).
    pub(crate) fn create_group(&self, topic_id: [u8; 32]) -> Result<(), CoreError> {
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        if guard.groups.contains_key(&topic_id) {
            return Ok(());
        }
        let group_id = GroupId::from_slice(&topic_id);
        let group = MlsGroup::new_with_group_id(
            &guard.provider,
            &self.signer,
            &Self::create_config(),
            group_id,
            self.credential_with_key.clone(),
        )
        .map_err(|error| CoreError::Crypto(format!("mls group create failed: {error}")))?;
        guard.groups.insert(topic_id, group);
        self.persist_locked(&guard)
    }

    /// Tek kullanımlık taze bir MLS `KeyPackage` üretir ve TLS baytlarını döndürür.
    /// İlgili özel HPKE init anahtarı `MemoryStorage` + şifreli disk deposuna kaydedilir.
    pub(crate) fn generate_key_package(&self) -> Result<Vec<u8>, CoreError> {
        let guard = self.inner.lock().expect("mls lock poisoned");
        let bundle = KeyPackage::builder()
            .build(
                LUCIDE_MLS_CIPHERSUITE,
                &guard.provider,
                &self.signer,
                self.credential_with_key.clone(),
            )
            .map_err(|error| CoreError::Crypto(format!("mls key package build failed: {error}")))?;
        let bytes = bundle
            .key_package()
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls key package encode failed: {error}")))?;
        self.persist_locked(&guard)?;
        Ok(bytes)
    }

    /// Grup yöneticisi (veya mevcut üye) tarafından yeni bir eşin `KeyPackage`'ını doğrular
    /// ve gruba ekler. Eşin `BasicCredential` kimliği ve Ed25519 yaprak imza anahtarı
    /// mutlaka `expected_peer_id` ile birebir eşleşmelidir.
    pub(crate) fn add_member_from_key_package(
        &self,
        topic_id: [u8; 32],
        expected_peer_id: [u8; 32],
        key_package_bytes: &[u8],
    ) -> Result<MlsAddMemberOutput, CoreError> {
        if expected_peer_id == self.own_id {
            return Err(CoreError::Crypto("cannot add self to mls group".to_string()));
        }
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let kp_in = KeyPackageIn::tls_deserialize_exact(key_package_bytes)
            .map_err(|error| CoreError::Crypto(format!("mls key package decode failed: {error}")))?;
        let key_package = kp_in
            .validate(guard.provider.crypto(), ProtocolVersion::Mls10)
            .map_err(|error| CoreError::Crypto(format!("mls key package invalid: {error}")))?;

        // Çapraz kimlik bağlama doğrulaması: MLS yaprak kimliği + Ed25519 imza anahtarı == Account ID.
        let basic = BasicCredential::try_from(key_package.leaf_node().credential().clone())
            .map_err(|_| CoreError::Crypto("mls key package credential is not Basic".to_string()))?;
        if basic.identity() != expected_peer_id.as_slice() {
            return Err(CoreError::Crypto(
                "mls key package identity does not match peer Account ID".to_string(),
            ));
        }
        if key_package.leaf_node().signature_key().as_slice() != expected_peer_id.as_slice() {
            return Err(CoreError::Crypto(
                "mls key package signature key does not match peer Account ID".to_string(),
            ));
        }

        let MlsInner { provider, groups } = &mut *guard;
        let group = groups
            .get_mut(&topic_id)
            .ok_or_else(|| CoreError::Crypto("mls group not found".to_string()))?;

        let mut commits = Vec::new();
        // Eş daha önce eklenmiş ve yeniden kurulumla taze KeyPackage gönderiyorsa eski yaprağı temizle.
        let existing_leaves: Vec<LeafNodeIndex> = group
            .members()
            .filter_map(|member| {
                let cred = BasicCredential::try_from(member.credential).ok()?;
                if cred.identity() == expected_peer_id.as_slice() {
                    Some(member.index)
                } else {
                    None
                }
            })
            .collect();
        if !existing_leaves.is_empty() {
            let (remove_commit, _welcome_opt, _group_info) = group
                .remove_members(provider, &self.signer, &existing_leaves)
                .map_err(|error| CoreError::Crypto(format!("mls remove stale member failed: {error}")))?;
            group
                .merge_pending_commit(provider)
                .map_err(|error| CoreError::Crypto(format!("mls merge remove commit failed: {error}")))?;
            let commit_bytes = remove_commit
                .tls_serialize_detached()
                .map_err(|error| CoreError::Crypto(format!("mls remove commit encode failed: {error}")))?;
            commits.push(commit_bytes);
        }

        let (add_commit, welcome_out, _group_info) = group
            .add_members(provider, &self.signer, &[key_package])
            .map_err(|error| CoreError::Crypto(format!("mls add_members failed: {error}")))?;
        group
            .merge_pending_commit(provider)
            .map_err(|error| CoreError::Crypto(format!("mls merge add commit failed: {error}")))?;

        let commit_bytes = add_commit
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls add commit encode failed: {error}")))?;
        let welcome_bytes = welcome_out
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls welcome encode failed: {error}")))?;
        commits.push(commit_bytes);
        let epoch = group.epoch().as_u64();

        self.persist_locked(&guard)?;
        Ok(MlsAddMemberOutput {
            commits,
            welcome: welcome_bytes,
            epoch,
        })
    }

    /// 1-1 PQ-Hibrit DM üzerinden gelen `Welcome` mesajıyla MLS grubuna katılır.
    pub(crate) fn join_from_welcome(
        &self,
        expected_topic_id: [u8; 32],
        welcome_bytes: &[u8],
    ) -> Result<u64, CoreError> {
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let msg_in = MlsMessageIn::tls_deserialize_exact(welcome_bytes)
            .map_err(|error| CoreError::Crypto(format!("mls welcome decode failed: {error}")))?;
        let welcome = match msg_in.extract() {
            MlsMessageBodyIn::Welcome(w) => w,
            _ => return Err(CoreError::Crypto("expected MLS Welcome message".to_string())),
        };
        let staged = StagedWelcome::new_from_welcome(
            &guard.provider,
            &Self::join_config(),
            welcome,
            None,
        )
        .map_err(|error| CoreError::Crypto(format!("mls staged welcome failed: {error}")))?;
        let group = staged
            .into_group(&guard.provider)
            .map_err(|error| CoreError::Crypto(format!("mls welcome into_group failed: {error}")))?;
        if group.group_id().as_slice() != expected_topic_id.as_slice() {
            return Err(CoreError::Crypto(
                "mls welcome group_id does not match topic_id".to_string(),
            ));
        }
        let epoch = group.epoch().as_u64();
        guard.groups.insert(expected_topic_id, group);
        self.persist_locked(&guard)?;
        Ok(epoch)
    }

    /// Post-Compromise Security (PCS) anahtar yenilemesi (`self_update` TreeKEM commit).
    /// Yeni epoch numarasını ve `/lucide/gossip/1` üzerinden yayınlanacak Commit baytlarını döner.
    pub(crate) fn self_update_group(
        &self,
        topic_id: [u8; 32],
    ) -> Result<(u32, Vec<u8>), CoreError> {
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let MlsInner { provider, groups } = &mut *guard;
        let group = groups
            .get_mut(&topic_id)
            .ok_or_else(|| CoreError::Crypto("mls group not found".to_string()))?;
        let bundle = group
            .self_update(provider, &self.signer, LeafNodeParameters::default())
            .map_err(|error| CoreError::Crypto(format!("mls self_update failed: {error}")))?;
        group
            .merge_pending_commit(provider)
            .map_err(|error| CoreError::Crypto(format!("mls merge self_update failed: {error}")))?;
        let commit_bytes = bundle
            .commit()
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls commit encode failed: {error}")))?;
        let epoch = group.epoch().as_u64() as u32;
        self.persist_locked(&guard)?;
        Ok((epoch, commit_bytes))
    }

    /// Belirli bir üyeyi MLS grubundan çıkarır (TreeKEM PCS: çıkarılan üye yeni epoch
    /// mesajlarını çözemez). Yeni epoch numarasını ve yayınlanacak Commit baytlarını döner.
    #[allow(dead_code)]
    pub(crate) fn remove_member(
        &self,
        topic_id: [u8; 32],
        member_id: [u8; 32],
    ) -> Result<(u32, Vec<u8>), CoreError> {
        if member_id == self.own_id {
            return Err(CoreError::Crypto(
                "cannot remove self via remove_member".to_string(),
            ));
        }
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let MlsInner { provider, groups } = &mut *guard;
        let group = groups
            .get_mut(&topic_id)
            .ok_or_else(|| CoreError::Crypto("mls group not found".to_string()))?;
        let target_leaves: Vec<LeafNodeIndex> = group
            .members()
            .filter_map(|member| {
                let cred = BasicCredential::try_from(member.credential).ok()?;
                if cred.identity() == member_id.as_slice() {
                    Some(member.index)
                } else {
                    None
                }
            })
            .collect();
        if target_leaves.is_empty() {
            return Err(CoreError::Crypto("member not found in mls group".to_string()));
        }
        let (remove_commit, _welcome_opt, _group_info) = group
            .remove_members(provider, &self.signer, &target_leaves)
            .map_err(|error| CoreError::Crypto(format!("mls remove_members failed: {error}")))?;
        group
            .merge_pending_commit(provider)
            .map_err(|error| CoreError::Crypto(format!("mls merge remove failed: {error}")))?;
        let commit_bytes = remove_commit
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls remove commit encode failed: {error}")))?;
        let epoch = group.epoch().as_u64() as u32;
        self.persist_locked(&guard)?;
        Ok((epoch, commit_bytes))
    }

    /// Grup uygulama yükünü (`InnerGroupPayload`) MLS `PrivateMessage` olarak şifreler.
    pub(crate) fn encrypt_application_message(
        &self,
        topic_id: [u8; 32],
        payload: &InnerGroupPayload,
    ) -> Result<Vec<u8>, CoreError> {
        let plaintext = postcard::to_allocvec(payload)
            .map_err(|error| CoreError::Crypto(format!("group payload encode failed: {error}")))?;
        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let MlsInner { provider, groups } = &mut *guard;
        let group = groups
            .get_mut(&topic_id)
            .ok_or_else(|| CoreError::Crypto("mls group not joined yet".to_string()))?;
        let msg_out = group
            .create_message(provider, &self.signer, &plaintext)
            .map_err(|error| CoreError::Crypto(format!("mls encrypt failed: {error}")))?;
        let bytes = msg_out
            .tls_serialize_detached()
            .map_err(|error| CoreError::Crypto(format!("mls message encode failed: {error}")))?;
        self.persist_locked(&guard)?;
        Ok(bytes)
    }

    /// Gelen bir MLS çerçevesini (`ApplicationMessage`, `Commit` veya `Proposal`) doğrular ve işler.
    /// MLS içindeki gönderici kimliği `expected_sender_id` ile çapraz doğrulanır.
    pub(crate) fn process_incoming(
        &self,
        topic_id: [u8; 32],
        expected_sender_id: [u8; 32],
        mls_bytes: &[u8],
    ) -> Result<MlsIncomingOutcome, MlsProcessError> {
        let msg_in = MlsMessageIn::tls_deserialize_exact(mls_bytes)
            .map_err(|error| MlsProcessError::Failed(CoreError::Crypto(format!("mls decode: {error}"))))?;
        let protocol_msg: ProtocolMessage = msg_in
            .try_into_protocol_message()
            .map_err(|error| MlsProcessError::Failed(CoreError::Crypto(format!("mls protocol msg: {error}"))))?;

        if protocol_msg.group_id().as_slice() != topic_id.as_slice() {
            return Err(MlsProcessError::Failed(CoreError::Crypto(
                "mls group_id mismatch".to_string(),
            )));
        }

        let mut guard = self.inner.lock().expect("mls lock poisoned");
        let MlsInner { provider, groups } = &mut *guard;
        let group = match groups.get_mut(&topic_id) {
            Some(g) => g,
            None => return Err(MlsProcessError::NotInGroup),
        };

        // Gelecek epoch'tan erken ulaşan mesaj/commit'i geçici olarak tamponla.
        let msg_epoch = protocol_msg.epoch().as_u64();
        let current_epoch = group.epoch().as_u64();
        if msg_epoch > current_epoch {
            return Err(MlsProcessError::WrongEpoch);
        }

        let processed = group.process_message(provider, protocol_msg).map_err(|error| {
            match error {
                ProcessMessageError::ValidationError(ValidationError::WrongEpoch) => {
                    MlsProcessError::WrongEpoch
                }
                other => MlsProcessError::Failed(CoreError::Crypto(format!(
                    "mls process_message failed: {other}"
                ))),
            }
        })?;

        // Çapraz kimlik kontrolü: MLS iç kimliği == dış Ed25519 zarf göndericisi.
        let basic = BasicCredential::try_from(processed.credential().clone()).map_err(|_| {
            MlsProcessError::Failed(CoreError::Crypto(
                "mls sender credential is not Basic".to_string(),
            ))
        })?;
        if basic.identity() != expected_sender_id.as_slice() {
            return Err(MlsProcessError::Failed(CoreError::Crypto(
                "mls sender identity does not match envelope sender".to_string(),
            )));
        }

        let outcome = match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(app) => {
                let payload: InnerGroupPayload = postcard::from_bytes(&app.into_bytes()).map_err(
                    |error| {
                        MlsProcessError::Failed(CoreError::Crypto(format!(
                            "mls payload decode failed: {error}"
                        )))
                    },
                )?;
                MlsIncomingOutcome::Application(payload)
            }
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                group
                    .merge_staged_commit(provider, *staged)
                    .map_err(|error| {
                        MlsProcessError::Failed(CoreError::Crypto(format!(
                            "mls merge_staged_commit failed: {error}"
                        )))
                    })?;
                MlsIncomingOutcome::EpochAdvanced {
                    epoch: group.epoch().as_u64(),
                }
            }
            ProcessedMessageContent::ProposalMessage(proposal) => {
                group
                    .store_pending_proposal(provider.storage(), *proposal)
                    .map_err(|error| {
                        MlsProcessError::Failed(CoreError::Crypto(format!(
                            "mls store_pending_proposal failed: {error}"
                        )))
                    })?;
                MlsIncomingOutcome::ProposalStored
            }
            ProcessedMessageContent::ExternalJoinProposalMessage(_) => {
                return Err(MlsProcessError::Failed(CoreError::Crypto(
                    "external join proposals are disabled".to_string(),
                )));
            }
            ProcessedMessageContent::OwnPendingCommit
            | ProcessedMessageContent::OwnPrivateMessage => {
                MlsIncomingOutcome::ProposalStored
            }
        };

        self.persist_locked(&guard)
            .map_err(MlsProcessError::Failed)?;
        Ok(outcome)
    }

    /// Grupta belirli bir eşin zaten MLS üyesi olup olmadığını döndürür.
    #[allow(dead_code)]
    pub(crate) fn is_member(&self, topic_id: [u8; 32], peer_id: [u8; 32]) -> bool {
        let guard = self.inner.lock().expect("mls lock poisoned");
        let Some(group) = guard.groups.get(&topic_id) else {
            return false;
        };
        let found = group.members().any(|member| {
            BasicCredential::try_from(member.credential)
                .map(|c| c.identity() == peer_id.as_slice())
                .unwrap_or(false)
        });
        found
    }

    /// Grup E2EE durum özetini (MLS Epoch + diğer doğrulanmış üye sayısı) döndürür.
    pub(crate) fn group_info(&self, topic_id: [u8; 32]) -> Option<GroupE2eeInfo> {
        let guard = self.inner.lock().expect("mls lock poisoned");
        let group = guard.groups.get(&topic_id)?;
        let peers = group
            .members()
            .filter(|member| {
                BasicCredential::try_from(member.credential.clone())
                    .map(|c| c.identity() != self.own_id.as_slice())
                    .unwrap_or(false)
            })
            .count() as u32;
        Some(GroupE2eeInfo {
            key_id: group.epoch().as_u64() as u32,
            peer_keys_count: peers,
            protocol: "MLS (RFC 9420)".to_string(),
        })
    }

    fn persist_locked(&self, inner: &MlsInner) -> Result<(), CoreError> {
        let Some(ref path) = self.state_path else {
            return Ok(());
        };
        let storage_entries: Vec<(Vec<u8>, Vec<u8>)> = {
            let values = inner
                .provider
                .storage()
                .values
                .read()
                .expect("openmls storage lock poisoned");
            values.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        let snapshot = PersistedMlsState {
            version: MLS_STORE_VERSION,
            storage_entries,
            group_topics: inner.groups.keys().copied().collect(),
        };
        save_encrypted_mls_state(path, &self.db_key, &snapshot)
    }
}

fn save_encrypted_mls_state(
    path: &Path,
    db_key: &[u8; 32],
    state: &PersistedMlsState,
) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| CoreError::Crypto(format!("mls dir create failed: {error}")))?;
    }
    let plain = Zeroizing::new(
        postcard::to_allocvec(state)
            .map_err(|error| CoreError::Crypto(format!("mls state encode failed: {error}")))?,
    );
    let mut nonce_bytes = [0u8; 12];
    getrandom::fill(&mut nonce_bytes)
        .map_err(|error| CoreError::Crypto(format!("mls nonce failed: {error}")))?;
    let cipher = ChaCha20Poly1305::new_from_slice(db_key).expect("db_key is 32 bytes");
    let ciphertext = cipher
        .encrypt(&Nonce::from(nonce_bytes), plain.as_slice())
        .map_err(|_| CoreError::Crypto("mls state encrypt failed".to_string()))?;

    let mut blob = Vec::with_capacity(12 + ciphertext.len());
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ciphertext);

    let tmp_path = path.with_extension("enc.tmp");
    let mut file = std::fs::File::create(&tmp_path)
        .map_err(|error| CoreError::Crypto(format!("mls tmp create failed: {error}")))?;
    file.write_all(&blob)
        .and_then(|()| file.sync_all())
        .map_err(|error| CoreError::Crypto(format!("mls tmp write failed: {error}")))?;
    drop(file);
    std::fs::rename(&tmp_path, path)
        .map_err(|error| CoreError::Crypto(format!("mls state rename failed: {error}")))
}

fn load_encrypted_mls_state(
    path: &Path,
    db_key: &[u8; 32],
) -> Result<Option<PersistedMlsState>, CoreError> {
    if !path.exists() {
        return Ok(None);
    }
    let blob = std::fs::read(path)
        .map_err(|error| CoreError::Crypto(format!("mls state read failed: {error}")))?;
    if blob.len() < 12 + 16 {
        return Ok(None);
    }
    let (nonce_bytes, ciphertext) = blob.split_at(12);
    let nonce_arr: [u8; 12] = nonce_bytes
        .try_into()
        .map_err(|_| CoreError::Crypto("mls nonce length invalid".to_string()))?;
    let cipher = ChaCha20Poly1305::new_from_slice(db_key).expect("db_key is 32 bytes");
    let plain = Zeroizing::new(
        cipher
            .decrypt(&Nonce::from(nonce_arr), ciphertext)
            .map_err(|_| CoreError::Crypto("mls state decrypt failed".to_string()))?,
    );
    let state: PersistedMlsState = postcard::from_bytes(plain.as_slice())
        .map_err(|error| CoreError::Crypto(format!("mls state decode failed: {error}")))?;
    if state.version != MLS_STORE_VERSION {
        return Ok(None);
    }
    Ok(Some(state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{derive_identity_material, generate_mnemonic};

    fn vk_bytes(identity: &IdentityMaterial) -> [u8; 32] {
        ed25519_dalek::SigningKey::from_bytes(&identity.signing_seed)
            .verifying_key()
            .to_bytes()
    }

    fn test_manager(dir: Option<&str>) -> ([u8; 32], MlsManager) {
        let identity = derive_identity_material(&generate_mnemonic()).expect("identity");
        let vk = vk_bytes(&identity);
        let mgr = MlsManager::new(dir, &identity).expect("mls manager");
        (vk, mgr)
    }

    #[test]
    fn mls_three_party_roundtrip_self_update_and_member_removal() {
        let (alice_vk, alice) = test_manager(None);
        let (bob_vk, bob) = test_manager(None);
        let (carol_vk, carol) = test_manager(None);
        let topic = [0x42u8; 32];

        // 1. Alice grubu oluşturur (Epoch 0).
        alice.create_group(topic).expect("alice creates group");
        assert_eq!(alice.group_info(topic).unwrap().key_id, 0);

        // 2. Bob KeyPackage üretir, Alice ekler, Bob Welcome ile katılır (Epoch 1).
        let bob_kp = bob.generate_key_package().expect("bob kp");
        let add_bob = alice
            .add_member_from_key_package(topic, bob_vk, &bob_kp)
            .expect("alice adds bob");
        assert_eq!(add_bob.epoch, 1);
        let bob_epoch = bob
            .join_from_welcome(topic, &add_bob.welcome)
            .expect("bob joins");
        assert_eq!(bob_epoch, 1);

        // 3. Carol eklenir: Bob Commit'i işler, Carol Welcome'ı işler (Epoch 2).
        let carol_kp = carol.generate_key_package().expect("carol kp");
        let add_carol = alice
            .add_member_from_key_package(topic, carol_vk, &carol_kp)
            .expect("alice adds carol");
        assert_eq!(add_carol.epoch, 2);
        for commit in &add_carol.commits {
            match bob
                .process_incoming(topic, alice_vk, commit)
                .expect("bob processes add_carol commit")
            {
                MlsIncomingOutcome::EpochAdvanced { epoch } => assert_eq!(epoch, 2),
                _ => panic!("expected EpochAdvanced"),
            }
        }
        assert_eq!(
            carol
                .join_from_welcome(topic, &add_carol.welcome)
                .expect("carol joins"),
            2
        );
        assert_eq!(alice.group_info(topic).unwrap().peer_keys_count, 2);
        assert_eq!(carol.group_info(topic).unwrap().peer_keys_count, 2);

        // 4. Carol şifreli mesaj gönderir; Alice ve Bob çözer.
        let msg1 = carol
            .encrypt_application_message(
                topic,
                &InnerGroupPayload::Text {
                    body: "merhaba-mls".to_string(),
                    reply_to: None,
                    sender_name: Some("Carol".to_string()),
                },
            )
            .expect("carol encrypts");
        match alice
            .process_incoming(topic, carol_vk, &msg1)
            .expect("alice decrypts")
        {
            MlsIncomingOutcome::Application(InnerGroupPayload::Text { body, .. }) => {
                assert_eq!(body, "merhaba-mls");
            }
            _ => panic!("expected Application"),
        }
        match bob
            .process_incoming(topic, carol_vk, &msg1)
            .expect("bob decrypts")
        {
            MlsIncomingOutcome::Application(InnerGroupPayload::Text { body, .. }) => {
                assert_eq!(body, "merhaba-mls");
            }
            _ => panic!("expected Application"),
        }

        // 5. Bob TreeKEM self_update (PCS anahtar yenileme) yapar (Epoch 3).
        let (new_epoch, update_commit) = bob.self_update_group(topic).expect("bob self_update");
        assert_eq!(new_epoch, 3);
        alice
            .process_incoming(topic, bob_vk, &update_commit)
            .expect("alice merges self_update");
        carol
            .process_incoming(topic, bob_vk, &update_commit)
            .expect("carol merges self_update");

        // 6. Alice Carol'ı gruptan çıkarır (Epoch 4); Carol yeni mesajı ÇÖZEMEZ!
        let (epoch_after_remove, remove_commit) = alice
            .remove_member(topic, carol_vk)
            .expect("alice removes carol");
        assert_eq!(epoch_after_remove, 4);
        bob.process_incoming(topic, alice_vk, &remove_commit)
            .expect("bob merges remove");
        let secret_after_remove = alice
            .encrypt_application_message(
                topic,
                &InnerGroupPayload::Text {
                    body: "carol-goremez".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("alice encrypts post-remove");
        match bob
            .process_incoming(topic, alice_vk, &secret_after_remove)
            .expect("bob decrypts post-remove")
        {
            MlsIncomingOutcome::Application(InnerGroupPayload::Text { body, .. }) => {
                assert_eq!(body, "carol-goremez");
            }
            _ => panic!("expected Application"),
        }
        // Carol eski epoch 3'te kaldığı için epoch 4 mesajını asla çözemez.
        assert!(carol
            .process_incoming(topic, alice_vk, &secret_after_remove)
            .is_err());
    }

    #[test]
    fn mls_rejects_spoofed_key_package_and_sender_mismatch() {
        let (alice_vk, alice) = test_manager(None);
        let (bob_vk, bob) = test_manager(None);
        let (mallory_vk, _mallory) = test_manager(None);
        let topic = [0x99u8; 32];

        alice.create_group(topic).expect("alice creates");
        let bob_kp = bob.generate_key_package().expect("bob kp");
        // Mallory kendi Account ID'siyle Bob'un KeyPackage'ını sunmaya çalışırsa reddedilir.
        assert!(alice
            .add_member_from_key_package(topic, mallory_vk, &bob_kp)
            .is_err());

        // Gerçek Bob eklenir; ama mesaj yanlış gönderici ID ile gelirse reddedilir.
        let added = alice
            .add_member_from_key_package(topic, bob_vk, &bob_kp)
            .expect("add bob");
        bob.join_from_welcome(topic, &added.welcome).expect("bob joins");
        let msg = bob
            .encrypt_application_message(
                topic,
                &InnerGroupPayload::Text {
                    body: "gercek-bob".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("bob encrypts");
        assert!(alice.process_incoming(topic, alice_vk, &msg).is_err());
    }

    #[test]
    fn mls_encrypted_state_persists_across_restart() {
        let unique = format!(
            "lucide_mls_persist_{}",
            uuid::Uuid::now_v7().as_simple()
        );
        let dir = std::env::temp_dir().join(unique);
        let dir_str = dir.to_string_lossy().to_string();

        let alice_id = derive_identity_material(&generate_mnemonic()).expect("alice id");
        let bob_id = derive_identity_material(&generate_mnemonic()).expect("bob id");
        let alice_vk = vk_bytes(&alice_id);
        let bob_vk = vk_bytes(&bob_id);
        let topic = [0x77u8; 32];

        {
            let alice = MlsManager::new(Some(&dir_str), &alice_id).expect("alice1");
            let bob = MlsManager::new(Some(&dir_str), &bob_id).expect("bob1");
            alice.create_group(topic).expect("create");
            let kp = bob.generate_key_package().expect("kp");
            let out = alice
                .add_member_from_key_package(topic, bob_vk, &kp)
                .expect("add");
            bob.join_from_welcome(topic, &out.welcome).expect("join");
        }

        // Yeniden başlatma simülasyonu: sıfırdan MlsManager::new ile şifreli diskten yükle.
        let alice2 = MlsManager::new(Some(&dir_str), &alice_id).expect("alice2");
        let bob2 = MlsManager::new(Some(&dir_str), &bob_id).expect("bob2");
        assert!(alice2.has_group(topic));
        assert!(bob2.has_group(topic));
        assert_eq!(alice2.group_info(topic).unwrap().key_id, 1);

        let ct = alice2
            .encrypt_application_message(
                topic,
                &InnerGroupPayload::Text {
                    body: "restart-sonrasi-mls".to_string(),
                    reply_to: None,
                    sender_name: None,
                },
            )
            .expect("encrypt after restart");
        match bob2
            .process_incoming(topic, alice_vk, &ct)
            .expect("decrypt after restart")
        {
            MlsIncomingOutcome::Application(InnerGroupPayload::Text { body, .. }) => {
                assert_eq!(body, "restart-sonrasi-mls");
            }
            _ => panic!("expected Application"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
