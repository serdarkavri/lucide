//! Faz 5.1 + 5.2c + 13: `/lucide/gossip/1` grup/kanal topic yayını, RFC 9420 OpenMLS
//! grup E2EE (`KeyPackage`/`Welcome`/`Commit`/`PrivateMessage`), geriye dönük Sender Keys ve alıcı döngüsü.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use futures_lite::StreamExt;
use iroh::{EndpointId, PublicKey};
use iroh_gossip::{Event as GossipEvent, GossipReceiver, GossipSender, TopicId};

use crate::e2ee::{
    GroupDecryptError, GroupE2eeInfo, GroupEncryptedMessage, InnerDmPayload, InnerGroupPayload,
};
use crate::ffi::CoreError;
use crate::identity::{hex_decode, hex_encode};
use crate::mls::{MlsIncomingOutcome, MlsProcessError};

use super::codec::{
    decode_payload, pad_payload, parse_endpoint_id, percent_encode, sanitize_display_name,
    sanitize_reaction_emoji, unix_ms, EnvelopeV1, Payload, MAX_PAYLOAD, WIRE_VERSION,
};
use super::{ChatEvent, LucideTransport, TopicInvite, DM_ALPN};

/// Faz 5.2c / 13: Anahtarı veya MLS Welcome/Commit'i henüz gelmeden ulaşan şifreli grup mesajlarının azami tampon boyutu.
const MAX_PENDING_GROUP_MSGS: usize = 32;
/// Yinelenen `NeighborUp` olaylarında aynı anda birden fazla `MlsKeyPackage` gönderilmesini önleyen bekleme süresi (ms).
const MLS_JOIN_THROTTLE_MS: u64 = 1_500;

/// Katılınan bir Grup/Kanal topic'inin canlı durumu.
pub(super) struct TopicState {
    /// 32 bayt gossip topic kimliği.
    topic_id: [u8; 32],
    /// Kanal mı grup mu?
    pub(super) is_channel: bool,
    /// Kanalın tek meşru yayıncısı; grupta MLS katılım (`Add`) yöneticisi.
    pub(super) owner_id: PublicKey,
    /// Yayın gönderici yarısı (alıcı yarısı kendi görevinde).
    sender: GossipSender,
    /// Grup üyelerinin bilinen kimlikleri.
    pub(super) peers: Mutex<HashSet<PublicKey>>,
    /// Mevcut gönderici `key_id`'mizi başarıyla ilettiğimiz eşler (geriye dönük Sender Keys).
    distributed_to: Mutex<HashMap<PublicKey, u32>>,
    /// Gönderici anahtarı henüz ulaşmadan gelen eski Sender Keys şifreli grup mesajları.
    pending_encrypted: Mutex<VecDeque<(EnvelopeV1, GroupEncryptedMessage)>>,
    /// MLS `Welcome` veya önceki epoch `Commit`'i ulaşmadan erken gelen MLS mesajları.
    pending_mls: Mutex<VecDeque<(EnvelopeV1, Vec<u8>)>>,
    /// Son `MlsKeyPackage` gönderim zamanı (ms).
    last_mls_join_ms: Mutex<u64>,
}

