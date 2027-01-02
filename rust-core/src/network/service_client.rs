//! Topluluk `lucide-node` servis düğümü istemcisi (`/lucide/names/1`, `/lucide/mailbox/1`).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use iroh::EndpointId;

use crate::e2ee::InnerDmPayload;
use crate::ffi::CoreError;
use crate::identity::hex_encode;
use crate::service_node::{
    mailbox_fetch_signing_bytes, normalize_username, now_ms, MailboxRpcRequest, MailboxRpcResponse,
    NameRecord, NameRpcRequest, NameRpcResponse, UsernameRecordInfo, MAILBOX_ALPN,
    MAILBOX_DEFAULT_TTL_MS, MAX_SERVICE_RPC_BYTES, NAMES_ALPN,
};

use super::{
    decode_payload, parse_endpoint_id, sanitize_display_name, sanitize_reaction_emoji, ChatEvent,
    LucideTransport, Payload, MAX_PAYLOAD,
};

impl LucideTransport {
    /// Faz 6.1: Topluluk `lucide-node` servis düğümü kimliklerini günceller.
    pub(crate) fn set_service_nodes(&self, node_ids: Vec<String>) -> Result<(), CoreError> {
        let mut parsed = Vec::with_capacity(node_ids.len());
        for raw in node_ids {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let id = parse_endpoint_id(trimmed)?;
            if !parsed.contains(&id) {
                parsed.push(id);
            }
        }
        *self
            .service_nodes
            .lock()
            .expect("service_nodes lock poisoned") = parsed;
        Ok(())
    }

    pub(super) fn service_nodes_snapshot(&self) -> Vec<EndpointId> {
        self.service_nodes
            .lock()
            .expect("service_nodes lock poisoned")
            .clone()
    }

    /// Faz 6.1: Benzersiz `@kullanıcıadı` kaydını BLAKE3 PoW + Ed25519 ile üretip
    /// yapılandırılmış servis düğümlerine tescil eder.
    pub(crate) async fn register_username(&self, name: String) -> Result<UsernameRecordInfo, CoreError> {
        let normalized = normalize_username(&name)?;
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Err(CoreError::InvalidConfig(
                "Önce Ayarlar'dan en az bir Lucide Servis Düğümü ekleyin".to_string(),
            ));
        }
        let now = now_ms();
        // Mevcut kaydı kontrol edip sahip bizsek seq+1 ile yenile, başkasıysa reddet.
        let mut next_seq = 1u64;
        if let Some(existing) = self.resolve_username_raw(&normalized).await? {
            if existing.owner_id != *self.endpoint.id().as_bytes() {
                return Err(CoreError::InvalidConfig(format!(
                    "@{normalized} başka bir Account ID tarafından alınmış"
                )));
            }
            next_seq = existing.seq.saturating_add(1);
        }
        let record = NameRecord::mint(&self.signer, &normalized, next_seq, now)?;
        let req_bytes = postcard::to_allocvec(&NameRpcRequest::Register(record.clone()))
            .map_err(|e| CoreError::Network(format!("name rpc encode failed: {e}")))?;

