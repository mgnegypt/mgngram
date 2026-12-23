// Incoming updates: unpacking the `Updates` containers the server sends,
// tracking pts/qts/seq per stream, and detecting gaps that need a
// difference fetch, mirroring Kurigram's session update handling.

use mgngram_tl::TlDeserialize;
use mgngram_tl::generated::types::{Chat, Update, Updates, User};

use crate::storage::UpdateState;

/// One unpacked update with the state counters it carries.
#[derive(Debug, Clone)]
pub struct IncomingUpdate {
    /// The raw TL update.
    pub update: Update,
    /// Channel stream id when this update belongs to a channel, else 0.
    pub channel_id: i64,
    /// pts after this update, when it carries one.
    pub pts: Option<i32>,
    /// How much pts advanced.
    pub pts_count: i32,
    /// qts after this update, when it carries one.
    pub qts: Option<i32>,
}

/// A whole `Updates` container unpacked.
#[derive(Debug, Clone, Default)]
pub struct UnpackedUpdates {
    /// The individual updates, in order.
    pub updates: Vec<IncomingUpdate>,
    /// Container seq (common stream), when present.
    pub seq: Option<i32>,
    /// First seq of a combined container (`seq_start`); for an ordinary
    /// container this equals `seq`. Continuity is checked against it.
    pub seq_start: Option<i32>,
    /// Container date, when present.
    pub date: Option<i32>,
    /// True for `updatesTooLong`: the client must fetch a full difference.
    pub too_long: bool,
    /// Container users, for the peers cache (Kurigram's `fetch_peers`).
    pub users: Vec<User>,
    /// Container chats, for the peers cache.
    pub chats: Vec<Chat>,
}

fn channel_of(update: &Update) -> i64 {
    use mgngram_tl::generated::types::Message as TlMessage;
    let message_channel = |message: &TlMessage| match message {
        TlMessage::Message { peer_id, .. } | TlMessage::MessageService { peer_id, .. } => {
            match &**peer_id {
                mgngram_tl::generated::types::Peer::PeerChannel { channel_id } => *channel_id,
                _ => 0,
            }
        }
        TlMessage::MessageEmpty { .. } => 0,
    };
    // Every variant carrying a channel_id field, plus the channel message
    // variants whose channel lives in the message peer. This list is
    // exhaustive against the TL schema: a channel update missing here would
    // silently land on the common stream. The one deliberate exception is
    // UpdateChannelParticipant: it carries qts, a global common-stream
    // counter, so it rides stream 0 even though it names a channel;
    // getChannelDifference never advances qts and the held update would
    // be dropped after the difference rounds.
    match update {
        Update::UpdateNewChannelMessage { message, .. }
        | Update::UpdateEditChannelMessage { message, .. } => message_channel(message),
        Update::UpdateDeleteChannelMessages { channel_id, .. }
        | Update::UpdateReadChannelInbox { channel_id, .. }
        | Update::UpdateReadChannelOutbox { channel_id, .. }
        | Update::UpdateChannelTooLong { channel_id, .. }
        | Update::UpdateChannel { channel_id, .. }
        | Update::UpdateChannelMessageViews { channel_id, .. }
        | Update::UpdateChannelWebPage { channel_id, .. }
        | Update::UpdateChannelReadMessagesContents { channel_id, .. }
        | Update::UpdateChannelAvailableMessages { channel_id, .. }
        | Update::UpdateChannelMessageForwards { channel_id, .. }
        | Update::UpdateReadChannelDiscussionInbox { channel_id, .. }
        | Update::UpdateReadChannelDiscussionOutbox { channel_id, .. }
        | Update::UpdateChannelUserTyping { channel_id, .. }
        | Update::UpdatePinnedChannelMessages { channel_id, .. }
        | Update::UpdateChannelViewForumAsMessages { channel_id, .. }
        | Update::UpdateReadMonoForumInbox { channel_id, .. }
        | Update::UpdateReadMonoForumOutbox { channel_id, .. }
        | Update::UpdateMonoForumNoPaidException { channel_id, .. } => *channel_id,
        _ => 0,
    }
}

