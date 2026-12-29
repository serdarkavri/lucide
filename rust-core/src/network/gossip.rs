//! Faz 5.1 + 5.2c: `/lucide/gossip/1` grup/kanal topic yayını, Sender Keys E2EE dağıtımı ve alıcı döngüsü.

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

use super::codec::{
    decode_payload, pad_payload, parse_endpoint_id, percent_encode, sanitize_display_name,
    sanitize_reaction_emoji, unix_ms, EnvelopeV1, Payload, MAX_PAYLOAD, WIRE_VERSION,
};
use super::{ChatEvent, LucideTransport, TopicInvite, DM_ALPN};

/// Faz 5.2c: Anahtarı henüz gelmeden ulaşan şifreli grup mesajlarının azami tampon boyutu.
const MAX_PENDING_GROUP_MSGS: usize = 32;

/// Katılınan bir Grup/Kanal topic'inin canlı durumu.
pub(super) struct TopicState {
    /// 32 bayt gossip topic kimliği.
    topic_id: [u8; 32],
    /// Kanal mı grup mu?
    pub(super) is_channel: bool,
    /// Kanalın tek meşru yayıncısı (grupta bilgi amaçlı).
    owner_id: PublicKey,
    /// Yayın gönderici yarısı (alıcı yarısı kendi görevinde).
    sender: GossipSender,
    /// Grup üyelerinin bilinen kimlikleri (Sender Key dağıtımı için).
    pub(super) peers: Mutex<HashSet<PublicKey>>,
    /// Mevcut gönderici `key_id`'mizi başarıyla ilettiğimiz eşler.
    distributed_to: Mutex<HashMap<PublicKey, u32>>,
    /// Gönderici anahtarı henüz ulaşmadan gelen şifreli grup mesajları.
    pending_encrypted: Mutex<VecDeque<(EnvelopeV1, GroupEncryptedMessage)>>,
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
            let _ = self.e2ee.get_or_create_sender_key(topic_id);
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
        });
        self.topics
            .lock()
            .expect("topics lock poisoned")
            .insert(topic_id, state.clone());
        let me = self.clone();
        let recv_state = state.clone();
        self.spawn(async move { me.topic_recv_task(recv_state, receiver).await });

        if !is_channel {
            let me_init = self.clone();
            let init_state = state.clone();
            self.spawn(async move {
                me_init.ensure_group_keys_distributed(&init_state).await;
                let _ = me_init.broadcast_sender_key_request(&init_state, None).await;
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

    /// Faz 5.2c: Grup için Gönderici Anahtarını yeniler (`key_id` rotation) ve bilinen eşlere hemen dağıtır.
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
                "channels do not use Sender Keys".to_string(),
            ));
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

    /// Faz 5.2c: Belirli bir grup için yerel Sender Key dönemi ve eş anahtar sayısını döndürür.
    pub(crate) fn group_e2ee_info(&self, topic_id_hex: &str) -> Result<GroupE2eeInfo, CoreError> {
        let topic_id = hex_decode::<32>(topic_id_hex.trim())
            .ok_or_else(|| CoreError::Network("invalid topic id".to_string()))?;
        Ok(self.e2ee.group_e2ee_info(topic_id))
    }

    /// Faz 5.1 + 5.2c: Topic'e metin yayını gönderir.
    /// Gruplarda Sender Keys + ChaCha20-Poly1305 ile uçtan uca şifrelenir;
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
        let payload = if state.is_channel {
            match sender_name {
                Some(name) => Payload::TextWithProfile {
                    body: text,
                    reply_to,
                    sender_name: Some(name),
                },
                None => Payload::Text {
                    body: text,
                    reply_to,
                },
            }
        } else {
            // Önce mevcut Sender Key'i bilinen grup üyelerine 1-1 PQ-Hibrit DM ile dağıt,
            // ardından mesajı şifreleyip zinciri ilerlet.
            self.ensure_group_keys_distributed(&state).await;
            let inner = InnerGroupPayload::Text {
                body: text,
                reply_to,
                sender_name,
            };
            let encrypted = self.e2ee.encrypt_group(topic_id, &inner)?;
            Payload::GroupEncrypted(encrypted)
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
        Ok(hex_encode(&msg_id))
    }

    /// Faz 7.1: Grup E2EE (Sender Keys) üzerinden şifreli kontrol çerçevesi yayınlar.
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
        self.ensure_group_keys_distributed(&state).await;
        let encrypted = self.e2ee.encrypt_group(topic_id, &inner)?;
        let payload_bytes = postcard::to_allocvec(&Payload::GroupEncrypted(encrypted))
            .map_err(|error| CoreError::Network(format!("payload encode failed: {error}")))?;
        let envelope = EnvelopeV1 {
            version: WIRE_VERSION,
            msg_id: uuid::Uuid::now_v7().into_bytes(),
            sender_id: *self.endpoint.id().as_bytes(),
            recipient_id: topic_id,
            timestamp_ms: unix_ms(),
            ttl_sec: 0,
            padded_payload: pad_payload(&payload_bytes)?,
        };
        let frame = self.seal_frame(&envelope)?;
        state
            .sender
            .broadcast(Bytes::from(frame))
            .await
            .map_err(|error| CoreError::Network(format!("topic broadcast failed: {error}")))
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

    /// Gelen Sender Key sonrası tamponda bekleyen şifreli grup mesajlarını çözüp UI'a iletir.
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
    /// olayına çevirir. Gruplarda Sender Keys E2EE zorunludur; kanallarda
    /// yalnızca owner imzalı zarflar kabul edilir.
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
                        let me = self.clone();
                        let st = state.clone();
                        self.spawn(async move {
                            let _ = me.distribute_sender_key_to_peer(&st, peer, false).await;
                            let _ = me.broadcast_sender_key_request(&st, None).await;
                        });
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
