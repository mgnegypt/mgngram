//! Service-message actions, Kurigram's `Message._parse_service`
//! classification at `778ab4d`.
//!
//! Every raw `MessageAction` constructor is classified into
//! Kurigram's [`MessageServiceType`], exactly as Kurigram's branch
//! order does, including its context-dependent branches (channel
//! versus supergroup creation, direct-message price, topic edit
//! hidden/closed, group-call and phone-call started/ended, bot
//! allowed domain, suggested-post approval). Constructors Kurigram
//! has no branch for stay [`MessageServiceType::Unsupported`].
//!
//! The explicit scalar fields Kurigram exposes on `Message` for the
//! core actions are parsed here. Nested service types (gift,
//! payment, suggested post, checklist tasks, community, and the
//! rest) belong to later announced batches; until then the whole
//! raw action is preserved in [`ServiceAction::raw`] so nothing the
//! server sent is dropped or claimed. Member and peer objects are
//! resolved by the client layer, as in Kurigram; only their ids are
//! carried here, never invented access hashes.

use crate::enums::{ChatJoinType, ChatType, MessageServiceType};
use crate::storage::{ZERO_CHANNEL_ID, get_peer_id};
use crate::types::media::Photo;
use mgngram_tl::generated::types::MessageAction as RawMessageAction;

/// One parsed service action with its explicit core fields.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram service flags, kept explicit.
pub struct ServiceAction {
    pub service_type: MessageServiceType,
    pub connected_website: Option<String>,
    pub chat_boost: Option<i32>,
    pub new_chat_member_ids: Option<Vec<i64>>,
    pub chat_join_type: Option<ChatJoinType>,
    pub left_chat_member_id: Option<i64>,
    pub new_chat_title: Option<String>,
    pub new_chat_photo: Option<Photo>,
    pub delete_chat_photo: bool,
    pub group_chat_created: bool,
    pub supergroup_chat_created: bool,
    pub channel_chat_created: bool,
    pub migrate_to_chat_id: Option<i64>,
    pub migrate_from_chat_id: Option<i64>,
    pub set_message_auto_delete_time: Option<i32>,
    pub custom_action_text: Option<String>,
    pub video_chat_duration: Option<i32>,
    pub video_chat_schedule_date: Option<i32>,
    pub video_chat_invited_user_ids: Option<Vec<i64>>,
    pub phone_call_video: bool,
    pub phone_call_duration: Option<i32>,
    pub web_app_data_text: Option<String>,
    pub web_app_data_data: Option<String>,
    pub game_id: Option<i64>,
    pub game_score: Option<i32>,
    pub giveaway_created_stars: Option<i64>,
    pub giveaway_winners_count: Option<i32>,
    pub giveaway_unclaimed_count: Option<i32>,
    pub paid_messages_refunded_count: Option<i32>,
    pub paid_messages_refunded_stars: Option<i64>,
    pub paid_messages_price_stars: Option<i64>,
    pub checklist_completed_task_ids: Option<Vec<i32>>,
    pub checklist_incompleted_task_ids: Option<Vec<i32>>,
    pub community_id: Option<i64>,
    pub managed_bot_id: Option<i64>,
    pub new_creator_id: Option<i64>,
    pub proximity_from_id: Option<i64>,
    pub proximity_to_id: Option<i64>,
    pub proximity_distance: Option<i32>,
    pub requested_button_id: Option<i32>,
    pub requested_peer_ids: Option<Vec<i64>>,
    pub gift_is_prepaid_upgrade: bool,
    pub gift_is_from_auction: Option<bool>,
    /// Whole raw action as received.
    pub raw: Box<RawMessageAction>,
}

