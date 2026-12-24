// Filters, mirroring Kurigram's `pyrogram.filters` module: the 77 named
// filters plus `create`, `command` and `regex`, composable with `&`, `|`
// and `!` exactly like the Python operators.

use std::collections::{HashSet, VecDeque};
use std::ops::{BitAnd, BitOr, Not};
use std::sync::Arc;

use crate::handlers::{Event, MediaKind, MessageView};
use crate::storage::{PeerType, get_peer_type};

/// Declared bound for every id set in [`FilterContext`]: at most this
/// many ids are kept per set, oldest-inserted evicted first. An evicted
/// fact reads as unknown, never as a stale positive, so filters fail
/// closed and the next container carrying the peer refreshes it.
pub const FILTER_CONTEXT_ID_CAPACITY: usize = 8192;

/// A bounded set of peer ids with FIFO eviction at
/// [`FILTER_CONTEXT_ID_CAPACITY`], so a long-lived client seeing many
/// peers cannot grow filter facts without bound (issue #26 item 9).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoundedIdSet {
    set: HashSet<i64>,
    order: VecDeque<i64>,
}

impl BoundedIdSet {
    /// Inserts `id`, evicting the oldest-inserted id at capacity.
    /// Returns whether the id was newly inserted.
    pub fn insert(&mut self, id: i64) -> bool {
        if !self.set.insert(id) {
            return false;
        }
        self.order.push_back(id);
        while self.set.len() > FILTER_CONTEXT_ID_CAPACITY {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.set.remove(&oldest);
        }
        if self.order.len() > FILTER_CONTEXT_ID_CAPACITY * 2 {
            self.order.retain(|queued| self.set.contains(queued));
        }
        true
    }

    /// Removes `id`. Returns whether it was present.
    pub fn remove(&mut self, id: &i64) -> bool {
        self.set.remove(id)
    }

    /// Whether `id` is currently known.
    #[must_use]
    pub fn contains(&self, id: &i64) -> bool {
        self.set.contains(id)
    }

    /// Drops every id.
    pub fn clear(&mut self) {
        self.set.clear();
        self.order.clear();
    }

    /// How many ids are held, never above the declared capacity.
    #[must_use]
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// Whether no ids are held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }
}

impl FromIterator<i64> for BoundedIdSet {
    fn from_iter<T: IntoIterator<Item = i64>>(iter: T) -> Self {
        let mut set = Self::default();
        for id in iter {
            set.insert(id);
        }
        set
    }
}

/// Facts about the account and chats that some filters need and a raw
/// message does not carry (who "me" is, which chats are forums, where the
/// account is admin). The client fills this in as it learns them.
#[derive(Debug, Clone, Default)]
pub struct FilterContext {
    /// The logged-in account's user id.
    pub me_id: Option<i64>,
    /// The logged-in account's username, for command suffix checks.
    pub me_username: Option<String>,
    /// User ids known to be bots.
    pub bot_ids: BoundedIdSet,
    /// Chat ids known to be forums.
    pub forum_chat_ids: BoundedIdSet,
    /// Chat ids known to be direct-messages chats.
    pub direct_chat_ids: BoundedIdSet,
    /// Chat ids where the account is an administrator.
    pub admin_chat_ids: BoundedIdSet,
    /// Chat ids that are the linked discussion group of a channel.
    pub linked_channel_chat_ids: BoundedIdSet,
    /// Chat ids known to be supergroups (channel peers that are groups,
    /// which the raw peer alone cannot distinguish from broadcast channels).
    pub supergroup_chat_ids: BoundedIdSet,
}

type Predicate = Arc<dyn Fn(&FilterContext, &Event) -> bool + Send + Sync>;

/// A composable filter predicate.
#[derive(Clone)]
pub struct Filter {
    predicate: Predicate,
}

