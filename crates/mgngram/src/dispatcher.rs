// The dispatcher, mirroring Kurigram's `pyrogram.dispatcher.Dispatcher`
// handler worker exactly: one pass over groups in ascending order; in each
// group the first handler whose kind matches (the classified kind, a raw
// handler, or the Rust-side `Any` extension) and whose filter passes runs;
// a normal return (`Propagation::NextGroup`) ends the group,
// `Propagation::Continue` (Kurigram `ContinuePropagation`) moves to the
// next matching handler in the same group, and `Propagation::Stop`
// (Kurigram `StopPropagation`) ends the whole dispatch. Error handlers
// never run in this pass; they run only from the exception path
// (`dispatch_error`), like Kurigram.

use std::collections::BTreeMap;

use mgngram_tl::generated::types::Update;

use crate::filters::FilterContext;
use crate::handlers::{
    Event, Handler, HandlerKind, Propagation, chat_member_view_of, classify, message_view_of,
};

/// Stable identity of one registered handler, returned by
/// `Dispatcher::add_handler` and passed to `Dispatcher::remove_handler`.
/// Ids increase monotonically and are never reused, so removing one
/// handler can never shift another handler into a stale id's place
/// (issue #26 item 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HandlerId(u64);

/// Handler groups and the filter context they check against.
#[derive(Default)]
pub struct Dispatcher {
    groups: BTreeMap<i32, Vec<(HandlerId, Handler)>>,
    next_id: u64,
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
    /// the handler's stable id, for later removal.
    ///
    /// # Panics
    ///
    /// Panics if the monotonic handler id space is exhausted, rather
    /// than reusing an id a stale removal could still hold.
    pub fn add_handler(&mut self, handler: Handler, group: i32) -> HandlerId {
        let id = HandlerId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("handler id space exhausted");
        self.groups.entry(group).or_default().push((id, handler));
        id
    }

    /// Removes the handler with `id` from `group`. Returns false when
    /// there is no such handler in that group.
    pub fn remove_handler(&mut self, group: i32, id: HandlerId) -> bool {
        match self.groups.get_mut(&group) {
            Some(handlers) => match handlers.iter().position(|(known, _)| *known == id) {
                Some(index) => {
                    handlers.remove(index);
                    true
                }
                None => false,
            },
            None => false,
        }
    }