fn counters(update: &Update) -> (Option<i32>, i32, Option<i32>) {
    // Exhaustive against the TL schema: every variant carrying pts (with
    // pts_count where the schema has one, else a state-only pts) and every
    // variant carrying qts. A pts/qts-bearing update missing here would
    // silently skip gap tracking.
    match update {
        Update::UpdateNewMessage { pts, pts_count, .. }
        | Update::UpdateNewChannelMessage { pts, pts_count, .. }
        | Update::UpdateEditMessage { pts, pts_count, .. }
        | Update::UpdateEditChannelMessage { pts, pts_count, .. }
        | Update::UpdateDeleteMessages { pts, pts_count, .. }
        | Update::UpdateDeleteChannelMessages { pts, pts_count, .. }
        | Update::UpdateReadHistoryInbox { pts, pts_count, .. }
        | Update::UpdateReadHistoryOutbox { pts, pts_count, .. }
        | Update::UpdateWebPage { pts, pts_count, .. }
        | Update::UpdateReadMessagesContents { pts, pts_count, .. }
        | Update::UpdateChannelWebPage { pts, pts_count, .. }
        | Update::UpdatePinnedMessages { pts, pts_count, .. }
        | Update::UpdatePinnedChannelMessages { pts, pts_count, .. }
        | Update::UpdateMessageWidgetData { pts, pts_count, .. }
        | Update::UpdateFolderPeers { pts, pts_count, .. } => (Some(*pts), *pts_count, None),
        // State-only pts: the update reports the stream position without
        // advancing it by a count.
        Update::UpdateReadChannelInbox { pts, .. } => (Some(*pts), 0, None),
        Update::UpdateChannelTooLong { pts, .. } => (*pts, 0, None),
        Update::UpdateNewEncryptedMessage { qts, .. }
        | Update::UpdateMessagePollVote { qts, .. }
        | Update::UpdateChatParticipant { qts, .. }
        | Update::UpdateChannelParticipant { qts, .. }
        | Update::UpdateBotStopped { qts, .. }
        | Update::UpdateBotChatInviteRequester { qts, .. }
        | Update::UpdateBotChatBoost { qts, .. }
        | Update::UpdateBotMessageReaction { qts, .. }
        | Update::UpdateBotMessageReactions { qts, .. }
        | Update::UpdateBotBusinessConnect { qts, .. }
        | Update::UpdateBotNewBusinessMessage { qts, .. }
        | Update::UpdateBotEditBusinessMessage { qts, .. }
        | Update::UpdateBotDeleteBusinessMessage { qts, .. }
        | Update::UpdateBotPurchasedPaidMedia { qts, .. }
        | Update::UpdateManagedBot { qts, .. }
        | Update::UpdateBotGuestChatQuery { qts, .. }
        | Update::UpdateBotStarsSubscription { qts, .. } => (None, 0, Some(*qts)),
        _ => (None, 0, None),
    }
}

fn wrap(update: Update) -> IncomingUpdate {
    let channel_id = channel_of(&update);
    let (pts, pts_count, qts) = counters(&update);
    IncomingUpdate {
        update,
        channel_id,
        pts,
        pts_count,
        qts,
    }
}

/// Builds a full TL message from the fields a short update carries inline.
/// Fields the short form does not carry stay at their empty defaults; the
/// peer of a short sent message is unknown to the client at this layer and
/// is `PeerUser { user_id: 0 }`, which `get_peer_type` rejects, so no
/// filter mistakes it for a real chat.
#[allow(clippy::struct_excessive_bools)]
struct ShortFields {
    out: bool,
    mentioned: bool,
    media_unread: bool,
    silent: bool,
    id: i32,
    from_id: Option<Box<mgngram_tl::generated::types::Peer>>,
    peer_id: mgngram_tl::generated::types::Peer,
    date: i32,
    text: String,
    fwd_from: Option<Box<mgngram_tl::generated::types::MessageFwdHeader>>,
    via_bot_id: Option<i64>,
    reply_to: Option<Box<mgngram_tl::generated::types::MessageReplyHeader>>,
    // The generated TL type boxes entities; matching it is the point.
    #[allow(clippy::vec_box)]
    entities: Option<Vec<Box<mgngram_tl::generated::types::MessageEntity>>>,
    media: Option<Box<mgngram_tl::generated::types::MessageMedia>>,
    ttl_period: Option<i32>,
}