impl Filter {
    /// Wraps a custom predicate, Kurigram's `filters.create`.
    pub fn create(
        predicate: impl Fn(&FilterContext, &Event) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            predicate: Arc::new(predicate),
        }
    }

    /// Wraps a predicate over the message view; non-message events fail.
    pub fn message(
        predicate: impl Fn(&FilterContext, &MessageView) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self::create(move |context, event| {
            event.message().is_some_and(|view| predicate(context, view))
        })
    }

    /// Runs the filter.
    #[must_use]
    pub fn check(&self, context: &FilterContext, event: &Event) -> bool {
        (self.predicate)(context, event)
    }
}

impl BitAnd for Filter {
    type Output = Self;
    fn bitand(self, other: Self) -> Self {
        Self::create(move |context, event| {
            self.check(context, event) && other.check(context, event)
        })
    }
}

impl BitOr for Filter {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self::create(move |context, event| {
            self.check(context, event) || other.check(context, event)
        })
    }
}

impl Not for Filter {
    type Output = Self;
    fn not(self) -> Self {
        Self::create(move |context, event| !self.check(context, event))
    }
}

fn media_filter(kind: MediaKind) -> Filter {
    Filter::message(move |_, view| view.media == Some(kind))
}

fn service_filter(action: &'static str) -> Filter {
    Filter::message(move |_, view| view.service_action == Some(action))
}

/// Matches everything.
#[must_use]
pub fn all() -> Filter {
    Filter::create(|_, _| true)
}

/// Sent by the account itself.
#[must_use]
pub fn me() -> Filter {
    Filter::message(|context, view| {
        view.out || (context.me_id.is_some() && view.from_id == context.me_id)
    })
}

/// Sent by a bot.
#[must_use]
pub fn bot() -> Filter {
    Filter::message(|context, view| view.from_id.is_some_and(|id| context.bot_ids.contains(&id)))
}

/// Sent as a chat/channel.
#[must_use]
pub fn sender_chat() -> Filter {
    Filter::message(|_, view| view.sender_chat_id.is_some())
}

/// Incoming message.
#[must_use]
pub fn incoming() -> Filter {
    Filter::message(|_, view| !view.out)
}

/// Outgoing message.
#[must_use]
pub fn outgoing() -> Filter {
    Filter::message(|_, view| view.out)
}

/// Has text. A web-page preview still counts as text, like Kurigram,
/// where the preview rides on a text message instead of replacing it.
#[must_use]
pub fn text() -> Filter {
    Filter::message(|_, view| {
        !view.text.is_empty() && matches!(view.media, None | Some(MediaKind::WebPage))
    })
}

/// Is a reply.
#[must_use]
pub fn reply() -> Filter {
    Filter::message(|_, view| view.reply_to_id.is_some() || view.reply_to_story)
}

/// Forwarded.
#[must_use]
pub fn forwarded() -> Filter {
    Filter::message(|_, view| view.forwarded)
}

/// Media with a caption.
#[must_use]
pub fn caption() -> Filter {
    Filter::message(|_, view| {
        !view.text.is_empty() && view.media.is_some_and(|kind| kind != MediaKind::WebPage)
    })
}

/// Self-destructing media.
#[must_use]
pub fn self_destruction() -> Filter {
    // The media self-destruct timer, not message retention: Kurigram
    // tests photo/voice/video/video-note `ttl_seconds` only.
    Filter::message(|_, view| {
        view.media_ttl_seconds.is_some()
            && matches!(
                view.media,
                Some(MediaKind::Photo | MediaKind::Voice | MediaKind::Video | MediaKind::VideoNote)
            )
    })
}

/// Audio file.
#[must_use]
pub fn audio() -> Filter {
    media_filter(MediaKind::Audio)
}

/// Document.
#[must_use]
pub fn document() -> Filter {
    media_filter(MediaKind::Document)
}

/// Photo.
#[must_use]
pub fn photo() -> Filter {
    media_filter(MediaKind::Photo)
}

/// Sticker.
#[must_use]
pub fn sticker() -> Filter {
    media_filter(MediaKind::Sticker)
}

/// Animation.
#[must_use]
pub fn animation() -> Filter {
    media_filter(MediaKind::Animation)
}