impl ServiceAction {
    fn new(service_type: MessageServiceType, raw: RawMessageAction) -> Self {
        Self {
            service_type,
            connected_website: None,
            chat_boost: None,
            new_chat_member_ids: None,
            chat_join_type: None,
            left_chat_member_id: None,
            new_chat_title: None,
            new_chat_photo: None,
            delete_chat_photo: false,
            group_chat_created: false,
            supergroup_chat_created: false,
            channel_chat_created: false,
            migrate_to_chat_id: None,
            migrate_from_chat_id: None,
            set_message_auto_delete_time: None,
            custom_action_text: None,
            video_chat_duration: None,
            video_chat_schedule_date: None,
            video_chat_invited_user_ids: None,
            phone_call_video: false,
            phone_call_duration: None,
            web_app_data_text: None,
            web_app_data_data: None,
            game_id: None,
            game_score: None,
            giveaway_created_stars: None,
            giveaway_winners_count: None,
            giveaway_unclaimed_count: None,
            paid_messages_refunded_count: None,
            paid_messages_refunded_stars: None,
            paid_messages_price_stars: None,
            checklist_completed_task_ids: None,
            checklist_incompleted_task_ids: None,
            community_id: None,
            managed_bot_id: None,
            new_creator_id: None,
            proximity_from_id: None,
            proximity_to_id: None,
            proximity_distance: None,
            requested_button_id: None,
            requested_peer_ids: None,
            gift_is_prepaid_upgrade: false,
            gift_is_from_auction: None,
            raw: Box::new(raw),
        }
    }

