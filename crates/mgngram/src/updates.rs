// Incoming updates: unpacking the `Updates` containers the server sends,
// tracking pts/qts/seq per stream, and detecting gaps that need a
// difference fetch, mirroring Kurigram's session update handling.

use mgngram_tl::TlDeserialize;
use mgngram_tl::generated::types::{Update, Updates};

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
    /// Container date, when present.
    pub date: Option<i32>,
    /// True for `updatesTooLong`: the client must fetch a full difference.
    pub too_long: bool,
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
    match update {
        Update::UpdateNewChannelMessage { message, .. }
        | Update::UpdateEditChannelMessage { message, .. } => message_channel(message),
        Update::UpdateDeleteChannelMessages { channel_id, .. }
        | Update::UpdateReadChannelInbox { channel_id, .. }
        | Update::UpdateReadChannelOutbox { channel_id, .. }
        | Update::UpdateChannelTooLong { channel_id, .. }
        | Update::UpdateChannel { channel_id, .. } => *channel_id,
        _ => 0,
    }
}

fn counters(update: &Update) -> (Option<i32>, i32, Option<i32>) {
    // The common message-carrying updates expose pts/pts_count directly;
    // everything else leaves pts tracking to the container state.
    match update {
        Update::UpdateNewMessage { pts, pts_count, .. }
        | Update::UpdateNewChannelMessage { pts, pts_count, .. }
        | Update::UpdateEditMessage { pts, pts_count, .. }
        | Update::UpdateEditChannelMessage { pts, pts_count, .. }
        | Update::UpdateDeleteMessages { pts, pts_count, .. }
        | Update::UpdateDeleteChannelMessages { pts, pts_count, .. }
        | Update::UpdateReadHistoryInbox { pts, pts_count, .. }
        | Update::UpdateReadHistoryOutbox { pts, pts_count, .. } => (Some(*pts), *pts_count, None),
        Update::UpdateNewEncryptedMessage { qts, .. } => (None, 0, Some(*qts)),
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
            updates, date, seq, ..
        }
        | Updates::UpdatesCombined {
            updates, date, seq, ..
        } => UnpackedUpdates {
            updates: updates.into_iter().map(|update| wrap(*update)).collect(),
            seq: Some(seq),
            date: Some(date),
            too_long: false,
        },
        // Short message forms carry a full message inline; the dispatcher
        // synthesizes the message view from them in `handlers`.
        other @ (Updates::UpdateShortMessage { .. }
        | Updates::UpdateShortChatMessage { .. }
        | Updates::UpdateShortSentMessage { .. }) => UnpackedUpdates {
            updates: Vec::new(),
            seq: None,
            date: match &other {
                Updates::UpdateShortMessage { date, .. }
                | Updates::UpdateShortChatMessage { date, .. }
                | Updates::UpdateShortSentMessage { date, .. } => Some(*date),
                _ => None,
            },
            too_long: false,
        },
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
        if let Some(qts) = update.qts {
            match self.state.qts {
                Some(have) if qts <= have => return GapCheck::Duplicate,
                Some(have) if qts > have + 1 => {
                    return GapCheck::Gap { have, got: qts };
                }
                _ => {}
            }
            self.state.qts = Some(qts);
        }
        let Some(pts) = update.pts else {
            return GapCheck::Applied;
        };
        let expected_start = pts - update.pts_count;
        match self.state.pts {
            Some(have) if pts <= have => GapCheck::Duplicate,
            Some(have) if expected_start > have => GapCheck::Gap { have, got: pts },
            _ => {
                self.state.pts = Some(pts);
                GapCheck::Applied
            }
        }
    }

    /// Checks a container seq against the common stream. A seq of 0 means
    /// the container carries no ordering and always applies.
    pub fn apply_seq(&mut self, seq: i32, date: Option<i32>) -> GapCheck {
        if seq == 0 {
            return GapCheck::Applied;
        }
        match self.state.seq {
            Some(have) if seq <= have => GapCheck::Duplicate,
            Some(have) if seq > have + 1 => GapCheck::Gap { have, got: seq },
            _ => {
                self.state.seq = Some(seq);
                self.state.date = date.or(self.state.date);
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
}
