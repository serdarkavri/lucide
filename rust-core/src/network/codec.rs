//! Wire formatı (`EnvelopeV1`, `Payload`), sabit kova padding, Ed25519 zarf imzalama/doğrulama ve davet/giriş yardımcıları.

use iroh::{EndpointId, PublicKey};

use crate::e2ee::{EncryptedMessage, GroupEncryptedMessage, PreKeyBundle};
use crate::ffi::CoreError;
use crate::identity::{hex_decode, hex_encode};

use super::{LucideTransport, TopicInvite};

/// Wire format version implemented by this module.
pub(super) const WIRE_VERSION: u8 = 1;
/// Fixed padding buckets in bytes (`docs/PROTOCOL.md` §3).
const PADDING_BUCKETS: [usize; 3] = [1024, 4096, 16384];
/// Largest bucket + header slack + 64 B Ed25519 signature.
pub(super) const MAX_FRAME: usize = 16_384 + 512 + 64;
/// Ed25519 signature length in bytes.
const SIGNATURE_LEN: usize = 64;
/// Largest accepted plaintext payload before padding.
pub(super) const MAX_PAYLOAD: usize = 16_384;

/// Postcard wire zarfları (imza hariç; imza bu yapının serileştirilmiş
/// baytlarının üzerine eklenir).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct EnvelopeV1 {
    pub(super) version: u8,
    pub(super) msg_id: [u8; 16],
    pub(super) sender_id: [u8; 32],
    pub(super) recipient_id: [u8; 32],
    pub(super) timestamp_ms: u64,
    pub(super) ttl_sec: u32,
    pub(super) padded_payload: Vec<u8>,
}

/// Zarf yükü (Faz 4.1: QUIC TLS şifrelemesi içinde; E2EE Faz 4.2'de eklenir).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) enum Payload {
    Text {
        body: String,
        reply_to: Option<[u8; 16]>,
    },
    DeliveryAck {
        target_msg_id: [u8; 16],
    },
    ReadReceipt {
        target_msg_id: [u8; 16],
    },
    /// Geriye dönük uyumlu profilli metin yükü (Ed25519 imzalı zarf içinde taşınır).
    TextWithProfile {
        body: String,
        reply_to: Option<[u8; 16]>,
        sender_name: Option<String>,
    },
    /// Kişi eklerken karşı cihazın imzalı görünen adını canlı sorgular.
    ProfileRequest,
    /// `ProfileRequest` yanıtı: karşı cihazın mevcut görünen adı.
    ProfileResponse {
        display_name: Option<String>,
    },
    /// Faz 4.2: Eşin X25519 + ML-KEM-768 açık anahtar paketini canlı ister.
    PreKeyRequest,
    /// Faz 4.2: `PreKeyRequest` yanıtı (Ed25519 imzalı zarf içinde taşınır).
    PreKeyBundle(PreKeyBundle),
    /// Faz 4.2: PQ-Hibrit + Double Ratchet ile uçtan uca şifrelenmiş 1-1 DM çerçevesi.
    EncryptedDm(EncryptedMessage),
    /// Faz 5.2c: Sender Keys ile uçtan uca şifrelenmiş grup mesajı (`/lucide/gossip/1`).
    GroupEncrypted(GroupEncryptedMessage),
    /// Faz 5.2c: Eksik veya yenilenmiş Sender Key isteği (`/lucide/gossip/1`).
    SenderKeyRequest { key_id: Option<u32> },
    /// Oturum senkronu bozulduğunda (örn. eş yeniden kurulduğunda) yeni PQ-Hibrit el sıkışma ister.
    SessionReset,
    /// Faz 13: RFC 9420 MLS PrivateMessage (ApplicationMessage / Commit / Proposal) (`/lucide/gossip/1`).
    MlsMessage(Vec<u8>),
}