    /// Classify and parse one raw action. `chat_type` and
    /// `from_user_id` are the caller-resolved context Kurigram's
    /// branches read; pass `None` when unresolved and the
    /// context-dependent fact stays absent instead of guessed.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor, kept exhaustive.
    pub fn from_raw(
        raw: RawMessageAction,
        chat_type: Option<ChatType>,
        from_user_id: Option<i64>,
    ) -> Self {
        use MessageServiceType as T;
        use RawMessageAction as A;
        let mut action = Self::new(T::Unsupported, A::MessageActionEmpty);
        match &raw {
            A::MessageActionBotAllowed { domain, .. } => {
                if let Some(domain) = domain.as_deref().filter(|domain| !domain.is_empty()) {
                    action.service_type = T::ConnectedWebsite;
                    action.connected_website = Some(domain.to_owned());
                } else {
                    action.service_type = T::WriteAccessAllowed;
                }
            }
            A::MessageActionBoostApply { boosts } => {
                action.service_type = T::ChatBoost;
                action.chat_boost = Some(*boosts);
            }
            A::MessageActionChannelCreate { .. } => {
                // Kurigram reads the resolved chat type; unresolved
                // stays unflagged rather than guessed.
                match chat_type {
                    Some(ChatType::Supergroup) => {
                        action.service_type = T::SupergroupChatCreated;
                        action.supergroup_chat_created = true;
                    }
                    Some(ChatType::Channel) => {
                        action.service_type = T::ChannelChatCreated;
                        action.channel_chat_created = true;
                    }
                    _ => {}
                }
            }
            A::MessageActionChannelMigrateFrom { chat_id, .. } => {
                action.service_type = T::MigrateFromChatId;
                action.migrate_from_chat_id = Some(-*chat_id);
            }
            A::MessageActionChatAddUser { users } => {
                action.service_type = T::NewChatMembers;
                action.new_chat_member_ids = Some(users.clone());
                action.chat_join_type = Some(ChatJoinType::ByAdd);
            }
            A::MessageActionChatCreate { .. } => {
                action.service_type = T::GroupChatCreated;
                action.group_chat_created = true;
            }
            A::MessageActionChatDeletePhoto => {
                action.service_type = T::DeleteChatPhoto;
                action.delete_chat_photo = true;
            }
            A::MessageActionChatDeleteUser { user_id } => {
                action.service_type = T::LeftChatMember;
                action.left_chat_member_id = Some(*user_id);
            }
            A::MessageActionNewCreatorPending { new_creator_id } => {
                action.service_type = T::ChatOwnerLeft;
                action.new_creator_id = Some(*new_creator_id);
            }
            A::MessageActionChangeCreator { new_creator_id } => {
                action.service_type = T::ChatOwnerChanged;
                action.new_creator_id = Some(*new_creator_id);
            }
            A::MessageActionChatEditPhoto { photo } => {
                action.service_type = T::NewChatPhoto;
                action.new_chat_photo = Photo::from_raw((**photo).clone(), None);
            }
            A::MessageActionChatEditTitle { title } => {
                action.service_type = T::NewChatTitle;
                action.new_chat_title = Some(title.clone());
            }
            A::MessageActionChatJoinedByLink { .. } => {
                action.service_type = T::NewChatMembers;
                action.new_chat_member_ids = from_user_id.map(|id| vec![id]);
                action.chat_join_type = Some(ChatJoinType::ByLink);
            }
            A::MessageActionChatJoinedByRequest => {
                action.service_type = T::NewChatMembers;
                action.new_chat_member_ids = from_user_id.map(|id| vec![id]);
                action.chat_join_type = Some(ChatJoinType::ByRequest);
            }
            A::MessageActionChatMigrateTo { channel_id } => {
                action.service_type = T::MigrateToChatId;
                action.migrate_to_chat_id = Some(ZERO_CHANNEL_ID - *channel_id);
            }
            A::MessageActionContactSignUp => {
                action.service_type = T::ContactRegistered;
            }
            A::MessageActionCustomAction { message } => {
                action.service_type = T::CustomAction;
                action.custom_action_text = Some(message.clone());
            }
            A::MessageActionGeoProximityReached {
                from_id,
                to_id,
                distance,
            } => {
                action.service_type = T::ProximityAlertTriggered;
                action.proximity_from_id = Some(get_peer_id(from_id));
                action.proximity_to_id = Some(get_peer_id(to_id));
                action.proximity_distance = Some(*distance);
            }
            A::MessageActionGiftCode { .. } => {
                action.service_type = T::PremiumGiftCode;
            }
            A::MessageActionGiftPremium { .. } => {
                action.service_type = T::GiftedPremium;
            }
            A::MessageActionGiftStars { .. } => {
                action.service_type = T::GiftedStars;
            }
            A::MessageActionGiftTon { .. } => {
                action.service_type = T::GiftedGrams;
            }
            A::MessageActionGiveawayLaunch { stars } => {
                action.service_type = T::GiveawayCreated;
                action.giveaway_created_stars = *stars;
            }
            A::MessageActionGiveawayResults {
                winners_count,
                unclaimed_count,
                ..
            } => {
                action.service_type = T::GiveawayCompleted;
                action.giveaway_winners_count = Some(*winners_count);
                action.giveaway_unclaimed_count = Some(*unclaimed_count);
            }
            A::MessageActionManagedBotCreated { bot_id } => {
                action.service_type = T::ManagedBotCreated;
                action.managed_bot_id = Some(*bot_id);
            }
            A::MessageActionGroupCall { duration, .. } => {
                if duration.is_some_and(|duration| duration != 0) {
                    action.service_type = T::VideoChatEnded;
                    action.video_chat_duration = *duration;
                } else {
                    action.service_type = T::VideoChatStarted;
                }
            }
            A::MessageActionGroupCallScheduled { schedule_date, .. } => {
                action.service_type = T::VideoChatScheduled;
                action.video_chat_schedule_date = Some(*schedule_date);
            }
            A::MessageActionHistoryClear => {
                action.service_type = T::HistoryCleared;
            }
            A::MessageActionInviteToGroupCall { users, .. } => {
                action.service_type = T::VideoChatMembersInvited;
                action.video_chat_invited_user_ids = Some(users.clone());
            }
            A::MessageActionPaymentSent { .. } | A::MessageActionPaymentSentMe { .. } => {
                action.service_type = T::SuccessfulPayment;
            }
            A::MessageActionPaymentRefunded { .. } => {
                action.service_type = T::RefundedPayment;
            }
            A::MessageActionSuggestedPostApproval {
                rejected,
                balance_too_low,
                ..
            } => {
                action.service_type = if *balance_too_low {
                    T::SuggestedPostApprovalFailed
                } else if *rejected {
                    T::SuggestedPostDeclined
                } else {
                    T::SuggestedPostApproved
                };
            }
            A::MessageActionSuggestedPostSuccess { .. } => {
                action.service_type = T::SuggestedPostPaid;
            }
            A::MessageActionSuggestedPostRefund { .. } => {
                action.service_type = T::SuggestedPostRefunded;
            }
            A::MessageActionPhoneCall {
                video,
                reason,
                duration,
                ..
            } => {
                action.service_type = if reason.is_some() {
                    T::PhoneCallEnded
                } else {
                    T::PhoneCallStarted
                };
                action.phone_call_video = *video;
                action.phone_call_duration = *duration;
            }
            A::MessageActionPrizeStars { .. } => {
                action.service_type = T::GiveawayPrizeStars;
            }
            A::MessageActionRequestedPeer { button_id, peers } => {
                action.requested_button_id = Some(*button_id);
                action.requested_peer_ids =
                    Some(peers.iter().map(|peer| get_peer_id(peer)).collect());
                action.service_type = match peers.first().map(|peer| get_peer_id(peer)) {
                    Some(id) if id > 0 => T::UsersShared,
                    Some(_) => T::ChatShared,
                    None => T::Unsupported,
                };
            }
            A::MessageActionRequestedPeerSentMe { button_id, peers } => {
                action.requested_button_id = Some(*button_id);
                action.requested_peer_ids =
                    Some(peers.iter().map(|peer| requested_peer_id(peer)).collect());
                action.service_type = match action
                    .requested_peer_ids
                    .as_deref()
                    .and_then(|ids| ids.first())
                {
                    Some(id) if *id > 0 => T::UsersShared,
                    Some(_) => T::ChatShared,
                    None => T::Unsupported,
                };
            }
            A::MessageActionScreenshotTaken => {
                action.service_type = T::ScreenshotTaken;
            }
            A::MessageActionStarGiftPurchaseOffer { .. } => {
                action.service_type = T::UpgradedGiftPurchaseOffer;
            }
            A::MessageActionStarGiftPurchaseOfferDeclined { .. } => {
                action.service_type = T::UpgradedGiftPurchaseOfferRejected;
            }
            A::MessageActionNoForwardsToggle { .. } => {
                action.service_type = T::ChatHasProtectedContentToggled;
            }
            A::MessageActionNoForwardsRequest { .. } => {
                action.service_type = T::ChatHasProtectedContentDisableRequested;
            }
            A::MessageActionSetChatTheme { .. } => {
                action.service_type = T::ChatSetTheme;
            }
            A::MessageActionSetChatWallPaper { .. } => {
                action.service_type = T::ChatSetBackground;
            }
            A::MessageActionSetMessagesTTL { period, .. } => {
                action.service_type = T::SetMessageAutoDeleteTime;
                action.set_message_auto_delete_time = Some(*period);
            }
            A::MessageActionStarGift {
                prepaid_upgrade,
                auction_acquired,
                ..
            } => {
                action.service_type = T::Gift;
                action.gift_is_prepaid_upgrade = *prepaid_upgrade;
                action.gift_is_from_auction = Some(*auction_acquired);
            }
            A::MessageActionStarGiftUnique {
                prepaid_upgrade, ..
            } => {
                action.service_type = T::Gift;
                action.gift_is_prepaid_upgrade = *prepaid_upgrade;
            }
            A::MessageActionSuggestProfilePhoto { photo } => {
                action.service_type = T::SuggestProfilePhoto;
                action.new_chat_photo = Photo::from_raw((**photo).clone(), None);
            }
            A::MessageActionSuggestBirthday { .. } => {
                action.service_type = T::SuggestBirthday;
            }
            A::MessageActionTopicCreate { .. } => {
                action.service_type = T::ForumTopicCreated;
            }
            A::MessageActionTopicEdit { closed, hidden, .. } => {
                action.service_type = match (hidden, closed) {
                    (Some(true), _) => T::GeneralForumTopicHidden,
                    (Some(false), _) => T::GeneralForumTopicUnhidden,
                    (_, Some(true)) => T::ForumTopicClosed,
                    (_, Some(false)) => T::ForumTopicReopened,
                    _ => T::ForumTopicEdited,
                };
            }
            A::MessageActionWebViewDataSentMe { text, data } => {
                action.service_type = T::WebAppData;
                action.web_app_data_text = Some(text.clone());
                action.web_app_data_data = Some(data.clone());
            }
            A::MessageActionWebViewDataSent { text } => {
                action.service_type = T::WebAppData;
                action.web_app_data_text = Some(text.clone());
            }
            A::MessageActionPaidMessagesRefunded { count, stars } => {
                action.service_type = T::PaidMessagesRefunded;
                action.paid_messages_refunded_count = Some(*count);
                action.paid_messages_refunded_stars = Some(*stars);
            }
            A::MessageActionPaidMessagesPrice { stars, .. } => {
                action.service_type = if chat_type == Some(ChatType::Direct) {
                    T::DirectMessagePriceChanged
                } else {
                    T::PaidMessagesPriceChanged
                };
                action.paid_messages_price_stars = Some(*stars);
            }
            A::MessageActionTodoCompletions {
                completed,
                incompleted,
            } => {
                action.service_type = T::ChecklistTasksDone;
                action.checklist_completed_task_ids = Some(completed.clone());
                action.checklist_incompleted_task_ids = Some(incompleted.clone());
            }
            A::MessageActionTodoAppendTasks { .. } => {
                action.service_type = T::ChecklistTasksAdded;
            }
            A::MessageActionChangeCommunity { community_id } => {
                action.community_id = *community_id;
                action.service_type = if community_id.is_some() {
                    T::CommunityChatAdded
                } else {
                    T::CommunityChatRemoved
                };
            }
            A::MessageActionChatJoinedViaCommunity { community_id } => {
                action.service_type = T::CommunityChatJoined;
                action.community_id = Some(*community_id);
            }
            A::MessageActionGramTransfer { .. } => {
                action.service_type = T::TonWalletTransfer;
            }
            A::MessageActionWalletTonConnectRequest { .. } => {
                action.service_type = T::TonConnectRequest;
            }
            A::MessageActionNoPaidMessagesTokenUsed => {
                action.service_type = T::PaidMessagesWaived;
            }
            A::MessageActionGameScore { game_id, score } => {
                action.service_type = T::GameHighScore;
                action.game_id = Some(*game_id);
                action.game_score = Some(*score);
            }
            A::MessageActionPinMessage => {
                action.service_type = T::PinnedMessage;
            }
            A::MessageActionPollAppendAnswer { .. } => {
                action.service_type = T::PollOptionAdded;
            }
            A::MessageActionPollDeleteAnswer { .. } => {
                action.service_type = T::PollOptionDeleted;
            }
            // Constructors Kurigram has no service branch for stay
            // Unsupported with the raw action preserved whole.
            A::MessageActionEmpty
            | A::MessageActionSecureValuesSentMe { .. }
            | A::MessageActionSecureValuesSent { .. }
            | A::MessageActionConferenceCall { .. }
            | A::MessageActionStarGiftOnchainOffer { .. }
            | A::MessageActionBotInvite { .. } => {}
        }
        action.raw = Box::new(raw);
        action
    }
}

