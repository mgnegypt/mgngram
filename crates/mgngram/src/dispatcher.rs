// The dispatcher, mirroring Kurigram's `pyrogram.dispatcher.Dispatcher`:
// handlers live in numbered groups, groups run in ascending order, the
// first matching handler in a group runs, and `StopPropagation` ends the
// whole dispatch. Raw handlers see every update before classification.

use std::collections::BTreeMap;

use mgngram_tl::generated::types::Update;

use crate::filters::FilterContext;
use crate::handlers::{Event, Handler, HandlerKind, Propagation, classify, message_view_of};

/// Handler groups and the filter context they check against.
#[derive(Default)]
pub struct Dispatcher {
    groups: BTreeMap<i32, Vec<Handler>>,
    /// Facts filters need about the account and chats.
    pub context: FilterContext,
}

impl Dispatcher {
    /// Creates an empty dispatcher.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a handler to a group (default group in Kurigram is 0). Returns
    /// the handler's index inside the group, for later removal.
    pub fn add_handler(&mut self, handler: Handler, group: i32) -> usize {
        let handlers = self.groups.entry(group).or_default();
        handlers.push(handler);
        handlers.len() - 1
    }

    /// Removes the handler at `index` in `group`. Returns false when there
    /// is no such handler.
    pub fn remove_handler(&mut self, group: i32, index: usize) -> bool {
        match self.groups.get_mut(&group) {
            Some(handlers) if index < handlers.len() => {
                handlers.remove(index);
                true
            }
            _ => false,
        }
    }

    /// Number of registered handlers across all groups.
    #[must_use]
    pub fn handler_count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    fn dispatch_event(&mut self, kind: HandlerKind, event: &Event) -> usize {
        let mut ran = 0;
        // Snapshot group keys so callbacks cannot disturb iteration order;
        // handlers themselves are borrowed mutably one group at a time.
        let group_ids: Vec<i32> = self.groups.keys().copied().collect();
        for group_id in group_ids {
            let Some(handlers) = self.groups.get_mut(&group_id) else {
                continue;
            };
            for handler in handlers.iter_mut() {
                if handler.kind != kind && handler.kind != HandlerKind::Any {
                    continue;
                }
                if let Some(filter) = &handler.filter
                    && !filter.check(&self.context, event)
                {
                    continue;
                }
                ran += 1;
                if (handler.callback)(event) == Propagation::Stop {
                    return ran;
                }
                // One handler per group, like Kurigram.
                break;
            }
        }
        ran
    }

    /// Dispatches one raw TL update: raw handlers first, then the classified
    /// handler kind with its extracted message view when it has one.
    /// Returns how many callbacks ran.
    pub fn dispatch_update(&mut self, update: Update) -> usize {
        let mut ran = self.dispatch_event(
            HandlerKind::RawUpdate,
            &Event::Raw(Box::new(update.clone())),
        );
        let Some(kind) = classify(&update) else {
            return ran;
        };
        let event = match message_view_of(&update) {
            Some(view) => Event::Message(view),
            None => Event::Raw(Box::new(update)),
        };
        ran += self.dispatch_event(kind, &event);
        ran
    }

    /// Dispatches a lifecycle event (connect/start/stop/disconnect).
    pub fn dispatch_lifecycle(&mut self, kind: HandlerKind) -> usize {
        self.dispatch_event(kind, &Event::Lifecycle)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::filters;
    use mgngram_tl::generated::types::{Message as TlMessage, Peer};

    fn message_update(text: &str, out: bool) -> Update {
        Update::UpdateNewMessage {
            message: Box::new(TlMessage::Message {
                out,
                mentioned: false,
                media_unread: false,
                silent: false,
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
                id: 10,
                from_id: Some(Box::new(Peer::PeerUser { user_id: 7 })),
                from_boosts_applied: None,
                from_rank: None,
                peer_id: Box::new(Peer::PeerUser { user_id: 7 }),
                saved_peer_id: None,
                fwd_from: None,
                via_bot_id: None,
                via_business_bot_id: None,
                guestchat_via_from: None,
                reply_to: None,
                date: 1_700_000_000,
                message: text.to_string(),
                media: None,
                reply_markup: None,
                entities: None,
                views: None,
                forwards: None,
                replies: None,
                edit_date: None,
                post_author: None,
                grouped_id: None,
                reactions: None,
                restriction_reason: None,
                ttl_period: None,
                quick_reply_shortcut_id: None,
                effect: None,
                factcheck: None,
                report_delivery_until_date: None,
                paid_message_stars: None,
                suggested_post: None,
                schedule_repeat_period: None,
                summary_from_language: None,
                rich_message: None,
            }),
            pts: 1,
            pts_count: 1,
        }
    }

    #[test]
    fn groups_filters_and_stop_propagation() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();

        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message_filtered(filters::command(&["start"], &[]), move |view| {
                seen.lock().unwrap().push(format!("cmd:{}", view.text));
                Propagation::Continue
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("second-in-group-0".to_string());
                Propagation::Continue
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("group-1".to_string());
                Propagation::Stop
            }),
            1,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("group-2".to_string());
                Propagation::Continue
            }),
            2,
        );

        let ran = dispatcher.dispatch_update(message_update("/start hi", false));
        assert_eq!(ran, 2);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["cmd:/start hi".to_string(), "group-1".to_string()]
        );
    }

    #[test]
    fn raw_handlers_see_unclassified_updates() {
        let count = Arc::new(Mutex::new(0));
        let seen = count.clone();
        let mut dispatcher = Dispatcher::new();
        dispatcher.add_handler(
            Handler::new(HandlerKind::RawUpdate, move |_| {
                *seen.lock().unwrap() += 1;
                Propagation::Continue
            }),
            0,
        );
        dispatcher.dispatch_update(Update::UpdateDcOptions { dc_options: vec![] });
        assert_eq!(*count.lock().unwrap(), 1);
    }
}