/// Game.
#[must_use]
pub fn game() -> Filter {
    media_filter(MediaKind::Game)
}

/// Giveaway.
#[must_use]
pub fn giveaway() -> Filter {
    media_filter(MediaKind::Giveaway)
}

/// Giveaway winners.
#[must_use]
pub fn giveaway_winners() -> Filter {
    media_filter(MediaKind::GiveawayWinners)
}

/// Gift code service message.
#[must_use]
pub fn gift_code() -> Filter {
    service_filter("gift_code")
}

/// Gift service message.
#[must_use]
pub fn gift() -> Filter {
    service_filter("gift")
}

/// Users shared service message.
#[must_use]
pub fn users_shared() -> Filter {
    service_filter("users_shared")
}

/// Chat shared service message.
#[must_use]
pub fn chat_shared() -> Filter {
    Filter::message(|_, view| view.service_action == Some("chat_shared"))
}

/// Video.
#[must_use]
pub fn video() -> Filter {
    media_filter(MediaKind::Video)
}

/// Part of an album.
#[must_use]
pub fn media_group() -> Filter {
    Filter::message(|_, view| view.grouped_id.is_some())
}

/// Voice note.
#[must_use]
pub fn voice() -> Filter {
    media_filter(MediaKind::Voice)
}

/// Video note.
#[must_use]
pub fn video_note() -> Filter {
    media_filter(MediaKind::VideoNote)
}

/// Contact.
#[must_use]
pub fn contact() -> Filter {
    media_filter(MediaKind::Contact)
}

/// Location.
#[must_use]
pub fn location() -> Filter {
    media_filter(MediaKind::Location)
}

/// Live location.
#[must_use]
pub fn live_location() -> Filter {
    media_filter(MediaKind::LiveLocation)
}

/// Venue.
#[must_use]
pub fn venue() -> Filter {
    media_filter(MediaKind::Venue)
}

/// Web page preview.
#[must_use]
pub fn web_page() -> Filter {
    media_filter(MediaKind::WebPage)
}

/// Poll.
#[must_use]
pub fn poll() -> Filter {
    media_filter(MediaKind::Poll)
}

/// Dice.
#[must_use]
pub fn dice() -> Filter {
    media_filter(MediaKind::Dice)
}

/// Reply with a quote.
#[must_use]
pub fn quote() -> Filter {
    Filter::message(|_, view| view.has_quote)
}

/// Media with a spoiler.
#[must_use]
pub fn media_spoiler() -> Filter {
    Filter::message(|_, view| view.media_spoiler)
}

/// Private chat.
#[must_use]
pub fn private() -> Filter {
    Filter::message(|_, view| get_peer_type(view.chat_id) == Some(PeerType::User))
}

/// Group or supergroup.
#[must_use]
pub fn group() -> Filter {
    // Chat category comes from the chat type alone: a basic group, or a
    // channel peer known to be a supergroup/forum (linked discussion
    // groups included). Who sent the message changes nothing.
    Filter::message(|context, view| {
        get_peer_type(view.chat_id) == Some(PeerType::Chat)
            || (get_peer_type(view.chat_id) == Some(PeerType::Channel)
                && (context.supergroup_chat_ids.contains(&view.chat_id)
                    || context.forum_chat_ids.contains(&view.chat_id)))
    })
}

/// Channel post.
#[must_use]
pub fn channel() -> Filter {
    Filter::message(|context, view| {
        get_peer_type(view.chat_id) == Some(PeerType::Channel)
            && !context.supergroup_chat_ids.contains(&view.chat_id)
            && !context.forum_chat_ids.contains(&view.chat_id)
            && !context.direct_chat_ids.contains(&view.chat_id)
    })
}

/// Direct-messages chat.
#[must_use]
pub fn direct() -> Filter {
    Filter::message(|context, view| context.direct_chat_ids.contains(&view.chat_id))
}

/// Forum supergroup.
#[must_use]
pub fn forum() -> Filter {
    Filter::message(|context, view| context.forum_chat_ids.contains(&view.chat_id))
}