fn requested_peer_id(peer: &mgngram_tl::generated::types::RequestedPeer) -> i64 {
    use mgngram_tl::generated::types::RequestedPeer as P;
    match peer {
        P::RequestedPeerUser { user_id, .. } => *user_id,
        P::RequestedPeerChat { chat_id, .. } => -*chat_id,
        P::RequestedPeerChannel { channel_id, .. } => ZERO_CHANNEL_ID - *channel_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::Peer;

    #[test]
    fn core_actions_carry_explicit_fields() {
        let action = ServiceAction::from_raw(
            RawMessageAction::MessageActionChatAddUser {
                users: vec![11, 22],
            },
            Some(ChatType::Group),
            Some(7),
        );
        assert_eq!(action.service_type, MessageServiceType::NewChatMembers);
        assert_eq!(action.new_chat_member_ids, Some(vec![11, 22]));
        assert_eq!(action.chat_join_type, Some(ChatJoinType::ByAdd));

        let action = ServiceAction::from_raw(
            RawMessageAction::MessageActionChatJoinedByLink { inviter_id: 9 },
            Some(ChatType::Supergroup),
            Some(42),
        );
        assert_eq!(action.new_chat_member_ids, Some(vec![42]));
        assert_eq!(action.chat_join_type, Some(ChatJoinType::ByLink));

        let action = ServiceAction::from_raw(
            RawMessageAction::MessageActionChatEditTitle {
                title: "new".to_owned(),
            },
            None,
            None,
        );
        assert_eq!(action.service_type, MessageServiceType::NewChatTitle);
        assert_eq!(action.new_chat_title.as_deref(), Some("new"));
    }

    #[test]
    fn context_branches_match_kurigram() {
        let raw = RawMessageAction::MessageActionChannelCreate {
            title: "c".to_owned(),
        };
        let supergroup = ServiceAction::from_raw(raw.clone(), Some(ChatType::Supergroup), None);
        assert_eq!(
            supergroup.service_type,
            MessageServiceType::SupergroupChatCreated
        );
        assert!(supergroup.supergroup_chat_created);
        let unresolved = ServiceAction::from_raw(raw, None, None);
        assert_eq!(unresolved.service_type, MessageServiceType::Unsupported);
        assert!(!unresolved.channel_chat_created);

        let price = RawMessageAction::MessageActionPaidMessagesPrice {
            broadcast_messages_allowed: false,
            stars: 5,
        };
        assert_eq!(
            ServiceAction::from_raw(price.clone(), Some(ChatType::Direct), None).service_type,
            MessageServiceType::DirectMessagePriceChanged
        );
        assert_eq!(
            ServiceAction::from_raw(price, Some(ChatType::Channel), None).service_type,
            MessageServiceType::PaidMessagesPriceChanged
        );

        let topic = RawMessageAction::MessageActionTopicEdit {
            title: None,
            icon_emoji_id: None,
            closed: Some(true),
            hidden: Some(true),
        };
        assert_eq!(
            ServiceAction::from_raw(topic, None, None).service_type,
            MessageServiceType::GeneralForumTopicHidden
        );
    }

    #[test]
    fn migrate_and_requested_peer_ids_convert() {
        let action = ServiceAction::from_raw(
            RawMessageAction::MessageActionChatMigrateTo { channel_id: 123 },
            None,
            None,
        );
        assert_eq!(action.migrate_to_chat_id, Some(ZERO_CHANNEL_ID - 123));
        let action = ServiceAction::from_raw(
            RawMessageAction::MessageActionChannelMigrateFrom {
                title: "g".to_owned(),
                chat_id: 55,
            },
            None,
            None,
        );
        assert_eq!(action.migrate_from_chat_id, Some(-55));

        let users = ServiceAction::from_raw(
            RawMessageAction::MessageActionRequestedPeer {
                button_id: 3,
                peers: vec![Box::new(Peer::PeerUser { user_id: 8 })],
            },
            None,
            None,
        );
        assert_eq!(users.service_type, MessageServiceType::UsersShared);
        assert_eq!(users.requested_peer_ids, Some(vec![8]));
        let chat = ServiceAction::from_raw(
            RawMessageAction::MessageActionRequestedPeer {
                button_id: 3,
                peers: vec![Box::new(Peer::PeerChat { chat_id: 8 })],
            },
            None,
            None,
        );
        assert_eq!(chat.service_type, MessageServiceType::ChatShared);
        assert_eq!(chat.requested_peer_ids, Some(vec![-8]));
    }

    #[test]
    fn unsupported_preserves_raw_whole() {
        let raw = RawMessageAction::MessageActionBotInvite { inviter_id: 4 };
        let action = ServiceAction::from_raw(raw.clone(), None, None);
        assert_eq!(action.service_type, MessageServiceType::Unsupported);
        assert_eq!(*action.raw, raw);
    }
}