        let mut accepted = 0usize;
        let mut last_err = None;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, NAMES_ALPN),
            )
            .await
            else {
                last_err = Some("Servis düğümüne bağlanılamadı".to_string());
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            match postcard::from_bytes::<NameRpcResponse>(&raw) {
                Ok(NameRpcResponse::Registered(_)) => accepted += 1,
                Ok(NameRpcResponse::AlreadyTaken { .. }) => {
                    return Err(CoreError::InvalidConfig(format!(
                        "@{normalized} başka bir Account ID tarafından alınmış"
                    )));
                }
                Ok(NameRpcResponse::Error(msg)) => last_err = Some(msg),
                _ => {}
            }
        }
        if accepted == 0 {
            return Err(CoreError::Network(
                last_err.unwrap_or_else(|| "Hiçbir servis düğümü kaydı onaylamadı".to_string()),
            ));
        }
        Ok(record.to_info())
    }

    async fn resolve_username_raw(&self, normalized: &str) -> Result<Option<NameRecord>, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Err(CoreError::InvalidConfig(
                "Önce Ayarlar'dan en az bir Lucide Servis Düğümü ekleyin".to_string(),
            ));
        }
        let req_bytes = postcard::to_allocvec(&NameRpcRequest::Resolve {
            name: normalized.to_string(),
        })
        .map_err(|e| CoreError::Network(format!("name resolve encode failed: {e}")))?;

        let now = now_ms();
        let mut best: Option<NameRecord> = None;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, NAMES_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            if let Ok(NameRpcResponse::Resolved(Some(rec))) =
                postcard::from_bytes::<NameRpcResponse>(&raw)
            {
                if rec.name == normalized && rec.verify(now).is_ok() {
                    let take = match &best {
                        None => true,
                        Some(prev) => rec.owner_id == prev.owner_id && rec.seq > prev.seq,
                    };
                    if take {
                        best = Some(rec);
                    }
                }
            }
        }
        Ok(best)
    }

    /// Faz 6.1: `@kullanıcıadı` kaydını servis düğümlerinden sorgular ve Ed25519 + PoW imzasını yerel doğrular.
    pub(crate) async fn resolve_username(
        &self,
        name: String,
    ) -> Result<Option<UsernameRecordInfo>, CoreError> {
        let normalized = normalize_username(&name)?;
        Ok(self
            .resolve_username_raw(&normalized)
            .await?
            .map(|r| r.to_info()))
    }

    /// Faz 6.1: Opak şifreli `EnvelopeV1` zarfını yapılandırılmış servis düğümlerinin posta kutusuna bırakır.
    pub(super) async fn deposit_to_mailbox(
        &self,
        recipient_id: [u8; 32],
        msg_id: [u8; 16],
        frame: Vec<u8>,
    ) -> Result<usize, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Ok(0);
        }
        let req_bytes = postcard::to_allocvec(&MailboxRpcRequest::Deposit {
            recipient_id,
            msg_id,
            ttl_ms: MAILBOX_DEFAULT_TTL_MS,
            frame,
        })
        .map_err(|e| CoreError::Network(format!("mailbox deposit encode failed: {e}")))?;

        let mut stored = 0usize;
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, MAILBOX_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(6), recv.read_to_end(MAX_SERVICE_RPC_BYTES))
                    .await
            else {
                continue;
            };
            if matches!(
                postcard::from_bytes::<MailboxRpcResponse>(&raw),
                Ok(MailboxRpcResponse::Stored)
            ) {
                stored += 1;
            }
        }
        Ok(stored)
    }

    /// Faz 6.1: Yapılandırılmış servis düğümlerinden bu cihaza bırakılan çevrimdışı şifreli
    /// mesajları Ed25519 imzalı `Fetch` isteğiyle çeker, doğrular, çözer ve UI'a iletir.
    pub(crate) async fn sync_mailbox(self: &Arc<Self>) -> Result<u32, CoreError> {
        let nodes = self.service_nodes_snapshot();
        if nodes.is_empty() {
            return Ok(0);
        }
        let my_id = *self.endpoint.id().as_bytes();
        let ts = now_ms();
        let sig = self
            .signer
            .sign(&mailbox_fetch_signing_bytes(&my_id, ts))
            .to_bytes()
            .to_vec();
        let req_bytes = postcard::to_allocvec(&MailboxRpcRequest::Fetch {
            recipient_id: my_id,
            timestamp_ms: ts,
            signature: sig,
        })
        .map_err(|e| CoreError::Network(format!("mailbox fetch encode failed: {e}")))?;

        let mut delivered = 0u32;
        let mut seen_ids = HashSet::new();
        for node_id in nodes {
            let Ok(Ok(conn)) = tokio::time::timeout(
                Duration::from_secs(6),
                self.endpoint.connect(node_id, MAILBOX_ALPN),
            )
            .await
            else {
                continue;
            };
            let Ok((mut send, mut recv)) = conn.open_bi().await else {
                continue;
            };
            if send.write_all(&req_bytes).await.is_err() || send.finish().is_err() {
                continue;
            }
            let Ok(Ok(raw)) =
                tokio::time::timeout(Duration::from_secs(8), recv.read_to_end(MAX_SERVICE_RPC_BYTES * 8))
                    .await
            else {
                continue;
            };
            let Ok(MailboxRpcResponse::Messages(frames)) =
                postcard::from_bytes::<MailboxRpcResponse>(&raw)
            else {
                continue;
            };
            for frame in frames {
                let Ok(envelope) = self.verify_frame(&frame) else {
                    continue;
                };
                if !seen_ids.insert(envelope.msg_id) {
                    continue;
                }
                if let Ok(Payload::EncryptedDm(encrypted)) = decode_payload(&envelope) {
                    match self.e2ee.decrypt_dm(&envelope.sender_id, &encrypted) {
                        Ok(InnerDmPayload::Text {
                            body,
                            reply_to,
                            sender_name,
                        }) => {
                            self.emit(ChatEvent::MessageReceived {
                                sender_id: hex_encode(&envelope.sender_id),
                                sender_name: sanitize_display_name(sender_name),
                                msg_id: hex_encode(&envelope.msg_id),
                                text: body,
                                reply_to: reply_to.map(|id| hex_encode(&id)),
                                timestamp_ms: envelope.timestamp_ms,
                                ttl_sec: envelope.ttl_sec,
                            });
                            delivered = delivered.saturating_add(1);
                        }
                        Ok(InnerDmPayload::ReadReceipt { target_msg_id }) => {
                            self.emit(ChatEvent::ReadReceived {
                                sender_id: hex_encode(&envelope.sender_id),
                                msg_id: hex_encode(&target_msg_id),
                            });
                        }
                        Ok(InnerDmPayload::Reaction {
                            target_msg_id,
                            emoji,
                            remove,
                        }) => {
                            if let Some(emoji) = sanitize_reaction_emoji(&emoji) {
                                self.emit(ChatEvent::ReactionReceived {
                                    topic_id: None,
                                    sender_id: hex_encode(&envelope.sender_id),
                                    target_msg_id: hex_encode(&target_msg_id),
                                    emoji,
                                    remove,
                                });
                            }
                        }
                        Ok(InnerDmPayload::Edit {
                            target_msg_id,
                            new_body,
                        }) => {
                            let trimmed = new_body.trim().to_string();
                            if !trimmed.is_empty() && trimmed.len() <= MAX_PAYLOAD {
                                self.emit(ChatEvent::MessageEdited {
                                    topic_id: None,
                                    sender_id: hex_encode(&envelope.sender_id),
                                    target_msg_id: hex_encode(&target_msg_id),
                                    new_body: trimmed,
                                    edited_at_ms: envelope.timestamp_ms,
                                });
                            }
                        }
                        Ok(InnerDmPayload::Delete { target_msg_id }) => {
                            self.emit(ChatEvent::MessageDeleted {
                                topic_id: None,
                                sender_id: hex_encode(&envelope.sender_id),
                                target_msg_id: hex_encode(&target_msg_id),
                            });
                        }
                        Ok(InnerDmPayload::SenderKeyDistribution {
                            topic_id,
                            key_id,
                            chain_key,
                            iteration,
                        }) if self
                            .e2ee
                            .store_peer_sender_key(
                                topic_id,
                                envelope.sender_id,
                                key_id,
                                chain_key,
                                iteration,
                            )
                            .is_ok() =>
                        {
                            let topic_state = self
                                .topics
                                .lock()
                                .expect("topics lock poisoned")
                                .get(&topic_id)
                                .cloned();
                            if let Some(st) = topic_state {
                                if !st.is_channel {
                                    self.drain_pending_group_messages(&st, envelope.sender_id);
                                }
                            }
                        }
                        Ok(InnerDmPayload::MlsWelcome { topic_id, welcome })
                            if self.mls.join_from_welcome(topic_id, &welcome).is_ok() =>
                        {
                            let topic_state = self
                                .topics
                                .lock()
                                .expect("topics lock poisoned")
                                .get(&topic_id)
                                .cloned();
                            if let Some(st) = topic_state {
                                if !st.is_channel {
                                    self.drain_pending_mls_messages(&st);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(delivered)
    }
}