/// Story media.
#[must_use]
pub fn story() -> Filter {
    media_filter(MediaKind::Story)
}

/// New members joined.
#[must_use]
pub fn new_chat_members() -> Filter {
    service_filter("new_chat_members")
}

/// A member left.
#[must_use]
pub fn left_chat_member() -> Filter {
    service_filter("left_chat_member")
}

/// Chat title changed.
#[must_use]
pub fn new_chat_title() -> Filter {
    service_filter("new_chat_title")
}

/// Chat photo changed.
#[must_use]
pub fn new_chat_photo() -> Filter {
    service_filter("new_chat_photo")
}

/// Chat photo deleted.
#[must_use]
pub fn delete_chat_photo() -> Filter {
    service_filter("delete_chat_photo")
}

/// Basic group created.
#[must_use]
pub fn group_chat_created() -> Filter {
    service_filter("group_chat_created")
}

/// Supergroup created.
#[must_use]
pub fn supergroup_chat_created() -> Filter {
    Filter::message(|context, view| {
        view.service_action == Some("channel_chat_created")
            && context.supergroup_chat_ids.contains(&view.chat_id)
    })
}

/// Channel created.
#[must_use]
pub fn channel_chat_created() -> Filter {
    Filter::message(|context, view| {
        view.service_action == Some("channel_chat_created")
            && !context.supergroup_chat_ids.contains(&view.chat_id)
    })
}

/// Migrated to a supergroup.
#[must_use]
pub fn migrate_to_chat_id() -> Filter {
    service_filter("migrate_to_chat_id")
}

/// Migrated from a basic group.
#[must_use]
pub fn migrate_from_chat_id() -> Filter {
    service_filter("migrate_from_chat_id")
}

/// Pinned message service event.
#[must_use]
pub fn pinned_message() -> Filter {
    service_filter("pinned_message")
}

/// Game high score.
#[must_use]
pub fn game_high_score() -> Filter {
    service_filter("game_high_score")
}

/// Has a reply keyboard.
#[must_use]
pub fn reply_keyboard() -> Filter {
    Filter::message(|_, view| view.reply_keyboard)
}

/// Has an inline keyboard.
#[must_use]
pub fn inline_keyboard() -> Filter {
    Filter::message(|_, view| view.inline_keyboard)
}

/// The account was mentioned.
#[must_use]
pub fn mentioned() -> Filter {
    Filter::message(|_, view| view.mentioned)
}

/// Sent via an inline bot.
#[must_use]
pub fn via_bot() -> Filter {
    Filter::message(|_, view| view.via_bot_id.is_some())
}

/// The account is an admin in this chat.
#[must_use]
pub fn admin() -> Filter {
    Filter::message(|context, view| context.admin_chat_ids.contains(&view.chat_id))
}

/// Video chat started.
#[must_use]
pub fn video_chat_started() -> Filter {
    service_filter("video_chat_started")
}

/// Video chat ended.
#[must_use]
pub fn video_chat_ended() -> Filter {
    Filter::message(|_, view| view.service_action == Some("video_chat_ended"))
}

/// Business message.
#[must_use]
pub fn business() -> Filter {
    Filter::message(|_, view| view.business_connection_id.is_some())
}

/// Members invited to a video chat.
#[must_use]
pub fn video_chat_members_invited() -> Filter {
    service_filter("video_chat_members_invited")
}

/// Successful payment.
#[must_use]
pub fn successful_payment() -> Filter {
    service_filter("successful_payment")
}

/// Any service message.
#[must_use]
pub fn service() -> Filter {
    Filter::message(|_, view| view.service_action.is_some())
}

/// Any media.
#[must_use]
pub fn media() -> Filter {
    Filter::message(|_, view| view.media.is_some())
}

/// Scheduled message.
#[must_use]
pub fn scheduled() -> Filter {
    Filter::message(|_, view| view.scheduled)
}

/// Sent from the scheduled queue.
#[must_use]
pub fn from_scheduled() -> Filter {
    Filter::message(|_, view| view.from_scheduled)
}