impl LucideTransport {
    /// Faz 5.1: Yeni Grup/Kanal topic'i oluşturur, gossip'a abone olur ve
    /// paylaşılabilir davet kodunu döndürür. Oluşturan otomatik owner olur.
    pub(crate) async fn create_topic(
        self: &Arc<Self>,
        name: String,
        is_channel: bool,
    ) -> Result<TopicInvite, CoreError> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::InvalidConfig(
                "topic name must not be empty".to_string(),
            ));
        }
        if name.chars().count() > 64 {
            return Err(CoreError::InvalidConfig(
                "topic name is too long (max 64 chars)".to_string(),
            ));
        }
        let mut topic_id = [0u8; 32];
        getrandom::fill(&mut topic_id)
            .map_err(|error| CoreError::Network(format!("topic id generation failed: {error}")))?;
        self.join_topic_inner(topic_id, vec![], self.endpoint.id(), is_channel)
            .await?;
        Ok(self.invite_for(topic_id, is_channel, &name))
    }

    /// Faz 5.1: Davet kodundan çözümlenen topic'e katılır (idempotent).
    /// `bootstrap_peers` en azından owner'ın Account ID'sini içermelidir;
    /// adres çözümü endpoint'in adres arama servislerinden (n0 DNS) yapılır.
    pub(crate) async fn join_topic(
        self: &Arc<Self>,
        topic_id_hex: &str,
        bootstrap_peers: Vec<String>,
        owner_id_hex: &str,
        is_channel: bool,
    ) -> Result<(), CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic id".to_string())
        })?;
        let owner_bytes = hex_decode::<32>(owner_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic owner id".to_string())
        })?;
        let owner_id = PublicKey::from_bytes(&owner_bytes)
            .map_err(|error| CoreError::Network(format!("invalid topic owner id: {error}")))?;
        let mut bootstrap = Vec::with_capacity(bootstrap_peers.len());
        for peer in &bootstrap_peers {
            bootstrap.push(parse_endpoint_id(peer)?);
        }
        self.join_topic_inner(topic_id, bootstrap, owner_id, is_channel)
            .await
    }

    /// Gossip topic aboneliğini kurar ve alıcı görevini başlatır (idempotent).
    async fn join_topic_inner(
        self: &Arc<Self>,
        topic_id: [u8; 32],
        bootstrap: Vec<EndpointId>,
        owner_id: PublicKey,
        is_channel: bool,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        if self.topics.lock().expect("topics lock poisoned").contains_key(&topic_id) {
            return Ok(());
        }
        let bootstrap: Vec<EndpointId> = bootstrap
            .into_iter()
            .filter(|peer| *peer != self.endpoint.id())
            .collect();
        let topic = self
            .gossip
            .subscribe(TopicId::from(topic_id), bootstrap.clone())
            .await
            .map_err(|error| CoreError::Network(format!("topic subscribe failed: {error}")))?;
        let mut initial_peers = HashSet::new();
        if !is_channel {
            if owner_id != self.endpoint.id() {
                initial_peers.insert(owner_id);
            }
            for peer in &bootstrap {
                if *peer != self.endpoint.id() {
                    initial_peers.insert(*peer);
                }
            }
            // Faz 13: Grup yöneticisi (owner) RFC 9420 MLS grubunu Epoch 0 ile hemen oluşturur.
            if owner_id == self.endpoint.id() {
                self.mls.create_group(topic_id)?;
            }
        }
        let (sender, receiver) = topic.split();
        let state = Arc::new(TopicState {
            topic_id,
            is_channel,
            owner_id,
            sender,
            peers: Mutex::new(initial_peers),
            distributed_to: Mutex::new(HashMap::new()),
            pending_encrypted: Mutex::new(VecDeque::new()),
            pending_mls: Mutex::new(VecDeque::new()),
            last_mls_join_ms: Mutex::new(0),
        });
        self.topics
            .lock()
            .expect("topics lock poisoned")
            .insert(topic_id, state.clone());
        let me = self.clone();
        let recv_state = state.clone();
        self.spawn(async move { me.topic_recv_task(recv_state, receiver).await });

        if !is_channel && owner_id != self.endpoint.id() && !self.mls.has_group(topic_id) {
            let me_init = self.clone();
            let init_state = state.clone();
            self.spawn(async move {
                let _ = me_init.request_mls_join(&init_state, false).await;
            });
        }
        Ok(())
    }

    /// Faz 5.2c: Grup için yerel Sender Key'i 1-1 PQ-Hibrit DM üzerinden belirli bir eşe iletir.
    pub(super) async fn distribute_sender_key_to_peer(
        self: &Arc<Self>,
        state: &TopicState,
        peer: PublicKey,
        force: bool,
    ) -> Result<(), CoreError> {
        if state.is_channel || peer == self.endpoint.id() || self.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let snapshot = self.e2ee.get_or_create_sender_key(state.topic_id)?;
        if !force {
            let already = state
                .distributed_to
                .lock()
                .expect("distributed_to lock poisoned")
                .get(&peer)
                .copied();
            if already == Some(snapshot.key_id) {
                return Ok(());
            }
        }
        let conn = tokio::time::timeout(
            Duration::from_secs(6),
            self.endpoint.connect(peer, DM_ALPN),
        )
        .await
        .map_err(|_| CoreError::Network("sender key connect timed out".to_string()))?
        .map_err(|error| CoreError::Network(format!("sender key connect failed: {error}")))?;
        self.ensure_conn_task(&conn, peer);

        let inner = InnerDmPayload::SenderKeyDistribution {
            topic_id: snapshot.topic_id,
            key_id: snapshot.key_id,
            chain_key: snapshot.chain_key,
            iteration: snapshot.iteration,
        };
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        self.send_encrypted_dm_with_ack(
            &conn,
            peer,
            msg_id,
            0,
            &inner,
            Some(Duration::from_secs(6)),
        )
        .await?;
        state
            .distributed_to
            .lock()
            .expect("distributed_to lock poisoned")
            .insert(peer, snapshot.key_id);
        Ok(())
    }

    /// Faz 5.2c: Bilinen tüm grup üyelerine mevcut Sender Key'in dağıtılmış olmasını sağlar (best-effort).
    async fn ensure_group_keys_distributed(self: &Arc<Self>, state: &TopicState) {
        if state.is_channel {
            return;
        }
        let Ok(snapshot) = self.e2ee.get_or_create_sender_key(state.topic_id) else {
            return;
        };
        let peers: Vec<PublicKey> = {
            let known = state.peers.lock().expect("peers lock poisoned");
            let dist = state
                .distributed_to
                .lock()
                .expect("distributed_to lock poisoned");
            known
                .iter()
                .copied()
                .filter(|peer| *peer != self.endpoint.id() && dist.get(peer).copied() != Some(snapshot.key_id))
                .collect()
        };
        for peer in peers {
            let _ = self.distribute_sender_key_to_peer(state, peer, false).await;
        }
    }

    /// Faz 5.2c: Gruptaki diğer üyelerden eksik Sender Key'lerini istemek için imzalı gossip isteği yayınlar.
    async fn broadcast_sender_key_request(
        &self,
        state: &TopicState,
        key_id: Option<u32>,
    ) -> Result<(), CoreError> {
        if state.is_channel {
            return Ok(());
        }
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let payload_bytes = postcard::to_allocvec(&Payload::SenderKeyRequest { key_id })
            .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id,
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: state.topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("sender key request broadcast failed: {error}")))
    }

    /// Faz 13: Grup yöneticisine 1-1 PQ-Hibrit DM üzerinden taze MLS `KeyPackage` göndererek katılım ister.
    pub(super) async fn request_mls_join(
        self: &Arc<Self>,
        state: &TopicState,
        force: bool,
    ) -> Result<(), CoreError> {
        if state.is_channel
            || state.owner_id == self.endpoint.id()
            || self.mls.has_group(state.topic_id)
            || self.closed.load(Ordering::Acquire)
        {
            return Ok(());
        }
        let now = unix_ms();
        {
            let mut last = state
                .last_mls_join_ms
                .lock()
                .expect("last_mls_join_ms lock poisoned");
            if !force && now.saturating_sub(*last) < MLS_JOIN_THROTTLE_MS {
                return Ok(());
            }
            *last = now;
        }
        let key_package = self.mls.generate_key_package()?;
        let conn = tokio::time::timeout(
            Duration::from_secs(6),
            self.endpoint.connect(state.owner_id, DM_ALPN),
        )
        .await
        .map_err(|_| CoreError::Network("mls key package connect timed out".to_string()))?
        .map_err(|error| CoreError::Network(format!("mls key package connect failed: {error}")))?;
        self.ensure_conn_task(&conn, state.owner_id);

        let inner = InnerDmPayload::MlsKeyPackage {
            topic_id: state.topic_id,
            key_package,
        };
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        self.send_encrypted_dm_with_ack(
            &conn,
            state.owner_id,
            msg_id,
            0,
            &inner,
            Some(Duration::from_secs(6)),
        )
        .await
    }

    /// Faz 13: Yeni eklenen üyeye 1-1 PQ-Hibrit DM üzerinden MLS `Welcome` + ratchet tree iletir.
    pub(super) async fn send_mls_welcome_to_peer(
        self: &Arc<Self>,
        topic_id: [u8; 32],
        peer: PublicKey,
        welcome: Vec<u8>,
    ) -> Result<(), CoreError> {
        if peer == self.endpoint.id() || self.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let conn = tokio::time::timeout(
            Duration::from_secs(6),
            self.endpoint.connect(peer, DM_ALPN),
        )
        .await
        .map_err(|_| CoreError::Network("mls welcome connect timed out".to_string()))?
        .map_err(|error| CoreError::Network(format!("mls welcome connect failed: {error}")))?;
        self.ensure_conn_task(&conn, peer);

        let inner = InnerDmPayload::MlsWelcome { topic_id, welcome };
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        self.send_encrypted_dm_with_ack(
            &conn,
            peer,
            msg_id,
            0,
            &inner,
            Some(Duration::from_secs(6)),
        )
        .await
    }

    /// Faz 13: MLS `Commit` veya `PrivateMessage` baytlarını imzalı `EnvelopeV1` içinde gossip'a yayınlar.
    pub(super) async fn broadcast_mls_bytes(
        &self,
        state: &TopicState,
        mls_bytes: Vec<u8>,
    ) -> Result<(), CoreError> {
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        self.broadcast_mls_frame(state, mls_bytes, msg_id, 0)
            .await
            .map(|_| ())
    }

    async fn broadcast_mls_frame(
        &self,
        state: &TopicState,
        mls_bytes: Vec<u8>,
        msg_id: [u8; 16],
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let payload_bytes = postcard::to_allocvec(&Payload::MlsMessage(mls_bytes))
            .map_err(|error| CoreError::Network(format!("mls payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id,
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: state.topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("mls topic broadcast failed: {error}")))?;
        Ok(hex_encode(&msg_id))
    }

    /// Faz 13: Yeni üye henüz `Welcome` bekliyorsa kısa süre (en fazla 3 sn) bekleyerek MLS grubuna girmesini sağlar.
    async fn ensure_mls_joined(self: &Arc<Self>, state: &TopicState) -> Result<(), CoreError> {
        if self.mls.has_group(state.topic_id) {
            return Ok(());
        }
        if state.owner_id == self.endpoint.id() {
            return self.mls.create_group(state.topic_id);
        }
        let _ = self.request_mls_join(state, false).await;
        for _ in 0..40 {
            if self.mls.has_group(state.topic_id) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
        Err(CoreError::Network(
            "waiting for MLS Welcome from group owner".to_string(),
        ))
    }

    /// Faz 5.2c + 13: Grup anahtarını yeniler — MLS gruplarında TreeKEM `self_update` (PCS)
    /// Commit'i yayınlayıp yeni MLS epoch'unu döndürür; eski gruplarda Sender Keys yedeğini kullanır.
    pub(crate) async fn rotate_group_key(
        self: &Arc<Self>,
        topic_id_hex: &str,
    ) -> Result<u32, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel {
            return Err(CoreError::Network(
                "channels do not use group E2EE".to_string(),
            ));
        }
        if self.mls.has_group(topic_id) {
            let (new_epoch, commit_bytes) = self.mls.self_update_group(topic_id)?;
            self.broadcast_mls_bytes(&state, commit_bytes).await?;
            return Ok(new_epoch);
        }
        let snapshot = self.e2ee.rotate_sender_key(topic_id)?;
        state
            .distributed_to
            .lock()
            .expect("distributed_to lock poisoned")
            .clear();
        self.ensure_group_keys_distributed(&state).await;
        Ok(snapshot.key_id)
    }

    /// Faz 5.2c + 13: Belirli bir grup için aktif MLS Epoch (veya Sender Key) ve doğrulanmış eş sayısını döndürür.
    pub(crate) fn group_e2ee_info(&self, topic_id_hex: &str) -> Result<GroupE2eeInfo, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        if let Some(info) = self.mls.group_info(topic_id) {
            return Ok(info);
        }
        Ok(self.e2ee.group_e2ee_info(topic_id))
    }

    /// Faz 5.1 + 5.2c + 13: Topic'e metin yayını gönderir.
    /// Gruplarda RFC 9420 MLS (`PrivateMessage`) ile uçtan uca şifrelenir;
    /// kanallarda yalnızca owner Ed25519 imzalı yayın yapabilir.
    pub(crate) async fn send_topic_text(
        self: &Arc<Self>,
        topic_id_hex: &str,
        text: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim()).ok_or_else(|| {
            CoreError::Network("invalid topic id".to_string())
        })?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel && self.endpoint.id() != state.owner_id {
            return Err(CoreError::Network(
                "only the channel owner can publish".to_string(),
            ));
        }
        if text.len() > MAX_PAYLOAD {
            return Err(CoreError::Network(format!(
                "message exceeds maximum size of {MAX_PAYLOAD} bytes"
            )));
        }
        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let sender_name = self
            .display_name
            .lock()
            .expect("display_name lock poisoned")
            .clone();
        if state.is_channel {
            let payload = match sender_name {
                Some(name) => Payload::TextWithProfile {
                    body: text,
                    reply_to,
                    sender_name: Some(name),
                },
                None => Payload::Text {
                    body: text,
                    reply_to,
                },
            };
            let payload_bytes = postcard::to_allocvec(&payload)
                .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
            let envelope = EnvelopeV1 {
                version: WIRE_VERSION,
                msg_id,
                sender_id: *self.endpoint.id().as_bytes(),
                recipient_id: topic_id,
                timestamp_ms: unix_ms(),
                ttl_sec,
                padded_payload: pad_payload(&payload_bytes)?,
            };
            let frame = self.seal_frame(&envelope)?;
            state
                .sender
                .broadcast(Bytes::from(frame))
                .await
                .map_err(|error| CoreError::Network(format!("topic broadcast failed: {error}")))?;
            return Ok(hex_encode(&msg_id));
        }

        // Faz 13: RFC 9420 MLS grup mesajı şifreleme ve yayını.
        self.ensure_mls_joined(&state).await?;
        let inner = InnerGroupPayload::Text {
            body: text,
            reply_to,
            sender_name,
        };
        let mls_bytes = self.mls.encrypt_application_message(topic_id, &inner)?;
        self.broadcast_mls_frame(&state, mls_bytes, msg_id, ttl_sec)
            .await
    }

    /// Faz 7.1 + 13: Grup E2EE (RFC 9420 MLS) üzerinden şifreli kontrol çerçevesi yayınlar.
    pub(super) async fn send_group_control_payload(
        self: &Arc<Self>,
        topic_id_hex: &str,
        inner: InnerGroupPayload,
    ) -> Result<(), CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        let state = self
            .topics
            .lock()
            .expect("topics lock poisoned")
            .get(&topic_id)
            .cloned()
            .ok_or_else(|| CoreError::Network("topic not joined".to_string()))?;
        if state.is_channel {
            return Err(CoreError::Network(
                "interactive message edits/reactions are only supported in DM and E2EE groups"
                    .to_string(),
            ));
        }
        self.ensure_mls_joined(&state).await?;
        let mls_bytes = self.mls.encrypt_application_message(topic_id, &inner)?;
        self.broadcast_mls_bytes(&state, mls_bytes).await
    }

    /// Çözülmüş grup yükünü (metin/tepki/düzenleme/silme) ilgili `ChatEvent` olarak yayar.
    fn emit_group_payload(&self, state: &TopicState, envelope: &EnvelopeV1, payload: InnerGroupPayload) {
        let topic_id = hex_encode(&state.topic_id);
        let sender_id = hex_encode(&envelope.sender_id);
        match payload {
            InnerGroupPayload::Text {
                body,
                reply_to,
                sender_name,
            } => {
                self.emit(ChatEvent::TopicMessageReceived {
                    topic_id,
                    msg_id: hex_encode(&envelope.msg_id),
                    sender_id,
                    sender_name: sanitize_display_name(sender_name),
                    body,
                    reply_to: reply_to.map(|reply| hex_encode(&reply)),
                    timestamp_ms: envelope.timestamp_ms,
                    ttl_sec: envelope.ttl_sec,
                });
            }
            InnerGroupPayload::Reaction {
                target_msg_id,
                emoji,
                remove,
            } => {
                if let Some(emoji) = sanitize_reaction_emoji(&emoji) {
                    self.emit(ChatEvent::ReactionReceived {
                        topic_id: Some(topic_id),
                        sender_id,
                        target_msg_id: hex_encode(&target_msg_id),
                        emoji,
                        remove,
                    });
                }
            }
            InnerGroupPayload::Edit {
                target_msg_id,
                new_body,
            } => {
                let trimmed = new_body.trim().to_string();
                if !trimmed.is_empty() && trimmed.len() <= MAX_PAYLOAD {
                    self.emit(ChatEvent::MessageEdited {
                        topic_id: Some(topic_id),
                        sender_id,
                        target_msg_id: hex_encode(&target_msg_id),
                        new_body: trimmed,
                        edited_at_ms: envelope.timestamp_ms,
                    });
                }
            }
            InnerGroupPayload::Delete { target_msg_id } => {
                self.emit(ChatEvent::MessageDeleted {
                    topic_id: Some(topic_id),
                    sender_id,
                    target_msg_id: hex_encode(&target_msg_id),
                });
            }
        }
    }

    /// Faz 13: `Welcome` veya bir `Commit` işlendikten sonra tamponda bekleyen MLS mesajlarını çözer.
    pub(super) fn drain_pending_mls_messages(&self, state: &TopicState) {
        for _ in 0..4 {
            let buffered: Vec<(EnvelopeV1, Vec<u8>)> = {
                let mut guard = state
                    .pending_mls
                    .lock()
                    .expect("pending_mls lock poisoned");
                guard.drain(..).collect()
            };
            if buffered.is_empty() {
                break;
            }
            let mut remaining = VecDeque::new();
            let mut progressed = false;
            for (envelope, bytes) in buffered {
                match self
                    .mls
                    .process_incoming(state.topic_id, envelope.sender_id, &bytes)
                {
                    Ok(MlsIncomingOutcome::Application(payload)) => {
                        self.emit_group_payload(state, &envelope, payload);
                        progressed = true;
                    }
                    Ok(MlsIncomingOutcome::EpochAdvanced { .. }) => {
                        progressed = true;
                    }
                    Ok(MlsIncomingOutcome::ProposalStored) => {}
                    Err(MlsProcessError::NotInGroup | MlsProcessError::WrongEpoch) => {
                        remaining.push_back((envelope, bytes));
                    }
                    Err(MlsProcessError::Failed(_)) => {}
                }
            }
            {
                let mut guard = state
                    .pending_mls
                    .lock()
                    .expect("pending_mls lock poisoned");
                while let Some(item) = remaining.pop_front() {
                    if guard.len() >= MAX_PENDING_GROUP_MSGS {
                        guard.pop_front();
                    }
                    guard.push_back(item);
                }
            }
            if !progressed {
                break;
            }
        }
    }

    /// Gelen Sender Key sonrası tamponda bekleyen eski şifreli grup mesajlarını çözüp UI'a iletir.
    pub(super) fn drain_pending_group_messages(&self, state: &TopicState, sender_id: [u8; 32]) {
        let mut remaining = VecDeque::new();
        let buffered: Vec<(EnvelopeV1, GroupEncryptedMessage)> = {
            let mut guard = state
                .pending_encrypted
                .lock()
                .expect("pending_encrypted lock poisoned");
            guard.drain(..).collect()
        };
        for (envelope, enc) in buffered {
            if envelope.sender_id != sender_id {
                remaining.push_back((envelope, enc));
                continue;
            }
            match self.e2ee.decrypt_group(state.topic_id, envelope.sender_id, &enc) {
                Ok(payload) => {
                    self.emit_group_payload(state, &envelope, payload);
                }
                Err(GroupDecryptError::MissingSenderKey) => {
                    remaining.push_back((envelope, enc));
                }
                Err(GroupDecryptError::Failed(_)) => {}
            }
        }
        let mut guard = state
            .pending_encrypted
            .lock()
            .expect("pending_encrypted lock poisoned");
        while let Some(item) = remaining.pop_front() {
            if guard.len() >= MAX_PENDING_GROUP_MSGS {
                guard.pop_front();
            }
            guard.push_back(item);
        }
    }

    /// Topic yayın akışını okur; doğrulanmış zarfları `TopicMessageReceived`
    /// olayına çevirir. Gruplarda RFC 9420 MLS (veya geriye dönük Sender Keys)
    /// zorunludur; kanallarda yalnızca owner imzalı zarflar kabul edilir.
    async fn topic_recv_task(
        self: Arc<Self>,
        state: Arc<TopicState>,
        mut receiver: GossipReceiver,
    ) {
        while let Some(event) = receiver.next().await {
            if self.closed.load(Ordering::Acquire) {
                break;
            }
            match event {
                Ok(GossipEvent::NeighborUp(peer)) => {
                    if !state.is_channel && peer != self.endpoint.id() {
                        state
                            .peers
                            .lock()
                            .expect("peers lock poisoned")
                            .insert(peer);
                        if !self.mls.has_group(state.topic_id)
                            && state.owner_id != self.endpoint.id()
                        {
                            let me = self.clone();
                            let st = state.clone();
                            self.spawn(async move {
                                let _ = me.request_mls_join(&st, false).await;
                            });
                        }
                    }
                }
                Ok(GossipEvent::Received(message)) => {
                    let Ok(envelope) = self.verify_topic_frame(&message.content, &state.topic_id)
                    else {
                        continue;
                    };
                    if state.is_channel && envelope.sender_id != *state.owner_id.as_bytes() {
                        continue;
                    }
                    let sender_pk = PublicKey::from_bytes(&envelope.sender_id).ok();
                    if !state.is_channel {
                        if let Some(pk) = sender_pk {
                            if pk != self.endpoint.id() {
                                state.peers.lock().expect("peers lock poisoned").insert(pk);
                            }
                        }
                    }
                    match decode_payload(&envelope) {
                        Ok(Payload::MlsMessage(mls_bytes)) if !state.is_channel => {
                            if envelope.sender_id == *self.endpoint.id().as_bytes() {
                                continue;
                            }
                            match self.mls.process_incoming(
                                state.topic_id,
                                envelope.sender_id,
                                &mls_bytes,
                            ) {
                                Ok(MlsIncomingOutcome::Application(payload)) => {
                                    self.emit_group_payload(&state, &envelope, payload);
                                }
                                Ok(MlsIncomingOutcome::EpochAdvanced { .. }) => {
                                    self.drain_pending_mls_messages(&state);
                                }
                                Ok(MlsIncomingOutcome::ProposalStored) => {}
                                Err(MlsProcessError::NotInGroup) => {
                                    {
                                        let mut pending = state
                                            .pending_mls
                                            .lock()
                                            .expect("pending_mls lock poisoned");
                                        if pending.len() >= MAX_PENDING_GROUP_MSGS {
                                            pending.pop_front();
                                        }
                                        pending.push_back((envelope, mls_bytes));
                                    }
                                    let me = self.clone();
                                    let st = state.clone();
                                    self.spawn(async move {
                                        let _ = me.request_mls_join(&st, false).await;
                                    });
                                }
                                Err(MlsProcessError::WrongEpoch) => {
                                    let mut pending = state
                                        .pending_mls
                                        .lock()
                                        .expect("pending_mls lock poisoned");
                                    if pending.len() >= MAX_PENDING_GROUP_MSGS {
                                        pending.pop_front();
                                    }
                                    pending.push_back((envelope, mls_bytes));
                                }
                                Err(MlsProcessError::Failed(_)) => {}
                            }
                        }
                        Ok(Payload::GroupEncrypted(enc)) if !state.is_channel => {
                            match self.e2ee.decrypt_group(state.topic_id, envelope.sender_id, &enc)
                            {
                                Ok(payload) => {
                                    self.emit_group_payload(&state, &envelope, payload);
                                }
                                Err(GroupDecryptError::MissingSenderKey) => {
                                    let req_key_id = enc.key_id;
                                    {
                                        let mut pending = state
                                            .pending_encrypted
                                            .lock()
                                            .expect("pending_encrypted lock poisoned");
                                        if pending.len() >= MAX_PENDING_GROUP_MSGS {
                                            pending.pop_front();
                                        }
                                        pending.push_back((envelope, enc));
                                    }
                                    let me = self.clone();
                                    let st = state.clone();
                                    self.spawn(async move {
                                        let _ = me
                                            .broadcast_sender_key_request(&st, Some(req_key_id))
                                            .await;
                                        if let Some(pk) = sender_pk {
                                            let _ =
                                                me.distribute_sender_key_to_peer(&st, pk, false).await;
                                        }
                                    });
                                }
                                Err(GroupDecryptError::Failed(_)) => {}
                            }
                        }
                        Ok(Payload::SenderKeyRequest { .. }) if !state.is_channel => {
                            if let Some(pk) = sender_pk {
                                if pk != self.endpoint.id() {
                                    let me = self.clone();
                                    let st = state.clone();
                                    self.spawn(async move {
                                        let _ =
                                            me.distribute_sender_key_to_peer(&st, pk, true).await;
                                    });
                                }
                            }
                        }
                        Ok(Payload::Text { body, reply_to }) if state.is_channel => {
                            self.emit(ChatEvent::TopicMessageReceived {
                                topic_id: hex_encode(&state.topic_id),
                                msg_id: hex_encode(&envelope.msg_id),
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: None,
                                body,
                                reply_to: reply_to.map(|reply| hex_encode(&reply)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                        }
                        Ok(Payload::TextWithProfile {
                            body,
                            reply_to,
                            sender_name,
                        }) if state.is_channel => {
                            self.emit(ChatEvent::TopicMessageReceived {
                                topic_id: hex_encode(&state.topic_id),
                                msg_id: hex_encode(&envelope.msg_id),
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: sanitize_display_name(sender_name),
                                body,
                                reply_to: reply_to.map(|reply| hex_encode(&reply)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Topic kimliği için paylaşılabilir davet kaydını üretir.
    fn invite_for(&self, topic_id: [u8; 32], is_channel: bool, name: &str) -> TopicInvite {
        let topic_id_hex = hex_encode(&topic_id);
        let owner_id = self.endpoint.id().to_string();
        let kind = if is_channel { "channel" } else { "group" };
        let invite_code = format!(
            "lucide-topic://{topic_id_hex}?peer={owner_id}&kind={kind}&name={}",
            percent_encode(name)
        );
        TopicInvite {
            topic_id: topic_id_hex,
            invite_code,
            owner_id,
            is_channel,
            name: name.to_string(),
        }
    }
}
