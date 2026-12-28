//! Faz 5.2b: `/lucide/blobs/1` BLAKE3 + ChaCha20-Poly1305 şifreli medya ve sesli not transferi.

use std::fs;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::{EndpointAddr, EndpointId};
use zeroize::Zeroizing;

use crate::e2ee::InnerDmPayload;
use crate::ffi::CoreError;
use crate::identity::hex_encode;

use super::codec::{parse_endpoint_id, sanitize_file_name};
use super::{ChatEvent, LucideTransport, BLOBS_ALPN, DM_ALPN};

/// Maximum encrypted media/file attachment size (16 MiB).
const MAX_BLOB_SIZE: usize = 16 * 1024 * 1024;

impl LucideTransport {
    /// Faz 5.2b: Dosyayı ChaCha20-Poly1305 ile şifreleyip BLAKE3 adresiyle kaydeder,
    /// anahtarı PQ-Hibrit DM içinden gönderir ve alıcının `/lucide/blobs/1` çekimini + ACK'ini bekler.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn send_blob(
        self: &Arc<Self>,
        peer_id: &str,
        file_path: &str,
        file_name: String,
        mime: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        let peer = parse_endpoint_id(peer_id)?;
        self.send_blob_to(
            EndpointAddr::new(peer),
            peer,
            file_path,
            file_name,
            mime,
            duration_ms,
            waveform,
            caption,
            reply_to,
            ttl_sec,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn send_blob_to(
        self: &Arc<Self>,
        addr: EndpointAddr,
        peer: EndpointId,
        file_path: &str,
        file_name: String,
        mime: String,
        duration_ms: u32,
        waveform: Vec<u8>,
        caption: String,
        reply_to: Option<[u8; 16]>,
        ttl_sec: u32,
    ) -> Result<String, CoreError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CoreError::Network("transport is closed".to_string()));
        }
        if peer == self.endpoint.id() {
            return Err(CoreError::Network(
                "cannot send media to your own account id".to_string(),
            ));
        }
        let plaintext = Zeroizing::new(
            fs::read(file_path)
                .map_err(|error| CoreError::InvalidConfig(format!("cannot read file: {error}")))?,
        );
        if plaintext.is_empty() {
            return Err(CoreError::InvalidConfig("file is empty".to_string()));
        }
        if plaintext.len() > MAX_BLOB_SIZE {
            return Err(CoreError::InvalidConfig(format!(
                "file exceeds maximum size of {} MB",
                MAX_BLOB_SIZE / (1024 * 1024)
            )));
        }
        let size_bytes = plaintext.len() as u64;
        let mut blob_key = Zeroizing::new([0u8; 32]);
        let mut blob_nonce = [0u8; 12];
        getrandom::fill(blob_key.as_mut())
            .map_err(|error| CoreError::Crypto(format!("blob key rng failed: {error}")))?;
        getrandom::fill(&mut blob_nonce)
            .map_err(|error| CoreError::Crypto(format!("blob nonce rng failed: {error}")))?;
        let cipher = ChaCha20Poly1305::new_from_slice(&blob_key[..])
            .map_err(|_| CoreError::Crypto("blob cipher init failed".to_string()))?;
        let ciphertext = cipher
            .encrypt(&Nonce::from(blob_nonce), plaintext.as_slice())
            .map_err(|_| CoreError::Crypto("blob encryption failed".to_string()))?;
        let blob_hash = *blake3::hash(&ciphertext).as_bytes();
        self.store_encrypted_blob(&blob_hash, &ciphertext)?;

        let peer_bytes = *peer.as_bytes();
        let conn = self.endpoint.connect(addr, DM_ALPN).await.map_err(|error| {
            CoreError::Network(format!("peer unreachable: {error}"))
        })?;
        self.ensure_conn_task(&conn, peer);

        if !self.e2ee.has_session(&peer_bytes) {
            let bundle = self.fetch_prekey_bundle_on_conn(&conn, peer).await?;
            self.e2ee.ensure_outbound_session(peer_bytes, bundle)?;
        }

        let msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
        let sender_name = self
            .display_name
            .lock()
            .expect("display_name lock poisoned")
            .clone();
        let safe_name = sanitize_file_name(&file_name);
        let safe_mime = if mime.trim().is_empty() {
            "application/octet-stream".to_string()
        } else {
            mime.trim().chars().take(128).collect()
        };
        let safe_waveform: Vec<u8> = waveform.into_iter().take(48).collect();
        let inner = InnerDmPayload::Attachment {
            blob_hash,
            blob_key: *blob_key,
            blob_nonce,
            size_bytes,
            mime: safe_mime,
            file_name: safe_name,
            duration_ms,
            waveform: safe_waveform,
            caption: caption.chars().take(2000).collect(),
            reply_to,
            sender_name,
        };
        self.send_encrypted_dm_with_ack(&conn, peer, msg_id, ttl_sec, &inner, None)
            .await?;
        let msg_id_hex = hex_encode(&msg_id);
        self.emit(ChatEvent::AckReceived {
            msg_id: msg_id_hex.clone(),
            delivered: true,
        });
        Ok(msg_id_hex)
    }

    fn store_encrypted_blob(&self, hash: &[u8; 32], ciphertext: &[u8]) -> Result<(), CoreError> {
        if let Some(dir) = &self.data_dir {
            let blobs_dir = dir.join("blobs");
            fs::create_dir_all(&blobs_dir)
                .map_err(|error| CoreError::Network(format!("blob dir error: {error}")))?;
            let path = blobs_dir.join(format!("{}.bin", hex_encode(hash)));
            let tmp = blobs_dir.join(format!("{}.bin.tmp", hex_encode(hash)));
            fs::write(&tmp, ciphertext)
                .map_err(|error| CoreError::Network(format!("blob write error: {error}")))?;
            fs::rename(&tmp, &path)
                .map_err(|error| CoreError::Network(format!("blob rename error: {error}")))?;
        } else {
            self.ephemeral_blobs
                .lock()
                .expect("blobs lock poisoned")
                .insert(*hash, ciphertext.to_vec());
        }
        Ok(())
    }

    fn load_encrypted_blob(&self, hash: &[u8; 32]) -> Option<Vec<u8>> {
        if let Some(dir) = &self.data_dir {
            let path = dir.join("blobs").join(format!("{}.bin", hex_encode(hash)));
            fs::read(path).ok()
        } else {
            self.ephemeral_blobs
                .lock()
                .expect("blobs lock poisoned")
                .get(hash)
                .cloned()
        }
    }

    pub(super) async fn fetch_and_decrypt_blob(
        self: &Arc<Self>,
        remote: EndpointId,
        msg_id: &[u8; 16],
        blob_hash: &[u8; 32],
        blob_key: &[u8; 32],
        blob_nonce: &[u8; 12],
        file_name: &str,
    ) -> Result<String, CoreError> {
        let conn = self
            .endpoint
            .connect(EndpointAddr::new(remote), BLOBS_ALPN)
            .await
            .map_err(|error| CoreError::Network(format!("blob connect failed: {error}")))?;
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|error| CoreError::Network(format!("blob stream failed: {error}")))?;
        send.write_all(blob_hash)
            .await
            .map_err(|error| CoreError::Network(format!("blob request failed: {error}")))?;
        send.finish()
            .map_err(|error| CoreError::Network(format!("blob req finish failed: {error}")))?;

        let mut len_buf = [0u8; 4];
        recv.read_exact(&mut len_buf)
            .await
            .map_err(|error| CoreError::Network(format!("blob header read failed: {error}")))?;
        let expected_len = u32::from_be_bytes(len_buf) as usize;
        if expected_len == 0 || expected_len > MAX_BLOB_SIZE + 64 {
            return Err(CoreError::Network("invalid blob length".to_string()));
        }
        let ciphertext = recv
            .read_to_end(MAX_BLOB_SIZE + 64)
            .await
            .map_err(|error| CoreError::Network(format!("blob download failed: {error}")))?;
        if ciphertext.len() != expected_len {
            return Err(CoreError::Network("truncated blob payload".to_string()));
        }
        if blake3::hash(&ciphertext).as_bytes() != blob_hash {
            return Err(CoreError::Crypto("BLAKE3 blob integrity check failed".to_string()));
        }
        let cipher = ChaCha20Poly1305::new_from_slice(blob_key)
            .map_err(|_| CoreError::Crypto("blob decrypt cipher init failed".to_string()))?;
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(&Nonce::from(*blob_nonce), ciphertext.as_slice())
                .map_err(|_| CoreError::Crypto("blob decryption authentication failed".to_string()))?,
        );
        let media_dir = self
            .data_dir
            .as_ref()
            .map(|d| d.join("media"))
            .unwrap_or_else(|| std::env::temp_dir().join("lucide_media"));
        fs::create_dir_all(&media_dir)
            .map_err(|error| CoreError::Network(format!("media dir error: {error}")))?;
        let out_name = format!("{}_{}", hex_encode(msg_id), sanitize_file_name(file_name));
        let out_path = media_dir.join(out_name);
        fs::write(&out_path, plaintext.as_slice())
            .map_err(|error| CoreError::Network(format!("media write error: {error}")))?;
        Ok(out_path.to_string_lossy().to_string())
    }

    async fn handle_blob_stream(self: Arc<Self>, mut send: SendStream, mut recv: RecvStream) {
        let mut hash = [0u8; 32];
        if recv.read_exact(&mut hash).await.is_err() {
            return;
        }
        let Some(ciphertext) = self.load_encrypted_blob(&hash) else {
            let _ = send.write_all(&0u32.to_be_bytes()).await;
            let _ = send.finish();
            return;
        };
        let len = ciphertext.len() as u32;
        if send.write_all(&len.to_be_bytes()).await.is_ok() {
            let _ = send.write_all(&ciphertext).await;
        }
        let _ = send.finish();
    }
}

/// Faz 5.2b: `/lucide/blobs/1` QUIC protokol işleyicisi (BLAKE3 şifreli blob sunumu).
pub(super) struct BlobProtocolHandler(pub(super) Arc<LucideTransport>);

impl std::fmt::Debug for BlobProtocolHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlobProtocolHandler")
    }
}

impl ProtocolHandler for BlobProtocolHandler {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let transport = self.0.clone();
        self.0.spawn(async move {
            while let Ok((send, recv)) = connection.accept_bi().await {
                let me = transport.clone();
                transport.spawn(async move { me.handle_blob_stream(send, recv).await });
            }
        });
        Ok(())
    }
}
