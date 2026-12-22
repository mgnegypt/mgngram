//! Exact wire bytes for representative generated types, checked against the
//! TL definitions Kurigram ships (constructor ids from the schema, fields in
//! schema order, little-endian).

use mgngram_tl::generated::functions::{InvokeWithLayer, messages::SendMessage};
use mgngram_tl::generated::types::InputPeer;
use mgngram_tl::{TlDeserialize, TlFunction, TlSerialize};

#[test]
fn input_peer_user_bytes() {
    let peer = InputPeer::InputPeerUser {
        user_id: 42,
        access_hash: -7,
    };
    let mut expected = Vec::new();
    expected.extend_from_slice(&0xdde8_a54cu32.to_le_bytes());
    expected.extend_from_slice(&42i64.to_le_bytes());
    expected.extend_from_slice(&(-7i64).to_le_bytes());
    assert_eq!(peer.to_bytes(), expected);
    assert_eq!(InputPeer::from_bytes(&expected).unwrap(), peer);
}

#[test]
fn send_message_flags_and_fields() {
    let request = SendMessage {
        no_webpage: true,
        silent: false,
        background: false,
        clear_draft: false,
        noforwards: false,
        update_stickersets_order: false,
        invert_media: false,
        allow_paid_floodskip: false,
        peer: Box::new(InputPeer::InputPeerSelf),
        reply_to: None,
        message: "hi".to_owned(),
        random_id: 99,
        reply_markup: None,
        entities: None,
        schedule_date: None,
        schedule_repeat_period: None,
        send_as: None,
        quick_reply_shortcut: None,
        effect: None,
        allow_paid_stars: None,
        suggested_post: None,
        rich_message: None,
    };
    assert_eq!(<SendMessage as TlFunction>::ID, 0xfef4_8f62);

    let bytes = request.to_bytes();
    // Constructor id, then the flags word with only bit 1 (no_webpage) set.
    assert_eq!(&bytes[..4], &0xfef4_8f62u32.to_le_bytes());
    assert_eq!(&bytes[4..8], &0b10u32.to_le_bytes());
    assert_eq!(SendMessage::from_bytes(&bytes).unwrap(), request);
}

#[test]
fn invoke_with_layer_wraps_a_query() {
    let request = InvokeWithLayer {
        layer: 237,
        query: InputPeer::InputPeerSelf,
    };
    let bytes = request.to_bytes();
    assert_eq!(&bytes[..4], &0xda9b_0d0du32.to_le_bytes());
    assert_eq!(&bytes[4..8], &237i32.to_le_bytes());
    assert_eq!(
        <InvokeWithLayer<InputPeer>>::from_bytes(&bytes).unwrap(),
        request
    );
}