fn short_message(fields: ShortFields) -> mgngram_tl::generated::types::Message {
    let ShortFields {
        out,
        mentioned,
        media_unread,
        silent,
        id,
        from_id,
        peer_id,
        date,
        text,
        fwd_from,
        via_bot_id,
        reply_to,
        entities,
        media,
        ttl_period,
    } = fields;
    mgngram_tl::generated::types::Message::Message {
        out,
        mentioned,
        media_unread,
        silent,
        post: false,
        from_scheduled: false,
        legacy: false,
        edit_hide: false,
        pinned: false,
        noforwards: false,
        invert_media: false,
        offline: false,
        video_processing_pending: false,
        paid_suggested_post_stars: false,
        paid_suggested_post_ton: false,
        id,
        from_id,
        from_boosts_applied: None,
        from_rank: None,
        peer_id: Box::new(peer_id),
        saved_peer_id: None,
        fwd_from,
        via_bot_id,
        via_business_bot_id: None,
        guestchat_via_from: None,
        reply_to,
        date,
        message: text,
        media,
        reply_markup: None,
        entities,
        views: None,
        forwards: None,
        replies: None,
        edit_date: None,
        post_author: None,
        grouped_id: None,
        reactions: None,
        restriction_reason: None,
        ttl_period,
        quick_reply_shortcut_id: None,
        effect: None,
        factcheck: None,
        report_delivery_until_date: None,
        paid_message_stars: None,
        suggested_post: None,
        schedule_repeat_period: None,
        summary_from_language: None,
        rich_message: None,
    }
}

/// Short message forms carry a full message inline. Synthesize the
/// equivalent `UpdateNewMessage` so classification, dispatch and gap
/// tracking see them exactly like a container message; dropping them
/// would silently lose common bot messages.
fn short_unpacked(fields: ShortFields, pts: i32, pts_count: i32, date: i32) -> UnpackedUpdates {
    UnpackedUpdates {
        updates: vec![wrap(Update::UpdateNewMessage {
            message: Box::new(short_message(fields)),
            pts,
            pts_count,
        })],
        date: Some(date),
        ..UnpackedUpdates::default()
    }
}

fn unpack_short_message(container: Updates) -> UnpackedUpdates {
    match container {
        Updates::UpdateShortMessage {
            out,
            mentioned,
            media_unread,
            silent,
            id,
            user_id,
            message,
            pts,
            pts_count,
            date,
            fwd_from,
            via_bot_id,
            reply_to,
            entities,
            ttl_period,
        } => short_unpacked(
            ShortFields {
                out,
                mentioned,
                media_unread,
                silent,
                id,
                from_id: if out {
                    None
                } else {
                    Some(Box::new(mgngram_tl::generated::types::Peer::PeerUser {
                        user_id,
                    }))
                },
                peer_id: mgngram_tl::generated::types::Peer::PeerUser { user_id },
                date,
                text: message,
                fwd_from,
                via_bot_id,
                reply_to,
                entities,
                media: None,
                ttl_period,
            },
            pts,
            pts_count,
            date,
        ),
        _ => UnpackedUpdates::default(),
    }
}
fn unpack_short_chat_message(container: Updates) -> UnpackedUpdates {
    match container {
        Updates::UpdateShortChatMessage {
            out,
            mentioned,
            media_unread,
            silent,
            id,
            from_id,
            chat_id,
            message,
            pts,
            pts_count,
            date,
            fwd_from,
            via_bot_id,
            reply_to,
            entities,
            ttl_period,
        } => short_unpacked(
            ShortFields {
                out,
                mentioned,
                media_unread,
                silent,
                id,
                from_id: Some(Box::new(mgngram_tl::generated::types::Peer::PeerUser {
                    user_id: from_id,
                })),
                peer_id: mgngram_tl::generated::types::Peer::PeerChat { chat_id },
                date,
                text: message,
                fwd_from,
                via_bot_id,
                reply_to,
                entities,
                media: None,
                ttl_period,
            },
            pts,
            pts_count,
            date,
        ),
        _ => UnpackedUpdates::default(),
    }
}
fn unpack_short_sent_message(container: Updates) -> UnpackedUpdates {
    match container {
        Updates::UpdateShortSentMessage {
            out,
            id,
            pts,
            pts_count,
            date,
            media,
            entities,
            ttl_period,
        } => short_unpacked(
            ShortFields {
                out,
                mentioned: false,
                media_unread: false,
                silent: false,
                id,
                from_id: None,
                peer_id: mgngram_tl::generated::types::Peer::PeerUser { user_id: 0 },
                date,
                text: String::new(),
                fwd_from: None,
                via_bot_id: None,
                reply_to: None,
                entities,
                media,
                ttl_period,
            },
            pts,
            pts_count,
            date,
        ),
        _ => UnpackedUpdates::default(),
    }
}