impl LucideTransport {
    /// İmzalı çerçeveyi üretir: `postcard(envelope) || Ed25519 imza`.
    pub(super) fn seal_frame(&self, envelope: &EnvelopeV1) -> Result<Vec<u8>, CoreError> {
        let mut frame = postcard::to_allocvec(envelope)
            .map_err(|error| CoreError::Network(format!("envelope encode failed: {error}")))?;
        let signature = self.signer.sign(&frame);
        frame.extend_from_slice(&signature.to_bytes());
        Ok(frame)
    }

    /// Çerçeveyi doğrular: sürüm, alıcı, gönderici imzası.
    pub(super) fn verify_frame(&self, frame: &[u8]) -> Result<EnvelopeV1, CoreError> {
        self.verify_frame_for(frame, *self.endpoint.id().as_bytes())
    }

    /// Topic yayın çerçevesini doğrular: alıcı alanı topic kimliği olmalıdır.
    pub(super) fn verify_topic_frame(&self, frame: &[u8], topic_id: &[u8; 32]) -> Result<EnvelopeV1, CoreError> {
        self.verify_frame_for(frame, *topic_id)
    }

    /// Ortak çerçeve doğrulaması: boyut, wire sürümü, beklenen alıcı, Ed25519 imza.
    fn verify_frame_for(&self, frame: &[u8], expected_recipient: [u8; 32]) -> Result<EnvelopeV1, CoreError> {
        if frame.len() <= SIGNATURE_LEN || frame.len() > MAX_FRAME {
            return Err(CoreError::Network("invalid frame size".to_string()));
        }
        let (body, signature_bytes) = frame.split_at(frame.len() - SIGNATURE_LEN);
        let signature_bytes: &[u8; SIGNATURE_LEN] = signature_bytes
            .try_into()
            .map_err(|_| CoreError::Network("invalid signature size".to_string()))?;
        let signature = iroh::Signature::from_bytes(signature_bytes);
        let envelope: EnvelopeV1 = postcard::from_bytes(body)
            .map_err(|_| CoreError::Network("envelope decode failed".to_string()))?;
        if envelope.version != WIRE_VERSION {
            return Err(CoreError::Network(format!(
                "unsupported wire version {}",
                envelope.version
            )));
        }
        if envelope.recipient_id != expected_recipient {
            return Err(CoreError::Network("wrong recipient".to_string()));
        }
        let sender = PublicKey::from_bytes(&envelope.sender_id)
            .map_err(|error| CoreError::Network(format!("invalid sender id: {error}")))?;
        sender
            .verify(body, &signature)
            .map_err(|_| CoreError::Network("invalid signature".to_string()))?;
        Ok(envelope)
    }
}

pub(super) fn sanitize_file_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let cleaned = cleaned.trim_matches('.');
    if cleaned.is_empty() {
        "file.bin".to_string()
    } else {
        cleaned.to_string()
    }
}

pub(super) fn sanitize_reaction_emoji(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return None;
    }
    Some(trimmed.to_string())
}