/// Paid message.
#[must_use]
pub fn paid_message() -> Filter {
    Filter::message(|_, view| view.paid)
}

/// In a channel's linked discussion group.
#[must_use]
pub fn linked_channel() -> Filter {
    Filter::message(|context, view| context.linked_channel_chat_ids.contains(&view.chat_id))
}

/// Gift purchase offer.
#[must_use]
pub fn gift_offer() -> Filter {
    Filter::message(|_, view| view.service_action == Some("gift_offer"))
}

/// Gift offer accepted.
#[must_use]
pub fn gift_offer_accepted() -> Filter {
    Filter::message(|_, view| view.service_action == Some("gift_offer_accepted"))
}

/// Gift offer rejected.
#[must_use]
pub fn gift_offer_rejected() -> Filter {
    Filter::message(|_, view| view.service_action == Some("gift_offer_rejected"))
}

/// Ephemeral message.
#[must_use]
pub fn ephemeral() -> Filter {
    Filter::message(|_, view| view.ephemeral)
}

/// Bot command filter, Kurigram's `filters.command`: matches `/name`,
/// `/name@botusername` and the given prefixes, case-insensitively.
#[must_use]
pub fn command(commands: &[&str], prefixes: &[char]) -> Filter {
    let commands: Vec<String> = commands.iter().map(|name| name.to_lowercase()).collect();
    let prefixes: Vec<char> = if prefixes.is_empty() {
        vec!['/']
    } else {
        prefixes.to_vec()
    };
    Filter::message(move |context, view| {
        let text = view.text.trim_start();
        let Some(first) = text.chars().next() else {
            return false;
        };
        if !prefixes.contains(&first) {
            return false;
        }
        let rest = &text[first.len_utf8()..];
        let word = rest.split_whitespace().next().unwrap_or("");
        let (name, suffix) = match word.split_once('@') {
            Some((name, suffix)) => (name, Some(suffix)),
            None => (word, None),
        };
        if !commands.contains(&name.to_lowercase()) {
            return false;
        }
        // A `/cmd@OtherBot` command is addressed to that bot, not us:
        // the suffix must name this account, like Kurigram's check
        // against `client.me.username`.
        match suffix {
            None => true,
            Some(suffix) => context
                .me_username
                .as_deref()
                .is_some_and(|mine| mine.eq_ignore_ascii_case(suffix)),
        }
    })
}

/// Text matching a regular expression, Kurigram's `filters.regex`, backed
/// by a real regex engine. An invalid pattern matches nothing; use
/// [`regex_checked`] to surface the compile error instead.
#[must_use]
pub fn regex(pattern: &str) -> Filter {
    match regex::Regex::new(pattern) {
        Ok(compiled) => Filter::message(move |_, view| compiled.is_match(&view.text)),
        Err(_) => Filter::message(|_, _| false),
    }
}

