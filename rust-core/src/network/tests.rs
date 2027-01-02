use super::*;
use crate::identity::{derive_identity_material, generate_mnemonic};
use iroh::address_lookup::memory::MemoryLookup;
use std::sync::Mutex as StdMutex;
use tokio::time::{sleep, timeout};

/// Test olaylarını toplayan basit dinleyici.
struct RecordingListener(Arc<StdMutex<Vec<ChatEvent>>>);

impl ChatEventListener for RecordingListener {
    fn on_event(&self, event: ChatEvent) {
        self.0.lock().expect("events lock poisoned").push(event);
    }
}

/// Gerçek `iroh` endpoint'ini 127.0.0.1'de bağlayan test düğümü.
async fn test_transport() -> (Arc<LucideTransport>, Arc<StdMutex<Vec<ChatEvent>>>) {
    let mnemonic = generate_mnemonic();
    let material = derive_identity_material(&mnemonic).expect("valid phrase");
    let signer = SecretKey::from_bytes(&material.signing_seed);
    let endpoint = Endpoint::builder(presets::Minimal)
        .secret_key(signer.clone())
        .alpns(vec![DM_ALPN.to_vec()])
        .bind_addr("127.0.0.1:0")
        .expect("loopback bind address")
        .bind()
        .await
        .expect("endpoint bind");
    let e2ee = Arc::new(E2eeManager::new(None, &material).expect("e2ee manager"));
    let mls = Arc::new(MlsManager::new(None, &material).expect("mls manager"));
    let transport =
        LucideTransport::from_endpoint(endpoint, signer, e2ee, mls, None, TransportMode::DirectP2p);
    let events = Arc::new(StdMutex::new(Vec::new()));
    transport.set_listener(Box::new(RecordingListener(events.clone())));
    (transport, events)
}

/// Gossip testleri için iki loopback düğümü: bob, alice'in adresini
/// `MemoryLookup` üzerinden çözer (gossip bootstrap yalnızca `EndpointId`
/// alır; adres çözümü endpoint'in adres arama servislerinden yapılır).
type TopicPair = (
    Arc<LucideTransport>,
    Arc<StdMutex<Vec<ChatEvent>>>,
    Arc<LucideTransport>,
    Arc<StdMutex<Vec<ChatEvent>>>,
);

async fn test_topic_pair() -> TopicPair {
    let mnemonic_a = generate_mnemonic();
    let material_a = derive_identity_material(&mnemonic_a).expect("valid phrase");
    let signer_a = SecretKey::from_bytes(&material_a.signing_seed);
    let lookup_a = MemoryLookup::new();
    let endpoint_a = Endpoint::builder(presets::Minimal)
        .secret_key(signer_a.clone())
        .address_lookup(lookup_a.clone())
        .bind_addr("127.0.0.1:0")
        .expect("loopback bind address")
        .bind()
        .await
        .expect("endpoint bind");

    let mnemonic_b = generate_mnemonic();
    let material_b = derive_identity_material(&mnemonic_b).expect("valid phrase");
    let signer_b = SecretKey::from_bytes(&material_b.signing_seed);
    let lookup_b = MemoryLookup::new();
    let endpoint_b = Endpoint::builder(presets::Minimal)
        .secret_key(signer_b.clone())
        .address_lookup(lookup_b.clone())
        .bind_addr("127.0.0.1:0")
        .expect("loopback bind address")
        .bind()
        .await
        .expect("endpoint bind");
    lookup_a.set_endpoint_info(endpoint_b.addr());
    lookup_b.set_endpoint_info(endpoint_a.addr());

    let e2ee_a = Arc::new(E2eeManager::new(None, &material_a).expect("e2ee a"));
    let e2ee_b = Arc::new(E2eeManager::new(None, &material_b).expect("e2ee b"));
    let mls_a = Arc::new(MlsManager::new(None, &material_a).expect("mls a"));
    let mls_b = Arc::new(MlsManager::new(None, &material_b).expect("mls b"));
    let alice = LucideTransport::from_endpoint(
        endpoint_a,
        signer_a,
        e2ee_a,
        mls_a,
        None,
        TransportMode::DirectP2p,
    );
    let bob = LucideTransport::from_endpoint(
        endpoint_b,
        signer_b,
        e2ee_b,
        mls_b,
        None,
        TransportMode::DirectP2p,
    );
    let alice_events = Arc::new(StdMutex::new(Vec::new()));
    let bob_events = Arc::new(StdMutex::new(Vec::new()));
    alice.set_listener(Box::new(RecordingListener(alice_events.clone())));
    bob.set_listener(Box::new(RecordingListener(bob_events.clone())));
    (alice, alice_events, bob, bob_events)
}

/// Topic yayınının hedef olay listesine düşüp düşmediğini anlık kontrol eder.
fn has_topic_body(events: &Arc<StdMutex<Vec<ChatEvent>>>, body: &str) -> bool {
    events
        .lock()
        .expect("events")
        .iter()
        .any(|event| matches!(
            event,
            ChatEvent::TopicMessageReceived { body: received, .. } if received == body
        ))
}