fn unpack_short(container: Updates) -> UnpackedUpdates {
    match container {
        Updates::UpdateShortMessage { .. } => unpack_short_message(container),
        Updates::UpdateShortChatMessage { .. } => unpack_short_chat_message(container),
        _ => unpack_short_sent_message(container),
    }
}

/// Unpacks a raw TL body from the session updates channel into individual
/// updates. Bodies that are not `Updates` containers come back as an error.
///
/// # Errors
/// Returns the TL parse error when the body is not a valid `Updates`.
pub fn unpack(body: &[u8]) -> Result<UnpackedUpdates, mgngram_tl::Error> {
    let mut reader = mgngram_tl::Reader::new(body);
    let container = Updates::deserialize(&mut reader)?;
    Ok(match container {
        Updates::UpdatesTooLong => UnpackedUpdates {
            too_long: true,
            ..UnpackedUpdates::default()
        },
        Updates::UpdateShort { update, date } => UnpackedUpdates {
            updates: vec![wrap(*update)],
            date: Some(date),
            ..UnpackedUpdates::default()
        },
        Updates::Updates {
            updates,
            users,
            chats,
            date,
            seq,
        } => UnpackedUpdates {
            updates: updates.into_iter().map(|update| wrap(*update)).collect(),
            seq: Some(seq),
            seq_start: Some(seq),
            date: Some(date),
            too_long: false,
            users: users.into_iter().map(|user| *user).collect(),
            chats: chats.into_iter().map(|chat| *chat).collect(),
        },
        Updates::UpdatesCombined {
            updates,
            users,
            chats,
            date,
            seq_start,
            seq,
        } => UnpackedUpdates {
            updates: updates.into_iter().map(|update| wrap(*update)).collect(),
            seq: Some(seq),
            seq_start: Some(seq_start),
            date: Some(date),
            too_long: false,
            users: users.into_iter().map(|user| *user).collect(),
            chats: chats.into_iter().map(|chat| *chat).collect(),
        },
        short @ (Updates::UpdateShortMessage { .. }
        | Updates::UpdateShortChatMessage { .. }
        | Updates::UpdateShortSentMessage { .. }) => unpack_short(short),
    })
}

/// What applying an update to a stream state decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapCheck {
    /// In order; the state advanced.
    Applied,
    /// Already seen (pts at or below the current state); drop it.
    Duplicate,
    /// A hole: pts jumped past the next expected value. Fetch a difference
    /// before applying anything newer on this stream.
    Gap {
        /// The pts the stream was at.
        have: i32,
        /// The pts this update ends at.
        got: i32,
    },
}

/// Tracks one stream's pts/qts/seq and checks every incoming update against
/// it, the same arithmetic Kurigram uses before dispatching.
#[derive(Debug, Clone, Default)]
pub struct StreamState {
    /// The persisted state of this stream.
    pub state: UpdateState,
}

impl StreamState {
    /// Starts tracking from a persisted state.
    #[must_use]
    pub fn new(state: UpdateState) -> Self {
        Self { state }
    }

    /// Checks an update's pts against the stream and advances on success.
    /// Updates without pts always apply.
    pub fn apply(&mut self, update: &IncomingUpdate) -> GapCheck {
        // Decide both counters before mutating either: a duplicate or gap
        // on one must not advance the other.
        if let Some(qts) = update.qts {
            match self.state.qts {
                Some(have) if qts <= have => return GapCheck::Duplicate,
                Some(have) if qts > have.saturating_add(1) => {
                    return GapCheck::Gap { have, got: qts };
                }
                _ => {}
            }
        }
        if let Some(pts) = update.pts {
            let expected_start = pts.saturating_sub(update.pts_count);
            match self.state.pts {
                // A zero-count update ending exactly at the stored pts
                // is contiguous, not a duplicate: it moves nothing.
                Some(have) if pts < have || (pts == have && update.pts_count > 0) => {
                    return GapCheck::Duplicate;
                }
                Some(have) if expected_start > have => {
                    return GapCheck::Gap { have, got: pts };
                }
                _ => {}
            }
        }
        if let Some(qts) = update.qts {
            self.state.qts = Some(qts);
        }
        if let Some(pts) = update.pts {
            self.state.pts = Some(pts);
        }
        GapCheck::Applied
    }