/// Görünen adı temizler (`@` önekini atar, kontrol karakterlerini siler, en fazla 24 karakter).
pub(super) fn sanitize_display_name(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let trimmed = raw.trim().trim_start_matches('@').trim();
    let cleaned: String = trimmed
        .chars()
        .filter(|ch| !ch.is_control())
        .take(24)
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// 64 hex Account ID'yi `iroh` eş kimliğine çevirir.
pub(super) fn parse_endpoint_id(peer_id: &str) -> Result<EndpointId, CoreError> {
    let bytes = hex_decode::<32>(peer_id.trim()).ok_or_else(|| {
        CoreError::Network(format!("invalid account id: {peer_id}"))
    })?;
    PublicKey::from_bytes(&bytes)
        .map_err(|error| CoreError::Network(format!("invalid account id: {error}")))
}

/// Yükü en yakın sabit kovaya (1024 / 4096 / 16384 B) sıfırlarla doldurur.
pub(super) fn pad_payload(payload: &[u8]) -> Result<Vec<u8>, CoreError> {
    let bucket = PADDING_BUCKETS
        .iter()
        .copied()
        .find(|bucket| payload.len() <= *bucket)
        .ok_or_else(|| CoreError::Network("payload exceeds maximum size".to_string()))?;
    let mut padded = Vec::with_capacity(bucket);
    padded.extend_from_slice(payload);
    padded.resize(bucket, 0);
    Ok(padded)
}

/// Doldurulmuş zarf yükünü açar (sonundaki sıfır dolgu kabul edilir).
pub(super) fn decode_payload(envelope: &EnvelopeV1) -> Result<Payload, CoreError> {
    let padded_len = envelope.padded_payload.len();
    if !PADDING_BUCKETS.contains(&padded_len) {
        return Err(CoreError::Network("invalid padding bucket".to_string()));
    }
    let (payload, _remainder) =
        postcard::take_from_bytes::<Payload>(&envelope.padded_payload)
            .map_err(|_| CoreError::Network("payload decode failed".to_string()))?;
    Ok(payload)
}

/// UTC milisaniye.
pub(super) fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Tek satırlık UI gösterimi için tanı metnini kısaltır (UTF-8 güvenli).
pub(super) fn short_diagnostic(error: &str) -> String {
    let error = error.replace('\n', " ").trim().to_string();
    match error.char_indices().nth(120) {
        Some((index, _)) => format!("{}…", &error[..index]),
        None => error,
    }
}

/// `lucide-topic://<topic_hex>?peer=<owner>&kind=group|channel&name=<url_encoded>`
/// davet kodunu doğrular ve çözümler (Faz 5.1).
pub(crate) fn parse_topic_invite(code: &str) -> Result<TopicInvite, CoreError> {
    let invalid = || CoreError::InvalidConfig("invalid topic invite code".to_string());
    let rest = code.trim().strip_prefix("lucide-topic://").ok_or_else(invalid)?;
    let (topic_id_hex, query) = rest.split_once('?').ok_or_else(invalid)?;
    let topic_id = hex_decode::<32>(topic_id_hex).ok_or_else(invalid)?;

    let mut peer: Option<&str> = None;
    let mut kind: Option<&str> = None;
    let mut name: Option<&str> = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').ok_or_else(invalid)?;
        match key {
            "peer" => peer = Some(value),
            "kind" => kind = Some(value),
            "name" => name = Some(value),
            _ => {}
        }
    }
    let owner_bytes = hex_decode::<32>(peer.ok_or_else(invalid)?).ok_or_else(invalid)?;
    PublicKey::from_bytes(&owner_bytes).map_err(|_| invalid())?;
    let is_channel = match kind.ok_or_else(invalid)? {
        "channel" => true,
        "group" => false,
        _ => return Err(invalid()),
    };
    let name = percent_decode(name.ok_or_else(invalid)?)?;
    if name.is_empty() {
        return Err(invalid());
    }

    Ok(TopicInvite {
        topic_id: hex_encode(&topic_id),
        invite_code: code.trim().to_string(),
        owner_id: hex_encode(&owner_bytes),
        is_channel,
        name,
    })
}

/// RFC 3986 unreserved karakterleri dışındaki baytları `%XX` olarak kodlar.
pub(super) fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `%XX` (ve form uyumluluğu için `+`) kodlarını UTF-8 metne çözer.
fn percent_decode(input: &str) -> Result<String, CoreError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err(CoreError::InvalidConfig(
                        "invalid percent-encoding in invite name".to_string(),
                    ));
                }
                let hex = &input[index + 1..index + 3];
                let byte = u8::from_str_radix(hex, 16).map_err(|_| {
                    CoreError::InvalidConfig("invalid percent-encoding in invite name".to_string())
                })?;
                out.push(byte);
                index += 3;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| {
        CoreError::InvalidConfig("invite name is not valid UTF-8".to_string())
    })
}