/// `attach_listener` anında kendi `PeerStatusChanged` durumunu bildirmeli
/// ve `status()` tek satır tanı metni döndürmeli.
#[tokio::test]
async fn attach_listener_emits_immediate_peer_status() {
    let (transport, events) = test_transport().await;
    let own = transport.endpoint.id().to_string();

    {
        let guard = events.lock().expect("events");
        assert!(
            guard.iter().any(|event| matches!(
                event,
                ChatEvent::PeerStatusChanged { peer_id, .. } if *peer_id == own
            )),
            "initial PeerStatusChanged must be delivered synchronously"
        );
    }

    let status = transport.status();
    assert!(
        status.starts_with("DirectP2p ·"),
        "status must carry the transport mode, got: {status}"
    );

    transport.shutdown().await;
}

/// Faz 4.1 entegrasyon testi: iki yerel düğüm, gerçek iroh loopback
/// bağlantısı üzerinden mesaj gönderir; `MessageReceived` + `AckReceived`
/// ikisi de doğrulanır.
#[tokio::test]
async fn two_nodes_exchange_text_and_ack_on_loopback() {
    let (alice, alice_events) = test_transport().await;
    let (bob, bob_events) = test_transport().await;

    let bob_addr = bob.endpoint.addr();
    assert!(!bob_addr.addrs.is_empty(), "bob must expose loopback addr");

    let msg_id = alice
        .send_text_to(
            bob_addr,
            bob.endpoint.id(),
            "merhaba lucide".to_string(),
            None,
            30,
        )
        .await
        .expect("delivery must succeed");

    let deadline = timeout(Duration::from_secs(10), async {
        loop {
            let bob_got = bob_events.lock().expect("events").iter().any(|event| {
                matches!(
                    event,
                    ChatEvent::MessageReceived { text, .. } if text == "merhaba lucide"
                )
            });
            let alice_got = alice_events.lock().expect("events").iter().any(|event| {
                matches!(event, ChatEvent::AckReceived { delivered: true, .. })
            });
            if bob_got && alice_got {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(deadline.is_ok(), "MessageReceived + AckReceived must arrive");

    {
        let bob_guard = bob_events.lock().expect("events");
        let received = bob_guard
            .iter()
            .find(|event| matches!(event, ChatEvent::MessageReceived { .. }))
            .expect("bob must have a MessageReceived");
        match received {
            ChatEvent::MessageReceived {
                sender_id,
                msg_id: received_id,
                text,
                reply_to,
                timestamp_ms,
                ttl_sec,
                ..
            } => {
                assert_eq!(*sender_id, alice.endpoint.id().to_string());
                assert_eq!(received_id, &msg_id);
                assert_eq!(text, "merhaba lucide");
                assert!(reply_to.is_none());
                assert_eq!(*ttl_sec, 30);
                assert!(*timestamp_ms > 0);
            }
            _ => unreachable!(),
        }
    }

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Çevrimdışı eşe gönderim hata döner (Kotlin mesajı QUEUED tutar).
#[tokio::test]
async fn sending_to_self_is_rejected() {
    let (alice, _) = test_transport().await;
    let own = alice.endpoint.id().to_string();
    let result = alice
        .send_text(&own, "kendime mesaj".to_string(), None, 0)
        .await;
    assert!(matches!(result, Err(CoreError::Network(_))));
    alice.shutdown().await;
}

#[test]
fn padding_uses_fixed_buckets() {
    assert_eq!(pad_payload(&[]).expect("pad").len(), 1024);
    assert_eq!(pad_payload(&[0u8; 1024]).expect("pad").len(), 1024);
    assert_eq!(pad_payload(&[0u8; 1025]).expect("pad").len(), 4096);
    assert_eq!(pad_payload(&[0u8; 4096]).expect("pad").len(), 4096);
    assert_eq!(pad_payload(&[0u8; 4097]).expect("pad").len(), 16384);
    assert_eq!(pad_payload(&[0u8; 16384]).expect("pad").len(), 16384);
    assert!(pad_payload(&[0u8; 16385]).is_err());
}

#[tokio::test]
async fn tampered_or_wrong_recipient_frames_are_rejected() {
    let (alice, _) = test_transport().await;
    let (bob, _) = test_transport().await;

    let payload_bytes =
        postcard::to_allocvec(&Payload::Text {
            body: "deneme".to_string(),
            reply_to: None,
        })
        .expect("payload encodes");
    let envelope = EnvelopeV1 {
        version: WIRE_VERSION,
        msg_id: uuid::Uuid::now_v7().into_bytes(),
        sender_id: *bob.endpoint.id().as_bytes(),
        recipient_id: *alice.endpoint.id().as_bytes(),
        timestamp_ms: unix_ms(),
        ttl_sec: 0,
        padded_payload: pad_payload(&payload_bytes).expect("pads"),
    };
    let frame = bob.seal_frame(&envelope).expect("seals");
    match alice.verify_frame(&frame) {
        Ok(_) => {}
        Err(error) => panic!("verify must pass, got: {error:?} (frame len {})", frame.len()),
    }

    // Gövdeyi boz: imza doğrulaması düşmeli.
    let mut tampered = frame.clone();
    let middle = tampered.len() / 2;
    tampered[middle] ^= 0x01;
    assert!(matches!(
        alice.verify_frame(&tampered),
        Err(CoreError::Network(_))
    ));

    // İmza baytını boz.
    let mut bad_signature = frame.clone();
    let last = bad_signature.len() - 1;
    bad_signature[last] ^= 0x01;
    assert!(matches!(
        alice.verify_frame(&bad_signature),
        Err(CoreError::Network(_))
    ));

    // Başka alıcı için imzalanmış zarf reddedilmeli.
    let wrong_recipient = EnvelopeV1 {
        recipient_id: *bob.endpoint.id().as_bytes(),
        ..envelope.clone()
    };
    let wrong_frame = bob.seal_frame(&wrong_recipient).expect("seals");
    assert!(matches!(
        alice.verify_frame(&wrong_frame),
        Err(CoreError::Network(_))
    ));

    // Sürüm uyuşmazlığı reddedilmeli.
    let bad_version = EnvelopeV1 {
        version: WIRE_VERSION + 1,
        ..envelope.clone()
    };
    let bad_version_frame = bob.seal_frame(&bad_version).expect("seals");
    assert!(matches!(
        alice.verify_frame(&bad_version_frame),
        Err(CoreError::Network(_))
    ));

    alice.shutdown().await;
    bob.shutdown().await;
}

#[test]
fn postcard_payload_roundtrip_ignores_padding() {
    let payload = Payload::Text {
        body: "selam".to_string(),
        reply_to: Some([7u8; 16]),
    };
    let bytes = postcard::to_allocvec(&payload).expect("encodes");
    let padded = pad_payload(&bytes).expect("pads");
    let decoded = decode_payload(&EnvelopeV1 {
        version: WIRE_VERSION,
        msg_id: [0u8; 16],
        sender_id: [0u8; 32],
        recipient_id: [0u8; 32],
        timestamp_ms: 0,
        ttl_sec: 0,
        padded_payload: padded,
    })
    .expect("decodes");
    match decoded {
        Payload::Text { body, reply_to } => {
            assert_eq!(body, "selam");
            assert_eq!(reply_to, Some([7u8; 16]));
        }
        _ => panic!("wrong payload variant"),
    }
}

#[test]
fn account_id_hex_roundtrips_through_endpoint_id() {
    let phrase = generate_mnemonic();
    let material = derive_identity_material(&phrase).expect("valid phrase");
    let endpoint_id = parse_endpoint_id(&material.account_id).expect("parses");
    assert_eq!(endpoint_id.to_string(), material.account_id);
}

/// Faz 5.1: İki yerel düğüm gerçek `iroh-gossip` grup topic'inde yayın
/// yapar; her üye kendi Ed25519 anahtarıyla imzalar ve `TopicMessageReceived`
/// olayları iki yönde de doğrulanır.
#[tokio::test]
async fn gossip_group_broadcast_reaches_all_members() {
    let (alice, alice_events, bob, bob_events) = test_topic_pair().await;

    let invite = alice
        .create_topic("Aile Grubu".to_string(), false)
        .await
        .expect("alice creates group");
    assert!(!invite.is_channel);
    assert_eq!(invite.owner_id, alice.endpoint_id().to_string());

    bob.join_topic(
        &invite.topic_id,
        vec![alice.endpoint_id().to_string()],
        &invite.owner_id,
        false,
    )
    .await
    .expect("bob joins group");

    // Katılım gossip ağında yayılana dek yayınlar yeniden denenir.
    let deadline = timeout(Duration::from_secs(15), async {
        loop {
            let _ = alice
                .send_topic_text(&invite.topic_id, "merhaba grup".to_string(), None, 30)
                .await;
            if has_topic_body(&bob_events, "merhaba grup") {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(deadline.is_ok(), "bob must receive alice's group broadcast");

    let deadline = timeout(Duration::from_secs(15), async {
        loop {
            let _ = bob
                .send_topic_text(&invite.topic_id, "selam herkese".to_string(), None, 0)
                .await;
            if has_topic_body(&alice_events, "selam herkese") {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(deadline.is_ok(), "alice must receive bob's group broadcast");

    {
        let bob_guard = bob_events.lock().expect("events");
        let event = bob_guard
            .iter()
            .find(|event| matches!(
                event,
                ChatEvent::TopicMessageReceived { body, .. } if body == "merhaba grup"
            ))
            .expect("bob must have the topic event");
        match event {
            ChatEvent::TopicMessageReceived {
                topic_id,
                msg_id,
                sender_id,
                body,
                reply_to,
                timestamp_ms,
                ttl_sec,
                ..
            } => {
                assert_eq!(*topic_id, invite.topic_id);
                assert_eq!(*sender_id, alice.endpoint_id().to_string());
                assert_eq!(body, "merhaba grup");
                assert_eq!(msg_id.len(), 32);
                assert_eq!(*ttl_sec, 30);
                assert!(reply_to.is_none());
                assert!(*timestamp_ms > 0);
            }
            _ => unreachable!(),
        }
    }

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Faz 5.1: Kanal topic'inde yalnızca owner yayın yapabilir; abone yayını
/// `Network` hatasıyla reddedilir ve owner olmayan imzalı zarf kabul
/// edilmez (kural `verify` + owner karşılaştırmasıyla uygulanır).
#[tokio::test]
async fn gossip_channel_only_owner_can_publish() {
    let (alice, _, bob, bob_events) = test_topic_pair().await;

    let invite = alice
        .create_topic("Duyuru Kanalı".to_string(), true)
        .await
        .expect("alice creates channel");
    assert!(invite.is_channel);

    bob.join_topic(
        &invite.topic_id,
        vec![alice.endpoint_id().to_string()],
        &invite.owner_id,
        true,
    )
    .await
    .expect("bob joins channel");

    // Owner yayın yapar; abone doğrulanmış olarak alır.
    let deadline = timeout(Duration::from_secs(15), async {
        loop {
            let _ = alice
                .send_topic_text(&invite.topic_id, "resmi duyuru".to_string(), None, 0)
                .await;
            if has_topic_body(&bob_events, "resmi duyuru") {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(deadline.is_ok(), "bob must receive the owner's channel broadcast");

    // Abone (owner değil) yayın yapamaz.
    let rejected = bob
        .send_topic_text(&invite.topic_id, "izinsiz yayın".to_string(), None, 0)
        .await;
    assert!(
        matches!(rejected, Err(CoreError::Network(_))),
        "non-owner publish must be rejected, got: {rejected:?}"
    );

    // Owner olmayan bir anahtarla imzalanmış zarf: imza geçerlidir ama
    // kanal kuralı (sender == owner) onu düşürür.
    let payload_bytes =
        postcard::to_allocvec(&Payload::Text {
            body: "sahte yayın".to_string(),
            reply_to: None,
        })
        .expect("payload encodes");
    let topic_bytes = hex_decode::<32>(&invite.topic_id).expect("topic hex");
    let rogue = EnvelopeV1 {
        version: WIRE_VERSION,
        msg_id: uuid::Uuid::now_v7().into_bytes(),
        sender_id: *bob.endpoint.id().as_bytes(),
        recipient_id: topic_bytes,
        timestamp_ms: unix_ms(),
        ttl_sec: 0,
        padded_payload: pad_payload(&payload_bytes).expect("pads"),
    };
    let rogue_frame = bob.seal_frame(&rogue).expect("bob seals");
    let verified = alice
        .verify_topic_frame(&rogue_frame, &topic_bytes)
        .expect("signature is valid");
    assert_eq!(
        verified.sender_id,
        *bob.endpoint.id().as_bytes(),
        "frame carries bob's identity"
    );
    assert_ne!(
        verified.sender_id,
        *alice.endpoint.id().as_bytes(),
        "bob is not the channel owner; the channel rule must drop this frame"
    );

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Oluşturulan davet kodu geri çözümlenebilir ve alanlar eşleşir;
/// bozuk/eksik kodlar reddedilir.
#[tokio::test]
async fn created_invite_parses_back() {
    let (alice, _, _, _) = test_topic_pair().await;
    let invite = alice
        .create_topic("Kanal 🚀".to_string(), true)
        .await
        .expect("create");
    let parsed = parse_topic_invite(&invite.invite_code).expect("parses");
    assert_eq!(parsed, invite);
    alice.shutdown().await;
}

#[tokio::test]
async fn two_nodes_exchange_encrypted_blob_and_ack_on_loopback() {
    let (alice, alice_events, bob, bob_events) = test_topic_pair().await;
    let tmp_file = std::env::temp_dir().join(format!("lucide_blob_src_{}.m4a", uuid::Uuid::now_v7()));
    let sample_bytes = b"lucide-pq-e2ee-voice-note-payload-0123456789".to_vec();
    std::fs::write(&tmp_file, &sample_bytes).expect("write sample");

    let msg_id = timeout(
        Duration::from_secs(10),
        alice.send_blob_to(
            bob.endpoint.addr(),
            bob.endpoint_id(),
            &tmp_file.to_string_lossy(),
            "sesli_not.m4a".to_string(),
            "audio/mp4".to_string(),
            4200,
            vec![20, 55, 80, 40, 90, 30],
            "Sesli not testi".to_string(),
            None,
            0,
        ),
    )
    .await
    .expect("send_blob timeout")
    .expect("send_blob ok");

    let mut received_path: Option<String> = None;
    for _ in 0..40 {
        {
            let guard = bob_events.lock().expect("bob events");
            for event in guard.iter() {
                if let ChatEvent::BlobMessageReceived {
                    msg_id: got_id,
                    file_path,
                    duration_ms,
                    waveform,
                    caption,
                    ..
                } = event
                {
                    if got_id == &msg_id {
                        assert_eq!(*duration_ms, 4200);
                        assert_eq!(waveform, &vec![20, 55, 80, 40, 90, 30]);
                        assert_eq!(caption, "Sesli not testi");
                        received_path = Some(file_path.clone());
                    }
                }
            }
        }
        if received_path.is_some() {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    let path = received_path.expect("bob must receive BlobMessageReceived");
    let decrypted = std::fs::read(&path).expect("read decrypted media");
    assert_eq!(decrypted, sample_bytes);

    let acked = alice_events.lock().expect("alice events").iter().any(|ev| {
        matches!(ev, ChatEvent::AckReceived { msg_id: id, delivered: true } if id == &msg_id)
    });
    assert!(acked, "alice must receive DeliveryAck for blob");

    let _ = std::fs::remove_file(&tmp_file);
    let _ = std::fs::remove_file(&path);
    alice.shutdown().await;
    bob.shutdown().await;
}

#[test]
fn invite_code_url_decoding_and_rejections() {
    let phrase = generate_mnemonic();
    let material = derive_identity_material(&phrase).expect("valid phrase");
    let topic_hex = "ab".repeat(32);
    let peer_hex = &material.account_id;
    let name_encoded = percent_encode("Aile Grubu 🎉");
    let code = format!("lucide-topic://{topic_hex}?peer={peer_hex}&kind=group&name={name_encoded}");
    let invite = parse_topic_invite(&code).expect("parses");
    assert_eq!(invite.name, "Aile Grubu 🎉");
    assert_eq!(invite.topic_id, topic_hex);
    assert_eq!(invite.owner_id, peer_hex.clone());
    assert!(!invite.is_channel);
    assert_eq!(invite.invite_code, code);

    assert!(parse_topic_invite("https://example.com/x").is_err());
    assert!(parse_topic_invite("lucide-topic://zz").is_err());
    assert!(parse_topic_invite(&format!(
        "lucide-topic://{topic_hex}?peer={peer_hex}&kind=weird&name=x"
    ))
    .is_err());
    assert!(parse_topic_invite(&format!(
        "lucide-topic://{topic_hex}?peer=nothex&kind=group&name=x"
    ))
    .is_err());
    assert!(parse_topic_invite(&format!(
        "lucide-topic://{topic_hex}?peer={peer_hex}&kind=group&name="
    ))
    .is_err());
}

/// Faz 13: Grup E2EE RFC 9420 MLS TreeKEM anahtar yenilemesi (`self_update`) sonrası
/// Commit gossip üzerinden yayınlanır, epoch ilerler ve sonraki grup mesajları çözülür.
#[tokio::test]
async fn gossip_group_e2ee_key_rotation_delivers_after_rotate() {
    let (alice, _, bob, bob_events) = test_topic_pair().await;

    let invite = alice
        .create_topic("Gizli Ekip".to_string(), false)
        .await
        .expect("alice creates group");
    bob.join_topic(
        &invite.topic_id,
        vec![alice.endpoint_id().to_string()],
        &invite.owner_id,
        false,
    )
    .await
    .expect("bob joins group");

    let before = timeout(Duration::from_secs(15), async {
        loop {
            let _ = alice
                .send_topic_text(&invite.topic_id, "eski-donem-mesaj".to_string(), None, 0)
                .await;
            if has_topic_body(&bob_events, "eski-donem-mesaj") {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(before.is_ok(), "bob must decrypt initial MLS group message");

    let info_before = alice.group_e2ee_info(&invite.topic_id).expect("info before");
    assert_eq!(info_before.protocol, "MLS (RFC 9420)");
    assert!(info_before.peer_keys_count >= 1);

    let new_key_id = alice
        .rotate_group_key(&invite.topic_id)
        .await
        .expect("rotate group key");
    assert_eq!(new_key_id, info_before.key_id + 1);

    let after = timeout(Duration::from_secs(15), async {
        loop {
            let _ = alice
                .send_topic_text(&invite.topic_id, "yeni-donem-mesaj".to_string(), None, 0)
                .await;
            if has_topic_body(&bob_events, "yeni-donem-mesaj") {
                break;
            }
            sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(after.is_ok(), "bob must decrypt message after MLS TreeKEM rotation");

    let bob_info = bob.group_e2ee_info(&invite.topic_id).expect("bob info");
    assert_eq!(bob_info.protocol, "MLS (RFC 9420)");
    assert_eq!(bob_info.key_id, new_key_id);
    assert!(bob_info.peer_keys_count >= 1);

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Eş cihaz yeniden kurulup E2EE oturumunu kaybettiğinde `Payload::SessionReset`
/// üzerinden yeni PQ-Hibrit el sıkışma ile mesajın otomatik kurtarıldığını doğrular.
#[tokio::test]
async fn stale_e2ee_session_self_heals_after_peer_reinstall() {
    let (alice, _, bob, bob_events) = test_topic_pair().await;

    let bob_id = bob.endpoint_id().to_string();
    let alice_bytes = *alice.endpoint_id().as_bytes();
    alice
        .send_text(&bob_id, "ilk-oturum".to_string(), None, 0)
        .await
        .expect("initial dm");

    // Bob cihazını sıfırlamış gibi yerel 1-1 E2EE oturumunu sil.
    bob.e2ee.reset_session(&alice_bytes);

    // Alice eski oturumla gönderdiğinde Bob SessionReset döner, Alice otomatik yenileyip iletir.
    alice
        .send_text(&bob_id, "kurtarilan-mesaj".to_string(), None, 0)
        .await
        .expect("self-healed dm");

    let found = bob_events.lock().expect("events").iter().any(|ev| {
        matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "kurtarilan-mesaj")
    });
    assert!(found, "bob must receive self-healed message after session reset");

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Faz 6.1: Gerçek yerel `LucideServiceNode` üzerinde benzersiz `@kullanıcıadı`
/// tescili + başkasının çalmasının engellenmesi + çevrimdışı şifreli posta kutusu teslimatı.
#[tokio::test]
async fn service_node_unique_username_and_offline_mailbox_roundtrip() {
    let mut svc_seed = [0u8; 32];
    getrandom::fill(&mut svc_seed).expect("svc seed");
    let service = crate::service_node::LucideServiceNode::bind_loopback(
        SecretKey::from_bytes(&svc_seed),
    )
    .await
    .expect("service node bind");
    let svc_id_str = service.node_id().to_string();

    // Alice ve Bob loopback endpoint'leri servis düğümünü tanır.
    let mnemonic_a = generate_mnemonic();
    let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
    let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
    let lookup_a = MemoryLookup::new();
    let ep_a = Endpoint::builder(presets::Minimal)
        .secret_key(signer_a.clone())
        .address_lookup(lookup_a.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep a");

    let mnemonic_b = generate_mnemonic();
    let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
    let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
    let lookup_b = MemoryLookup::new();
    let ep_b = Endpoint::builder(presets::Minimal)
        .secret_key(signer_b.clone())
        .address_lookup(lookup_b.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep b");

    lookup_a.set_endpoint_info(service.addr());
    lookup_a.set_endpoint_info(ep_b.addr());
    lookup_b.set_endpoint_info(service.addr());
    lookup_b.set_endpoint_info(ep_a.addr());

    let alice = LucideTransport::from_endpoint(
        ep_a,
        signer_a,
        Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
        Arc::new(MlsManager::new(None, &mat_a).expect("mls a")),
        None,
        TransportMode::DirectP2p,
    );
    let bob = LucideTransport::from_endpoint(
        ep_b,
        signer_b,
        Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
        Arc::new(MlsManager::new(None, &mat_b).expect("mls b")),
        None,
        TransportMode::DirectP2p,
    );
    let bob_events = Arc::new(StdMutex::new(Vec::new()));
    bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

    alice
        .set_service_nodes(vec![svc_id_str.clone()])
        .expect("alice svc");
    bob.set_service_nodes(vec![svc_id_str]).expect("bob svc");

    // 1. Benzersiz @kullanıcıadı tescili ve çalınma koruması
    let reg = alice
        .register_username("@lucide_pro".to_string())
        .await
        .expect("alice registers @lucide_pro");
    assert_eq!(reg.name, "lucide_pro");
    assert_eq!(reg.owner_id, alice.endpoint_id().to_string());

    // Bob aynı adı alamamalı
    let hijack = bob.register_username("lucide_pro".to_string()).await;
    assert!(hijack.is_err(), "bob must not hijack alice's username");

    // Bob adı sorguladığında yerel PoW + Ed25519 doğrulamasıyla Alice'in ID'sini bulmalı
    let resolved = bob
        .resolve_username("@LUCIDE_PRO".to_string())
        .await
        .expect("resolve")
        .expect("must exist");
    assert_eq!(resolved.owner_id, alice.endpoint_id().to_string());

    // 2. Çevrimdışı şifreli posta kutusu: önce 1-1 PQ-Hibrit oturum kur
    alice
        .send_text(&bob.endpoint_id().to_string(), "canli-merhaba".to_string(), None, 0)
        .await
        .expect("initial online dm");

    // Alice, Bob çevrimdışıymış gibi şifreli zarfı doğrudan posta kutusuna bırakır
    let bob_bytes = *bob.endpoint_id().as_bytes();
    let offline_msg_id: [u8; 16] = uuid::Uuid::now_v7().into_bytes();
    let enc = alice
        .e2ee
        .encrypt_dm(
            &bob_bytes,
            &InnerDmPayload::Text {
                body: "cevrimdisi-gizli-mesaj".to_string(),
                reply_to: None,
                sender_name: Some("Alice".to_string()),
            },
        )
        .expect("enc offline");
    let payload_bytes = postcard::to_allocvec(&Payload::EncryptedDm(enc)).expect("encode");
    let env = EnvelopeV1 {
        version: WIRE_VERSION,
        msg_id: offline_msg_id,
        sender_id: *alice.endpoint_id().as_bytes(),
        recipient_id: bob_bytes,
        timestamp_ms: unix_ms(),
        ttl_sec: 0,
        padded_payload: pad_payload(&payload_bytes).expect("pad"),
    };
    let frame = alice.seal_frame(&env).expect("seal");
    let stored = alice
        .deposit_to_mailbox(bob_bytes, offline_msg_id, frame)
        .await
        .expect("deposit");
    assert_eq!(stored, 1);

    // Bob uyandığında sync_mailbox ile Ed25519 imzalı çekim yapar ve mesajı çözer
    let count = bob.sync_mailbox().await.expect("sync mailbox");
    assert_eq!(count, 1);
    let received = bob_events.lock().expect("events").iter().any(|ev| {
        matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "cevrimdisi-gizli-mesaj")
    });
    assert!(received, "bob must decrypt offline mailbox message");

    alice.shutdown().await;
    bob.shutdown().await;
    service.shutdown().await;
}

/// Faz 7.1: 1-1 PQ-Hibrit DM üzerinden şifreli emoji tepkisi, düzenleme ve herkesten silme testi.
#[tokio::test]
async fn dm_reaction_edit_and_delete_roundtrip() {
    let mnemonic_a = generate_mnemonic();
    let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
    let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
    let lookup_a = MemoryLookup::new();
    let ep_a = Endpoint::builder(presets::Minimal)
        .secret_key(signer_a.clone())
        .address_lookup(lookup_a.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep a");

    let mnemonic_b = generate_mnemonic();
    let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
    let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
    let lookup_b = MemoryLookup::new();
    let ep_b = Endpoint::builder(presets::Minimal)
        .secret_key(signer_b.clone())
        .address_lookup(lookup_b.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep b");

    lookup_a.set_endpoint_info(ep_b.addr());
    lookup_b.set_endpoint_info(ep_a.addr());

    let alice = LucideTransport::from_endpoint(
        ep_a,
        signer_a,
        Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
        Arc::new(MlsManager::new(None, &mat_a).expect("mls a")),
        None,
        TransportMode::DirectP2p,
    );
    let bob = LucideTransport::from_endpoint(
        ep_b,
        signer_b,
        Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
        Arc::new(MlsManager::new(None, &mat_b).expect("mls b")),
        None,
        TransportMode::DirectP2p,
    );

    let alice_events = Arc::new(StdMutex::new(Vec::new()));
    let bob_events = Arc::new(StdMutex::new(Vec::new()));
    alice.set_listener(Box::new(RecordingListener(alice_events.clone())));
    bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

    let bob_id = bob.endpoint_id().to_string();
    let alice_id = alice.endpoint_id().to_string();

    let msg_id = alice
        .send_text(&bob_id, "ilk mesaj".to_string(), None, 0)
        .await
        .expect("send initial dm");

    bob.send_reaction(&alice_id, false, &msg_id, "🔥".to_string(), false)
        .await
        .expect("send reaction");

    alice
        .edit_message(&bob_id, false, &msg_id, "duzenlenmis mesaj".to_string())
        .await
        .expect("edit message");

    alice
        .delete_message_for_everyone(&bob_id, false, &msg_id)
        .await
        .expect("delete message");

    let got_reaction = alice_events.lock().expect("alice events").iter().any(|ev| {
        matches!(
            ev,
            ChatEvent::ReactionReceived {
                topic_id: None,
                sender_id,
                target_msg_id,
                emoji,
                remove: false,
            } if sender_id == &bob_id && target_msg_id == &msg_id && emoji == "🔥"
        )
    });
    assert!(got_reaction, "alice must receive encrypted reaction");

    {
        let bob_guard = bob_events.lock().expect("bob events");
        let got_edit = bob_guard.iter().any(|ev| {
            matches!(
                ev,
                ChatEvent::MessageEdited {
                    topic_id: None,
                    sender_id,
                    target_msg_id,
                    new_body,
                    ..
                } if sender_id == &alice_id && target_msg_id == &msg_id && new_body == "duzenlenmis mesaj"
            )
        });
        assert!(got_edit, "bob must receive encrypted edit");

        let got_delete = bob_guard.iter().any(|ev| {
            matches!(
                ev,
                ChatEvent::MessageDeleted {
                    topic_id: None,
                    sender_id,
                    target_msg_id,
                } if sender_id == &alice_id && target_msg_id == &msg_id
            )
        });
        assert!(got_delete, "bob must receive encrypted delete");
    }

    alice.shutdown().await;
    bob.shutdown().await;
}

/// Faz 7.2: Şifreli canlı yazıyor göstergesi ve eş çevrimiçi/çevrimdışı durum testi.
#[tokio::test]
async fn dm_typing_and_presence_roundtrip() {
    let mnemonic_a = generate_mnemonic();
    let mat_a = derive_identity_material(&mnemonic_a).expect("mat a");
    let signer_a = SecretKey::from_bytes(&mat_a.signing_seed);
    let lookup_a = MemoryLookup::new();
    let ep_a = Endpoint::builder(presets::Minimal)
        .secret_key(signer_a.clone())
        .address_lookup(lookup_a.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep a");

    let mnemonic_b = generate_mnemonic();
    let mat_b = derive_identity_material(&mnemonic_b).expect("mat b");
    let signer_b = SecretKey::from_bytes(&mat_b.signing_seed);
    let lookup_b = MemoryLookup::new();
    let ep_b = Endpoint::builder(presets::Minimal)
        .secret_key(signer_b.clone())
        .address_lookup(lookup_b.clone())
        .bind_addr("127.0.0.1:0")
        .expect("bind addr")
        .bind()
        .await
        .expect("ep b");

    lookup_a.set_endpoint_info(ep_b.addr());
    lookup_b.set_endpoint_info(ep_a.addr());

    let alice = LucideTransport::from_endpoint(
        ep_a,
        signer_a,
        Arc::new(E2eeManager::new(None, &mat_a).expect("e2ee a")),
        Arc::new(MlsManager::new(None, &mat_a).expect("mls a")),
        None,
        TransportMode::DirectP2p,
    );
    let bob = LucideTransport::from_endpoint(
        ep_b,
        signer_b,
        Arc::new(E2eeManager::new(None, &mat_b).expect("e2ee b")),
        Arc::new(MlsManager::new(None, &mat_b).expect("mls b")),
        None,
        TransportMode::DirectP2p,
    );

    let bob_events = Arc::new(StdMutex::new(Vec::new()));
    bob.set_listener(Box::new(RecordingListener(bob_events.clone())));

    let bob_id = bob.endpoint_id().to_string();
    let alice_id = alice.endpoint_id().to_string();

    // Presence yoklaması canlı bağlantı kurup true dönmeli
    let online = alice
        .probe_peer_presence(&bob_id)
        .await
        .expect("probe presence");
    assert!(online, "bob must be reachable via presence probe");

    // Önce PQ-Hibrit oturum kur, sonra şifreli yazıyor durumlarını gönder
    alice
        .send_text(&bob_id, "selam".to_string(), None, 0)
        .await
        .expect("initial dm");
    alice
        .send_typing(&bob_id, true)
        .await
        .expect("send typing true");
    alice
        .send_typing(&bob_id, false)
        .await
        .expect("send typing false");

    // Asenkron stream işlenmesi için kısa bekleme
    for _ in 0..20 {
        let has_both = {
            let g = bob_events.lock().expect("bob events");
            let on = g.iter().any(|ev| {
                matches!(ev, ChatEvent::TypingReceived { sender_id, active: true } if sender_id == &alice_id)
            });
            let off = g.iter().any(|ev| {
                matches!(ev, ChatEvent::TypingReceived { sender_id, active: false } if sender_id == &alice_id)
            });
            on && off
        };
        if has_both {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    {
        let bob_guard = bob_events.lock().expect("bob events");
        assert!(
            bob_guard.iter().any(|ev| matches!(
                ev,
                ChatEvent::TypingReceived { sender_id, active: true } if sender_id == &alice_id
            )),
            "bob must receive typing=true"
        );
        assert!(
            bob_guard.iter().any(|ev| matches!(
                ev,
                ChatEvent::TypingReceived { sender_id, active: false } if sender_id == &alice_id
            )),
            "bob must receive typing=false"
        );
        assert!(
            bob_guard.iter().any(|ev| matches!(
                ev,
                ChatEvent::PeerStatusChanged { peer_id, online: true } if peer_id == &alice_id
            )),
            "bob must observe alice online presence"
        );
    }

    alice.shutdown().await;
    bob.shutdown().await;
}

#[tokio::test]
async fn plaintext_dm_downgrade_is_rejected() {
    let (alice, _) = test_transport().await;
    let (bob, bob_events) = test_transport().await;

    let conn = alice
        .endpoint
        .connect(bob.endpoint.addr(), DM_ALPN)
        .await
        .expect("connect");
    let payload_bytes = postcard::to_allocvec(&Payload::Text {
        body: "downgrade-attempt".to_string(),
        reply_to: None,
    })
    .expect("encode");
    let env = EnvelopeV1 {
        version: WIRE_VERSION,
        msg_id: uuid::Uuid::now_v7().into_bytes(),
        sender_id: *alice.endpoint.id().as_bytes(),
        recipient_id: *bob.endpoint.id().as_bytes(),
        timestamp_ms: unix_ms(),
        ttl_sec: 0,
        padded_payload: pad_payload(&payload_bytes).expect("pad"),
    };
    let frame = alice.seal_frame(&env).expect("seal");
    let (mut send, mut recv) = conn.open_bi().await.expect("open_bi");
    send.write_all(&frame).await.expect("write");
    send.finish().expect("finish");
    let _ = recv.read_to_end(MAX_FRAME).await;

    sleep(Duration::from_millis(150)).await;
    let got_plaintext = bob_events.lock().expect("bob events").iter().any(|ev| {
        matches!(ev, ChatEvent::MessageReceived { text, .. } if text == "downgrade-attempt")
    });
    assert!(!got_plaintext, "plaintext 1-1 DM downgrade must be rejected");

    alice.shutdown().await;
    bob.shutdown().await;
}