    /// Checks a container seq against the common stream. A seq of 0 means
    /// the container carries no ordering and always applies.
    pub fn apply_seq(&mut self, seq: i32, date: Option<i32>) -> GapCheck {
        self.apply_seq_range(seq, seq, date)
    }

    /// Checks a combined container's `seq_start..=seq` range against the
    /// common stream: continuity is judged at the start, and the ending
    /// seq is stored after acceptance.
    pub fn apply_seq_range(&mut self, seq_start: i32, seq: i32, date: Option<i32>) -> GapCheck {
        if seq == 0 {
            // No ordering, but the container date is still the common
            // stream's confirmed timestamp: getDifference needs it, and
            // Kurigram stores updates.date for every container.
            if let Some(date) = date {
                self.state.date = Some(self.state.date.map_or(date, |have| have.max(date)));
            }
            return GapCheck::Applied;
        }
        match self.state.seq {
            Some(have) if seq <= have => GapCheck::Duplicate,
            Some(have) if seq_start > have.saturating_add(1) => GapCheck::Gap { have, got: seq },
            _ => {
                self.state.seq = Some(seq);
                // The container date is monotonic: a sequenced
                // container must not undo a newer date an earlier
                // seq=0 container established.
                self.state.date = match (self.state.date, date) {
                    (Some(have), Some(date)) => Some(have.max(date)),
                    (have, date) => date.or(have),
                };
                GapCheck::Applied
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::TlSerialize;

    fn new_message_update(pts: i32, pts_count: i32) -> IncomingUpdate {
        IncomingUpdate {
            update: Update::UpdateDeleteMessages {
                messages: vec![1],
                pts,
                pts_count,
            },
            channel_id: 0,
            pts: Some(pts),
            pts_count,
            qts: None,
        }
    }

    #[test]
    fn pts_gap_duplicate_and_apply() {
        let mut stream = StreamState::new(UpdateState {
            id: 0,
            pts: Some(100),
            ..UpdateState::default()
        });
        assert_eq!(stream.apply(&new_message_update(101, 1)), GapCheck::Applied);
        assert_eq!(stream.state.pts, Some(101));
        assert_eq!(
            stream.apply(&new_message_update(101, 1)),
            GapCheck::Duplicate
        );
        assert_eq!(
            stream.apply(&new_message_update(105, 1)),
            GapCheck::Gap {
                have: 101,
                got: 105
            }
        );
        // The gap did not advance the state.
        assert_eq!(stream.state.pts, Some(101));
        // A multi-pts update that starts exactly at the state applies.
        assert_eq!(stream.apply(&new_message_update(104, 3)), GapCheck::Applied);
    }

    #[test]
    fn seq_and_qts_tracking() {
        let mut stream = StreamState::default();
        assert_eq!(stream.apply_seq(0, None), GapCheck::Applied);
        assert_eq!(stream.apply_seq(5, Some(1000)), GapCheck::Applied);
        assert_eq!(stream.apply_seq(5, None), GapCheck::Duplicate);
        assert_eq!(stream.apply_seq(8, None), GapCheck::Gap { have: 5, got: 8 });
        assert_eq!(stream.apply_seq(6, Some(1001)), GapCheck::Applied);
        assert_eq!(stream.state.date, Some(1001));
    }

    #[test]
    fn container_date_never_moves_backwards() {
        let mut stream = StreamState::default();
        assert_eq!(stream.apply_seq(1, Some(100)), GapCheck::Applied);
        assert_eq!(stream.apply_seq(0, Some(200)), GapCheck::Applied);
        assert_eq!(stream.state.date, Some(200));
        // A later sequenced container with an older date must not undo
        // the monotonic date a seq=0 container established.
        assert_eq!(stream.apply_seq(2, Some(150)), GapCheck::Applied);
        assert_eq!(stream.state.date, Some(200));
    }

    #[test]
    fn unpack_containers() {
        let container = Updates::Updates {
            updates: vec![Box::new(Update::UpdateDeleteMessages {
                messages: vec![7, 8],
                pts: 50,
                pts_count: 2,
            })],
            users: vec![],
            chats: vec![],
            date: 1_700_000_000,
            seq: 3,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        let unpacked = unpack(&body).unwrap();
        assert_eq!(unpacked.updates.len(), 1);
        assert_eq!(unpacked.updates[0].pts, Some(50));
        assert_eq!(unpacked.seq, Some(3));

        let mut body = Vec::new();
        Updates::UpdatesTooLong.serialize(&mut body);
        assert!(unpack(&body).unwrap().too_long);
    }
    #[test]
    fn short_updates_synthesize_messages() {
        let mut body = Vec::new();
        Updates::UpdateShortMessage {
            out: false,
            mentioned: true,
            media_unread: false,
            silent: false,
            id: 11,
            user_id: 42,
            message: "hello".to_string(),
            pts: 101,
            pts_count: 1,
            date: 1_700_000_000,
            fwd_from: None,
            via_bot_id: None,
            reply_to: None,
            entities: None,
            ttl_period: None,
        }
        .serialize(&mut body);
        let unpacked = unpack(&body).unwrap();
        assert_eq!(unpacked.updates.len(), 1);
        assert_eq!(unpacked.updates[0].pts, Some(101));
        let view = crate::handlers::message_view_of(&unpacked.updates[0].update).unwrap();
        assert_eq!(view.text, "hello");
        assert_eq!(view.chat_id, 42);
        assert_eq!(view.from_id, Some(42));
        assert!(view.mentioned);

        let mut body = Vec::new();
        Updates::UpdateShortChatMessage {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            id: 12,
            from_id: 7,
            chat_id: 99,
            message: "group".to_string(),
            pts: 102,
            pts_count: 1,
            date: 1_700_000_001,
            fwd_from: None,
            via_bot_id: None,
            reply_to: None,
            entities: None,
            ttl_period: None,
        }
        .serialize(&mut body);
        let unpacked = unpack(&body).unwrap();
        let view = crate::handlers::message_view_of(&unpacked.updates[0].update).unwrap();
        assert_eq!(view.chat_id, -99);
        assert_eq!(view.from_id, Some(7));

        let mut body = Vec::new();
        Updates::UpdateShortSentMessage {
            out: true,
            id: 13,
            pts: 103,
            pts_count: 1,
            date: 1_700_000_002,
            media: None,
            entities: None,
            ttl_period: None,
        }
        .serialize(&mut body);
        let unpacked = unpack(&body).unwrap();
        assert_eq!(unpacked.updates.len(), 1);
        assert_eq!(unpacked.updates[0].pts, Some(103));
        let view = crate::handlers::message_view_of(&unpacked.updates[0].update).unwrap();
        assert!(view.out);
        assert_eq!(view.id, 13);
    }

    #[test]
    fn counters_and_channel_are_exhaustive() {
        // qts-bearing bot updates and pts-bearing non-message updates were
        // previously skipped by gap tracking.
        let reaction = wrap(Update::UpdateBotMessageReaction {
            peer: Box::new(mgngram_tl::generated::types::Peer::PeerUser { user_id: 1 }),
            msg_id: 1,
            date: 0,
            actor: Box::new(mgngram_tl::generated::types::Peer::PeerUser { user_id: 2 }),
            old_reactions: vec![],
            new_reactions: vec![],
            qts: 9,
        });
        assert_eq!(reaction.qts, Some(9));

        let pinned = wrap(Update::UpdatePinnedChannelMessages {
            pinned: true,
            channel_id: 555,
            messages: vec![1],
            pts: 30,
            pts_count: 1,
        });
        assert_eq!(pinned.channel_id, 555);
        assert_eq!(pinned.pts, Some(30));

        let views = wrap(Update::UpdateChannelMessageViews {
            channel_id: 777,
            id: 1,
            views: 10,
        });
        assert_eq!(views.channel_id, 777);

        let too_long = wrap(Update::UpdateChannelTooLong {
            channel_id: 888,
            pts: Some(44),
            last_msg_id: None,
            last_msg_date: None,
        });
        assert_eq!(too_long.channel_id, 888);
        assert_eq!(too_long.pts, Some(44));
        assert_eq!(too_long.pts_count, 0);
    }

    #[test]
    fn apply_is_atomic_across_pts_and_qts() {
        let mut stream = StreamState::new(UpdateState {
            id: 0,
            pts: Some(100),
            qts: Some(5),
            ..UpdateState::default()
        });
        let both = IncomingUpdate {
            update: Update::UpdateDeleteMessages {
                messages: vec![1],
                pts: 101,
                pts_count: 1,
            },
            channel_id: 0,
            pts: Some(101),
            pts_count: 1,
            qts: Some(9),
        };
        // qts gap: pts must not advance.
        assert_eq!(stream.apply(&both), GapCheck::Gap { have: 5, got: 9 });
        assert_eq!(stream.state.pts, Some(100));
        assert_eq!(stream.state.qts, Some(5));
        // pts duplicate: qts must not advance.
        let duplicate = IncomingUpdate {
            pts: Some(100),
            qts: Some(6),
            ..both.clone()
        };
        assert_eq!(stream.apply(&duplicate), GapCheck::Duplicate);
        assert_eq!(stream.state.qts, Some(5));
    }

    #[test]
    fn coderabbit_update_fixes() {
        // UpdateFolderPeers carries pts_count.
        let folder = wrap(Update::UpdateFolderPeers {
            folder_peers: vec![],
            pts: 101,
            pts_count: 1,
        });
        assert_eq!(folder.pts, Some(101));
        assert_eq!(folder.pts_count, 1);
        let mut stream = StreamState::new(UpdateState {
            id: 0,
            pts: Some(100),
            ..UpdateState::default()
        });
        assert_eq!(stream.apply(&folder), GapCheck::Applied);
        assert_eq!(stream.state.pts, Some(101));

        // Zero-count pts equal to the stored pts applies without moving it.
        let zero = new_message_update(101, 0);
        assert_eq!(stream.apply(&zero), GapCheck::Applied);
        assert_eq!(stream.state.pts, Some(101));
        // A real duplicate still drops.
        assert_eq!(
            stream.apply(&new_message_update(101, 1)),
            GapCheck::Duplicate
        );

        // UpdatesCombined keeps seq_start for continuity.
        let container = Updates::UpdatesCombined {
            updates: vec![],
            users: vec![],
            chats: vec![],
            date: 1_700_000_000,
            seq_start: 11,
            seq: 13,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        let unpacked = unpack(&body).unwrap();
        assert_eq!(unpacked.seq_start, Some(11));
        assert_eq!(unpacked.seq, Some(13));
        let mut stream = StreamState::new(UpdateState {
            id: 0,
            seq: Some(10),
            ..UpdateState::default()
        });
        assert_eq!(
            stream.apply_seq_range(
                unpacked.seq_start.unwrap(),
                unpacked.seq.unwrap(),
                unpacked.date
            ),
            GapCheck::Applied
        );
        assert_eq!(stream.state.seq, Some(13));
        // A combined container starting past the next seq is a gap.
        assert_eq!(
            stream.apply_seq_range(15, 16, None),
            GapCheck::Gap { have: 13, got: 16 }
        );
        assert_eq!(stream.state.seq, Some(13));
    }

    #[test]
    fn channel_participant_qts_rides_the_common_stream() {
        // qts is a global common-stream counter, not per-channel:
        // routing it to the channel stream made getChannelDifference
        // chase a counter it never advances and dropped the update.
        let participant = wrap(Update::UpdateChannelParticipant {
            via_chatlist: false,
            channel_id: 55,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 7,
            prev_participant: None,
            new_participant: None,
            invite: None,
            qts: 9,
        });
        assert_eq!(participant.channel_id, 0);
        assert_eq!(participant.qts, Some(9));
    }

    #[test]
    fn extreme_counters_do_not_overflow() {
        // Untrusted TL counters at the i32 edges must not panic in
        // debug builds or wrap in release builds.
        let mut stream = StreamState::new(UpdateState {
            id: 0,
            pts: Some(0),
            qts: Some(i32::MAX),
            ..UpdateState::default()
        });
        let qts_edge = IncomingUpdate {
            update: Update::UpdateDeleteMessages {
                messages: vec![1],
                pts: 0,
                pts_count: 0,
            },
            channel_id: 0,
            pts: None,
            pts_count: 0,
            qts: Some(i32::MAX),
        };
        assert_eq!(stream.apply(&qts_edge), GapCheck::Duplicate);
        let pts_edge = IncomingUpdate {
            pts: Some(i32::MIN),
            pts_count: 1,
            qts: None,
            ..qts_edge
        };
        assert_eq!(stream.apply(&pts_edge), GapCheck::Duplicate);
        assert_eq!(stream.state.pts, Some(0));
        assert_eq!(stream.state.qts, Some(i32::MAX));
    }
}