/// [`regex`] with the compile error returned to the caller.
///
/// # Errors
/// Returns the regex compile error for an invalid pattern.
pub fn regex_checked(pattern: &str) -> Result<Filter, regex::Error> {
    let compiled = regex::Regex::new(pattern)?;
    Ok(Filter::message(move |_, view| {
        compiled.is_match(&view.text)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::MessageView;

    fn event(view: MessageView) -> Event {
        Event::Message(view)
    }

    #[test]
    fn combinators_and_command() {
        let context = FilterContext {
            me_id: Some(42),
            me_username: Some("SomeBot".to_string()),
            ..FilterContext::default()
        };
        let view = MessageView {
            id: 1,
            chat_id: -100_123,
            from_id: Some(7),
            text: "/Start@SomeBot hello".to_string(),
            ..MessageView::default()
        };
        assert!(command(&["start"], &[]).check(&context, &event(view.clone())));
        assert!(!command(&["stop"], &[]).check(&context, &event(view.clone())));
        assert!((incoming() & text()).check(&context, &event(view.clone())));
        assert!((outgoing() | incoming()).check(&context, &event(view.clone())));
        assert!((!outgoing()).check(&context, &event(view)));
    }

    #[test]
    fn chat_type_filters() {
        let context = FilterContext::default();
        let private_view = MessageView {
            chat_id: 42,
            text: "hi".to_string(),
            ..MessageView::default()
        };
        assert!(private().check(&context, &event(private_view)));
        let channel_view = MessageView {
            chat_id: -1_000_000_001_234,
            sender_chat_id: Some(-1_000_000_001_234),
            text: "post".to_string(),
            ..MessageView::default()
        };
        assert!(channel().check(&context, &event(channel_view.clone())));
        assert!(!group().check(&context, &event(channel_view)));
    }
    #[test]
    fn channel_filter_excludes_direct_monoforum() {
        // Issue #26 item 11: a monoforum (direct-messages chat)
        // falsely matched filters::channel().
        let context = FilterContext {
            direct_chat_ids: [-1_000_000_001_234].into_iter().collect(),
            ..FilterContext::default()
        };
        let view = MessageView {
            chat_id: -1_000_000_001_234,
            text: "direct".to_string(),
            ..MessageView::default()
        };
        assert!(direct().check(&context, &event(view.clone())));
        assert!(!channel().check(&context, &event(view)));
    }

    #[test]
    fn regex_is_a_real_engine() {
        let context = FilterContext::default();
        let view = MessageView {
            text: "order 12345 confirmed".to_string(),
            ..MessageView::default()
        };
        assert!(regex(r"\d{5}").check(&context, &event(view.clone())));
        assert!(regex(r"^order \d+ confirmed$").check(&context, &event(view.clone())));
        assert!(!regex(r"^\d+$").check(&context, &event(view)));
        assert!(regex_checked("([").is_err());
        assert!(!regex("([").check(&context, &event(MessageView::default())));
    }

    #[test]
    fn service_filters_match_real_actions() {
        let context = FilterContext {
            supergroup_chat_ids: [-1_000_000_001_234].into_iter().collect(),
            ..FilterContext::default()
        };
        let created = MessageView {
            chat_id: -1_000_000_001_234,
            service_action: Some("channel_chat_created"),
            ..MessageView::default()
        };
        assert!(supergroup_chat_created().check(&context, &event(created.clone())));
        assert!(!channel_chat_created().check(&context, &event(created)));
        for (filter, action) in [
            (chat_shared(), "chat_shared"),
            (video_chat_ended(), "video_chat_ended"),
            (gift_offer(), "gift_offer"),
            (gift_offer_accepted(), "gift_offer_accepted"),
            (gift_offer_rejected(), "gift_offer_rejected"),
        ] {
            let view = MessageView {
                service_action: Some(action),
                ..MessageView::default()
            };
            assert!(filter.check(&context, &event(view)), "{action}");
        }
        let spoiler = MessageView {
            media_spoiler: true,
            ..MessageView::default()
        };
        assert!(media_spoiler().check(&context, &event(spoiler)));
    }

    #[test]
    fn coderabbit_filter_fixes() {
        // me(): unknown identity must not match a sender-less incoming message.
        let context = FilterContext::default();
        let channel_post = MessageView {
            chat_id: -1_000_000_001_234,
            sender_chat_id: Some(-1_000_000_001_234),
            text: "post".to_string(),
            ..MessageView::default()
        };
        assert!(!me().check(&context, &event(channel_post.clone())));
        assert!((!me()).check(&context, &event(channel_post)));

        // Web page preview is text, not a caption.
        let preview = MessageView {
            text: "see https://example.com".to_string(),
            media: Some(MediaKind::WebPage),
            ..MessageView::default()
        };
        assert!(text().check(&context, &event(preview.clone())));
        assert!(!caption().check(&context, &event(preview)));
        assert!(web_page().check(
            &context,
            &event(MessageView {
                media: Some(MediaKind::WebPage),
                ..MessageView::default()
            })
        ));

        // Story replies count as replies.
        let story_reply = MessageView {
            reply_to_story: true,
            ..MessageView::default()
        };
        assert!(reply().check(&context, &event(story_reply)));

        // Self-destruction is the media timer, not message retention.
        let photo_ttl = MessageView {
            media: Some(MediaKind::Photo),
            media_ttl_seconds: Some(10),
            ..MessageView::default()
        };
        assert!(self_destruction().check(&context, &event(photo_ttl)));
        let retention = MessageView {
            text: "hi".to_string(),
            ttl_period: Some(3600),
            ..MessageView::default()
        };
        assert!(!self_destruction().check(&context, &event(retention)));

        // Chat category comes from chat type, not the sender.
        let context = FilterContext {
            supergroup_chat_ids: [-1_000_000_001_234, -1_000_000_005_678]
                .into_iter()
                .collect(),
            linked_channel_chat_ids: [-1_000_000_005_678].into_iter().collect(),
            ..FilterContext::default()
        };
        let anonymous = MessageView {
            chat_id: -1_000_000_001_234,
            sender_chat_id: Some(-1_000_000_001_234),
            text: "anon".to_string(),
            ..MessageView::default()
        };
        assert!(group().check(&context, &event(anonymous.clone())));
        assert!(!channel().check(&context, &event(anonymous)));
        let linked = MessageView {
            chat_id: -1_000_000_005_678,
            text: "discussion".to_string(),
            ..MessageView::default()
        };
        assert!(group().check(&context, &event(linked)));
        let broadcast = MessageView {
            chat_id: -1_000_000_009_999,
            text: "post".to_string(),
            ..MessageView::default()
        };
        assert!(channel().check(&context, &event(broadcast.clone())));
        assert!(!group().check(&context, &event(broadcast)));
        let basic = MessageView {
            chat_id: -99,
            text: "hi".to_string(),
            ..MessageView::default()
        };
        assert!(group().check(&context, &event(basic)));

        // Command bot username must match ours when present.
        let context = FilterContext {
            me_username: Some("MyBot".to_string()),
            ..FilterContext::default()
        };
        for (text_value, expected) in [
            ("/start", true),
            ("/start@mybot hi", true),
            ("/start@OtherBot hi", false),
        ] {
            let view = MessageView {
                text: text_value.to_string(),
                ..MessageView::default()
            };
            assert_eq!(
                command(&["start"], &[]).check(&context, &event(view)),
                expected,
                "{text_value}"
            );
        }
        // Unknown own username: a suffixed command is not ours to claim.
        let view = MessageView {
            text: "/start@SomeBot".to_string(),
            ..MessageView::default()
        };
        assert!(!command(&["start"], &[]).check(&FilterContext::default(), &event(view)));
    }

    #[test]
    #[allow(clippy::cast_possible_wrap)]
    fn bounded_id_set_evicts_oldest_at_declared_capacity() {
        let mut set = BoundedIdSet::default();
        for id in 0..(FILTER_CONTEXT_ID_CAPACITY as i64 + 5) {
            set.insert(id);
        }
        assert_eq!(set.len(), FILTER_CONTEXT_ID_CAPACITY);
        assert!(!set.contains(&0));
        assert!(!set.contains(&4));
        assert!(set.contains(&5));
        assert!(set.contains(&(FILTER_CONTEXT_ID_CAPACITY as i64 + 4)));
        // Re-inserting a held id does not refresh its eviction order.
        assert!(!set.insert(5));
        set.insert(FILTER_CONTEXT_ID_CAPACITY as i64 + 5);
        assert!(!set.contains(&5));
        // Remove/clear churn cannot grow the order queue without bound.
        for id in 0..(FILTER_CONTEXT_ID_CAPACITY as i64 * 3) {
            set.insert(1_000_000 + id);
            set.remove(&(1_000_000 + id));
        }
        assert!(set.len() <= FILTER_CONTEXT_ID_CAPACITY);
        assert!(set.order.len() <= FILTER_CONTEXT_ID_CAPACITY * 2 + 1);
    }
}