    /// Number of registered handlers across all groups.
    #[must_use]
    pub fn handler_count(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    /// One pass over the groups for one update. `classified` is the
    /// handler kind and event classification produced, when any; raw and
    /// `Any` handlers match regardless, in the same group order, so a raw
    /// handler and a message handler in one group compete for that group
    /// exactly like Kurigram, and `Any` runs at most once per update.
    fn dispatch_pass(
        &mut self,
        classified: Option<&(HandlerKind, Event)>,
        raw: &Event,
        ran: &mut usize,
    ) {
        // The `Any` extension runs exactly once per update, across all
        // groups, not once per group.
        let mut any_ran = false;
        let group_ids: Vec<i32> = self.groups.keys().copied().collect();
        for group_id in group_ids {
            let Some(handlers) = self.groups.get_mut(&group_id) else {
                continue;
            };
            for (_, handler) in handlers.iter_mut() {
                if handler.kind == HandlerKind::Error {
                    continue;
                }
                if handler.kind == HandlerKind::Any && any_ran {
                    continue;
                }
                // `Any` is an update extension: it must never match a
                // lifecycle dispatch or consume the group ahead of the
                // real lifecycle handler (issue #26 item 12).
                if handler.kind == HandlerKind::Any && matches!(raw, Event::Lifecycle) {
                    continue;
                }
                let event = if handler.kind == HandlerKind::RawUpdate {
                    // Raw handlers receive raw updates only; a lifecycle
                    // dispatch must never let one consume the group.
                    if !matches!(raw, Event::Raw(_)) {
                        continue;
                    }
                    raw
                } else if handler.kind == HandlerKind::Any {
                    classified.map_or(raw, |(_, event)| event)
                } else if classified.is_some_and(|(kind, _)| *kind == handler.kind) {
                    &classified.unwrap().1
                } else {
                    continue;
                };
                if let Some(filter) = &handler.filter
                    && !filter.check(&self.context, event)
                {
                    continue;
                }
                *ran += 1;
                if handler.kind == HandlerKind::Any {
                    any_ran = true;
                }
                match (handler.callback)(event) {
                    Propagation::Stop => return,
                    Propagation::Continue => {}
                    Propagation::NextGroup => break,
                }
            }
        }
    }

    /// Dispatches one raw TL update in a single group-ordered pass: raw
    /// handlers receive the raw update, classified handlers their parsed
    /// event, `Any` handlers the classified event when one exists.
    /// Returns how many callbacks ran.
    pub fn dispatch_update(&mut self, update: Update) -> usize {
        let raw = Event::Raw(Box::new(update.clone()));
        let classified = classify(&update).map(|kind| {
            let event = if let Some(view) = message_view_of(&update) {
                Event::Message(view)
            } else if let Some(view) = chat_member_view_of(&update) {
                Event::ChatMember(view)
            } else {
                Event::Raw(Box::new(update))
            };
            (kind, event)
        });
        let mut ran = 0;
        self.dispatch_pass(classified.as_ref(), &raw, &mut ran);
        ran
    }

    /// Dispatches an error to error handlers only, Kurigram's exception
    /// path. The event describes the failure context; callbacks return
    /// `Propagation::Stop` when they handled it.
    pub fn dispatch_error(&mut self, event: &Event) -> usize {
        let mut ran = 0;
        let group_ids: Vec<i32> = self.groups.keys().copied().collect();
        for group_id in group_ids {
            let Some(handlers) = self.groups.get_mut(&group_id) else {
                continue;
            };
            for (_, handler) in handlers.iter_mut() {
                if handler.kind != HandlerKind::Error {
                    continue;
                }
                // A panicking filter is isolated the same way as a
                // panicking callback and counts as no match: the
                // exception path must never unwind into the pump
                // before reconnection is scheduled (issue #26).
                if let Some(filter) = &handler.filter {
                    let context = &self.context;
                    let passes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        filter.check(context, event)
                    }));
                    if !matches!(passes, Ok(true)) {
                        continue;
                    }
                }
                ran += 1;
                // A panicking error handler is isolated per handler:
                // later error handlers still run, and the exception
                // path itself never crashes the caller (issue #26).
                let callback = &mut handler.callback;
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(event))) {
                    Ok(Propagation::Stop) => return ran,
                    Ok(Propagation::Continue) | Err(_) => {}
                    Ok(Propagation::NextGroup) => break,
                }
            }
        }
        ran
    }

    /// Dispatches a lifecycle event (connect/start/stop/disconnect).
    /// A panicking lifecycle handler is caught and routed to error
    /// handlers: a Disconnect panic must never kill the updates pump
    /// before reconnection is scheduled (issue #26 item 7).
    pub fn dispatch_lifecycle(&mut self, kind: HandlerKind) -> usize {
        // The counter lives outside the unwind boundary, so a panic
        // still reports the callbacks that ran before it.
        let mut ran = 0;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.dispatch_pass(Some(&(kind, Event::Lifecycle)), &Event::Lifecycle, &mut ran);
        }));
        if result.is_err() {
            self.dispatch_error(&Event::Lifecycle);
        }
        ran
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
                Propagation::NextGroup
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("second-in-group-0".to_string());
                Propagation::NextGroup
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
                Propagation::NextGroup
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
                Propagation::NextGroup
            }),
            0,
        );
        dispatcher.dispatch_update(Update::UpdateDcOptions { dc_options: vec![] });
        assert_eq!(*count.lock().unwrap(), 1);
    }
    #[test]
    fn any_handler_runs_once_and_raw_competes_in_group() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Any, move |_| {
                seen.lock().unwrap().push("any".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("message-g0".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::RawUpdate, move |_| {
                seen.lock().unwrap().push("raw-g1".to_string());
                Propagation::NextGroup
            }),
            1,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("message-g1".to_string());
                Propagation::NextGroup
            }),
            1,
        );
        let ran = dispatcher.dispatch_update(message_update("hi", false));
        // Any wins group 0 (once, not twice), raw wins group 1 over the
        // message handler in the same group.
        assert_eq!(ran, 2);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["any".to_string(), "raw-g1".to_string()]
        );
    }

    #[test]
    fn continue_within_group_and_stop_across_boundary() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::RawUpdate, move |_| {
                seen.lock().unwrap().push("raw".to_string());
                Propagation::Continue
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("message".to_string());
                Propagation::Stop
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("later".to_string());
                Propagation::NextGroup
            }),
            1,
        );
        let ran = dispatcher.dispatch_update(message_update("hi", false));
        assert_eq!(ran, 2);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["raw".to_string(), "message".to_string()]
        );
    }

    #[test]
    fn error_handlers_only_run_on_error_path() {
        let count = Arc::new(Mutex::new(0));
        let seen = count.clone();
        let mut dispatcher = Dispatcher::new();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, move |_| {
                *seen.lock().unwrap() += 1;
                Propagation::Stop
            }),
            0,
        );
        assert_eq!(dispatcher.dispatch_update(message_update("hi", false)), 0);
        assert_eq!(*count.lock().unwrap(), 0);
        assert_eq!(dispatcher.dispatch_error(&Event::Lifecycle), 1);
        assert_eq!(*count.lock().unwrap(), 1);
    }

    #[test]
    fn raw_handler_does_not_block_lifecycle() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::RawUpdate, move |_| {
                seen.lock().unwrap().push("raw".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Start, move |_| {
                seen.lock().unwrap().push("start".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        assert_eq!(dispatcher.dispatch_lifecycle(HandlerKind::Start), 1);
        assert_eq!(*log.lock().unwrap(), vec!["start".to_string()]);
    }

    #[test]
    fn panicking_disconnect_handler_is_isolated_and_routed_to_error() {
        // Issue #26 item 7: a panicking Disconnect handler must not
        // kill the updates pump before reconnect is scheduled.
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Disconnect, |_| panic!("disconnect boom")),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, move |_| {
                seen.lock().unwrap().push("error".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        dispatcher.dispatch_lifecycle(HandlerKind::Disconnect);
        assert_eq!(*log.lock().unwrap(), vec!["error".to_string()]);
    }

    #[test]
    fn panicking_error_handler_does_not_stop_later_error_handlers() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, |_| panic!("error boom")),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, move |_| {
                seen.lock().unwrap().push("second".to_string());
                Propagation::NextGroup
            }),
            1,
        );
        dispatcher.dispatch_error(&Event::Lifecycle);
        assert_eq!(*log.lock().unwrap(), vec!["second".to_string()]);
    }

    #[test]
    fn panicking_error_filter_is_isolated_like_the_callback() {
        // CodeRabbit on PR #32: a panicking filter on an Error
        // handler unwound through dispatch_error and could kill the
        // pump before reconnection was scheduled.
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        dispatcher.add_handler(
            Handler::with_filter(
                HandlerKind::Error,
                filters::Filter::create(|_, _| panic!("filter boom")),
                |_| Propagation::NextGroup,
            ),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, move |_| {
                seen.lock().unwrap().push("second".to_string());
                Propagation::NextGroup
            }),
            1,
        );
        // A lifecycle panic routes into this same error path.
        dispatcher.add_handler(
            Handler::new(HandlerKind::Disconnect, |_| panic!("disconnect boom")),
            0,
        );
        dispatcher.dispatch_lifecycle(HandlerKind::Disconnect);
        assert_eq!(*log.lock().unwrap(), vec!["second".to_string()]);
        assert_eq!(dispatcher.dispatch_error(&Event::Lifecycle), 1);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["second".to_string(), "second".to_string()]
        );
    }

    #[test]
    fn lifecycle_panic_returns_the_real_callback_count() {
        // CodeRabbit on PR #32: callbacks that ran before the panic
        // were reported as zero.
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Start, move |_| {
                seen.lock().unwrap().push("first".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        dispatcher.add_handler(
            Handler::new(HandlerKind::Start, |_| panic!("start boom")),
            1,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Error, move |_| {
                seen.lock().unwrap().push("error".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        assert_eq!(dispatcher.dispatch_lifecycle(HandlerKind::Start), 2);
        assert_eq!(
            *log.lock().unwrap(),
            vec!["first".to_string(), "error".to_string()]
        );
    }

    #[test]
    fn remove_handler_by_id_survives_shifts_and_never_reuses_ids() {
        // Issue #26 item 8: removing by shifting Vec index deleted
        // the wrong handler (or none) after an earlier removal.
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let mut ids = Vec::new();
        for name in ["first", "second", "third"] {
            let seen = log.clone();
            ids.push(dispatcher.add_handler(
                Handler::message(move |_| {
                    seen.lock().unwrap().push(name.to_string());
                    Propagation::Continue
                }),
                0,
            ));
        }
        assert!(dispatcher.remove_handler(0, ids[0]));
        // The third handler shifted to index 1; its id must still
        // remove exactly it, not fail or remove the second.
        assert!(dispatcher.remove_handler(0, ids[2]));
        assert!(!dispatcher.remove_handler(0, ids[2]));
        assert_eq!(dispatcher.handler_count(), 1);
        assert_eq!(dispatcher.dispatch_update(message_update("hi", false)), 1);
        assert_eq!(*log.lock().unwrap(), vec!["second".to_string()]);
        // A later registration never reuses a removed id, so a stale
        // id cannot delete a different handler.
        let seen = log.clone();
        let new_id = dispatcher.add_handler(
            Handler::message(move |_| {
                seen.lock().unwrap().push("fourth".to_string());
                Propagation::Continue
            }),
            0,
        );
        assert!(!ids.contains(&new_id));
        assert!(!dispatcher.remove_handler(1, new_id));
        assert!(dispatcher.remove_handler(0, new_id));
    }

    #[test]
    fn any_handler_does_not_block_lifecycle() {
        // Issue #26 item 12: HandlerKind::Any matched
        // Event::Lifecycle and consumed the group, so the real
        // lifecycle handler in the same group never ran.
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Any, move |_| {
                seen.lock().unwrap().push("any".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        let seen = log.clone();
        dispatcher.add_handler(
            Handler::new(HandlerKind::Start, move |_| {
                seen.lock().unwrap().push("start".to_string());
                Propagation::NextGroup
            }),
            0,
        );
        assert_eq!(dispatcher.dispatch_lifecycle(HandlerKind::Start), 1);
        assert_eq!(*log.lock().unwrap(), vec!["start".to_string()]);
    }

    #[test]
    fn any_handler_runs_once_across_groups() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::new();
        for group in [0, 1] {
            let seen = log.clone();
            dispatcher.add_handler(
                Handler::new(HandlerKind::Any, move |_| {
                    seen.lock().unwrap().push(format!("any-{group}"));
                    Propagation::NextGroup
                }),
                group,
            );
        }
        assert_eq!(dispatcher.dispatch_update(message_update("hi", false)), 1);
        assert_eq!(*log.lock().unwrap(), vec!["any-0".to_string()]);
    }
}
