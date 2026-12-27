//! High-level Kurigram types.
//!
//! Phase 5 lands these in slices. This slice carries the entity type the
//! parser produces and consumes, with lossless conversion to and from the
//! raw TL `MessageEntity` constructors. Constructors Kurigram's
//! `MessageEntityType` cannot name (the diff entities) are preserved whole
//! in [`MessageEntity::unknown_raw`] instead of being dropped or renamed.

pub mod auth;
pub mod bot;
pub mod business_account;
pub mod chat_admin_event;
pub mod chat;
pub mod chat_member;
pub mod content;
pub mod inline;
pub mod input_content;
pub mod input_media;
pub mod input_payments;
pub mod input_rich_block;
pub mod interaction;
pub mod media;
pub mod media_extra;
pub mod media_extra2;
pub mod message;
pub mod payments;
pub mod privacy;
pub mod service;
pub mod sticker_gift;
pub mod story;
pub mod user;

pub use auth::{
    ActiveSession, ActiveSessions, FirebaseAuthenticationSettings,
    FirebaseAuthenticationSettingsAndroid, FirebaseAuthenticationSettingsIos,
    PhoneNumberAuthenticationSettings, SentCode, TermsOfService,
};
pub use bot::{
    BotCommand, BotCommandScope, BotCommandScopeAllChatAdministrators,
    BotCommandScopeAllGroupChats, BotCommandScopeAllPrivateChats, BotCommandScopeChat,
    BotCommandScopeChatAdministrators, BotCommandScopeChatMember, BotCommandScopeDefault,
    CallbackData, CallbackQuery, MenuButton, MenuButtonCommands, MenuButtonDefault,
    MenuButtonWebApp,
};
pub use business_account::{
    Birthday, BotVerification, BusinessBotRights, BusinessConnection, BusinessIntro,
    BusinessMessage, BusinessMessageRaw, BusinessRecipients, BusinessWeeklyOpen,
    BusinessWorkingHours, ChatSettings, EmojiType, EmojiTypeCustomEmoji, EmojiTypeEmoji,
    GlobalPrivacySettings, PrivacyRule, UserRating,
};
pub use chat_admin_event::{
    ChatEvent, ChatEventAction, ChatEventActionAccentColorChanged,
    ChatEventActionActiveUsernamesChanged, ChatEventActionAutomaticTranslationToggled,
    ChatEventActionAvailableReactionsChanged, ChatEventActionBackgroundChanged,
    ChatEventActionCustomEmojiStickerSetChanged, ChatEventActionDescriptionChanged,
    ChatEventActionEmojiStatusChanged, ChatEventActionForumTopicCreated,
    ChatEventActionForumTopicDeleted, ChatEventActionForumTopicEdited,
    ChatEventActionForumTopicPinned, ChatEventActionForumTopicToggleIsClosed,
    ChatEventActionForumTopicToggleIsHidden, ChatEventActionHasAggressiveAntiSpamEnabledToggled,
    ChatEventActionHasProtectedContentToggled, ChatEventActionInviteLinkDeleted,
    ChatEventActionInviteLinkEdited, ChatEventActionInviteLinkRevoked,
    ChatEventActionInvitesToggled, ChatEventActionIsAllHistoryAvailableToggled,
    ChatEventActionIsForumToggled, ChatEventActionLinkedChatChanged,
    ChatEventActionLocationChanged, ChatEventActionMemberInvited, ChatEventActionMemberJoined,
    ChatEventActionMemberJoinedByInviteLink, ChatEventActionMemberJoinedByRequest,
    ChatEventActionMemberLeft, ChatEventActionMemberPromoted, ChatEventActionMemberRestricted,
    ChatEventActionMemberSubscriptionExtended, ChatEventActionMemberTagChanged,
    ChatEventActionMessageAutoDeleteTimeChanged, ChatEventActionMessageDeleted,
    ChatEventActionMessageEdited, ChatEventActionMessagePinned, ChatEventActionMessageUnpinned,
    ChatEventActionPermissionsChanged, ChatEventActionPhotoChanged, ChatEventActionPollStopped,
    ChatEventActionProfileAccentColorChanged, ChatEventActionShowMessageSenderToggled,
    ChatEventActionSignMessagesToggled, ChatEventActionSlowModeDelayChanged,
    ChatEventActionStickerSetChanged, ChatEventActionTitleChanged, ChatEventActionUsernameChanged,
    ChatEventActionVideoChatCreated, ChatEventActionVideoChatEnded,
    ChatEventActionVideoChatMuteNewParticipantsToggled,
    ChatEventActionVideoChatParticipantIsMutedToggled,
    ChatEventActionVideoChatParticipantVolumeLevelChanged, ChatEventLogFilters,
};
pub use chat::{Chat, ChatAdministratorRights, ChatPermissions, ChatPhoto, ChatRaw};
pub use chat_member::{
    ChatAdminWithInviteLinks, ChatInviteLink, ChatJoinRequest, ChatJoinResult,
    ChatJoinResultDeclined, ChatJoinResultGuardBotApprovalRequired, ChatJoinResultRequestSent,
    ChatJoinResultSuccess, ChatJoiner, ChatMember, ChatMemberRaw, ChatMemberUpdated,
    FailedToAddMember,
};
pub use content::{FormattedText, MessageContent, Widget};
pub use inline::{
    ChosenInlineResult, InlineQuery, InlineQueryResult, InlineQueryResultAnimation,
    InlineQueryResultArticle, InlineQueryResultAudio, InlineQueryResultCachedAnimation,
    InlineQueryResultCachedAudio, InlineQueryResultCachedDocument, InlineQueryResultCachedGif,
    InlineQueryResultCachedMpeg4Gif, InlineQueryResultCachedPhoto, InlineQueryResultCachedSticker,
    InlineQueryResultCachedVideo, InlineQueryResultCachedVoice, InlineQueryResultContact,
    InlineQueryResultDocument, InlineQueryResultGame, InlineQueryResultGif,
    InlineQueryResultLocation, InlineQueryResultMpeg4Gif, InlineQueryResultPhoto,
    InlineQueryResultVenue, InlineQueryResultVideo, InlineQueryResultVoice,
};
pub use input_content::{
    InputChatPhoto, InputChatPhotoAnimation, InputChatPhotoPrevious, InputChatPhotoStatic,
    InputChecklist, InputChecklistTask, InputContactMessageContent, InputLocationMessageContent,
    InputMessageContent, InputPhoneContact, InputTextMessageContent, InputVenueMessageContent,
};
pub use input_media::{
    InputMedia, InputMediaAnimation, InputMediaAudio, InputMediaDocument, InputMediaLink,
    InputMediaLivePhoto, InputMediaLocation, InputMediaPhoto, InputMediaSticker, InputMediaVenue,
    InputMediaVideo, InputMediaVoiceNote,
};
pub use input_payments::{
    InputCredentials, InputCredentialsApplePay, InputCredentialsGooglePay, InputCredentialsNew,
    InputCredentialsSaved, InputInvoice, InputInvoiceMessage, InputInvoiceMessageContent,
    InputInvoiceName,
};
pub use input_rich_block::{
    InputRichBlock, InputRichBlockAnchor, InputRichBlockAnimation, InputRichBlockAudio,
    InputRichBlockBlockQuotation, InputRichBlockButtons, InputRichBlockCollage,
    InputRichBlockDetails, InputRichBlockDivider, InputRichBlockDocument,
    InputRichBlockExpandableBlockQuotation, InputRichBlockFooter, InputRichBlockList,
    InputRichBlockListItem, InputRichBlockMap, InputRichBlockMathematicalExpression,
    InputRichBlockParagraph, InputRichBlockPhoto, InputRichBlockPreformatted,
    InputRichBlockPullQuotation, InputRichBlockSectionHeading, InputRichBlockSlideshow,
    InputRichBlockTable, InputRichBlockThinking, InputRichBlockVideo, InputRichBlockVoiceNote,
};
pub use interaction::{
    CallbackGame, ChatReference, CopyTextButton, DisabledButton, EphemeralMessageParameters,
    EphemeralReceiver, ExternalReplyInfo, ForceReply, InlineKeyboardButton, InlineKeyboardMarkup,
    KeyboardButton, KeyboardButtonPollType, KeyboardButtonRequestChat,
    KeyboardButtonRequestManagedBot, KeyboardButtonRequestUsers, LinkPreviewOptions, LoginUrl,
    MessageOrigin, MessageReactions, PaidReactor, Reaction, ReplyKeyboardMarkup,
    ReplyKeyboardRemove, ReplyMarkup, ReplyParameters, SwitchInlineQueryChosenChat, TextQuote,
    WebAppInfo,
};
pub use media::{
    Animation, Audio, Document, File, MaskPosition, Photo, Sticker, StrippedThumbnail, Thumbnail,
    Video, VideoNote, Voice,
};
pub use media_extra::{Contact, Dice, Game, Invoice, Location, Poll, PollOption, Venue, WebPage};
pub use media_extra2::{
    AnimatedChatPhoto, AreaPosition, ChatPhotoSticker, Checklist, ChecklistTask, Giveaway,
    GiveawayWinners, LivePhoto, MediaArea, PaidMediaInfo, PaidMediaItem, PaidMediaPreview,
    StoriesStealthMode, StoryView,
};
pub use message::Message;
pub use payments::{
    LabeledPrice, OrderInfo, PaymentForm, PaymentOption, PaymentResult, PreCheckoutQuery,
    PurchasedPaidMedia, RefundedPayment, SavedCredentials, ShippingAddress, ShippingOption,
    ShippingQuery, StarAmount, SuccessfulPayment,
};
pub use privacy::{
    InputPrivacyRule, InputPrivacyRuleAllowAll, InputPrivacyRuleAllowBots,
    InputPrivacyRuleAllowChats, InputPrivacyRuleAllowCloseFriends, InputPrivacyRuleAllowContacts,
    InputPrivacyRuleAllowPremium, InputPrivacyRuleAllowUsers, InputPrivacyRuleDisallowAll,
    InputPrivacyRuleDisallowBots, InputPrivacyRuleDisallowChats, InputPrivacyRuleDisallowContacts,
    InputPrivacyRuleDisallowUsers,
};
pub use service::ServiceAction;
pub use sticker_gift::{
    AcceptedGiftTypes, AuctionBid, AuctionRound, AuctionState, AuctionStateActive,
    AuctionStateFinished, CheckedGiftCode, CraftGiftResult, CraftGiftResultFail,
    CraftGiftResultSuccess, Gift, GiftAttribute, GiftAuction, GiftAuctionState, GiftCollection,
    GiftPurchaseLimit, GiftRaw, GiftResaleParameters, GiftResalePrice, GiftResalePriceStar,
    GiftResalePriceTon, GiftUpgradePreview, GiftUpgradePrice, GiftUpgradeVariants, GiftedGrams,
    GiftedPremium, GiftedStars, InputSticker, PremiumGiftCode, StickerSet,
    UniqueGiftBackdropColors, UpgradedGiftAttributeId, UpgradedGiftAttributeIdBackdrop,
    UpgradedGiftAttributeIdModel, UpgradedGiftAttributeIdSymbol, UpgradedGiftAttributeRarity,
    UpgradedGiftAttributeRarityEpic, UpgradedGiftAttributeRarityLegendary,
    UpgradedGiftAttributeRarityPerMille, UpgradedGiftAttributeRarityRare,
    UpgradedGiftAttributeRarityUncommon, UpgradedGiftOriginalDetails, UpgradedGiftPurchaseOffer,
    UpgradedGiftPurchaseOfferRejected, UpgradedGiftValueInfo,
};
pub use story::Story;
pub use user::{EmojiStatus, Restriction, User, Username, VerificationStatus};

use crate::enums::MessageEntityType;
use mgngram_tl::generated::types::MessageEntity as RawMessageEntity;

/// One special entity in a text message. Offsets and lengths are in
/// UTF-16 code units, exactly as Telegram and Kurigram define them.
#[derive(Debug, Clone, PartialEq)]
pub struct MessageEntity {
    /// Entity kind.
    pub entity_type: MessageEntityType,
    /// Offset in UTF-16 code units.
    pub offset: i32,
    /// Length in UTF-16 code units.
    pub length: i32,
    /// URL for `TextLink` only.
    pub url: Option<String>,
    /// Mentioned user id for `TextMention` only. The full user object is
    /// resolved by the client layer; no access hash is ever invented here.
    pub user_id: Option<i64>,
    /// Language for `Pre` only.
    pub language: Option<String>,
    /// Custom emoji document id for `CustomEmoji` only.
    pub custom_emoji_id: Option<i64>,
    /// Whether a `Blockquote` is expandable.
    pub expandable: Option<bool>,
    /// Unix time for `DateTime` only.
    pub unix_time: Option<i32>,
    /// Format string for `DateTime` only, for example `r` or `wDT`.
    pub date_time_format: Option<String>,
    /// Whole raw constructor when Kurigram's enum cannot name it.
    pub unknown_raw: Option<Box<RawMessageEntity>>,
}

impl MessageEntity {
    /// A plain entity of the given kind.
    #[must_use]
    pub fn new(entity_type: MessageEntityType, offset: i32, length: i32) -> Self {
        Self {
            entity_type,
            offset,
            length,
            url: None,
            user_id: None,
            language: None,
            custom_emoji_id: None,
            expandable: None,
            unix_time: None,
            date_time_format: None,
            unknown_raw: None,
        }
    }

    /// Convert a raw TL entity, preserving every field it carries.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per raw constructor, kept exhaustive.
    pub fn from_raw(raw: RawMessageEntity) -> Self {
        use RawMessageEntity as R;
        let mut entity = match raw {
            R::MessageEntityUnknown { offset, length } => {
                Self::new(MessageEntityType::Unknown, offset, length)
            }
            R::MessageEntityMention { offset, length } => {
                Self::new(MessageEntityType::Mention, offset, length)
            }
            R::MessageEntityHashtag { offset, length } => {
                Self::new(MessageEntityType::Hashtag, offset, length)
            }
            R::MessageEntityBotCommand { offset, length } => {
                Self::new(MessageEntityType::BotCommand, offset, length)
            }
            R::MessageEntityUrl { offset, length } => {
                Self::new(MessageEntityType::Url, offset, length)
            }
            R::MessageEntityEmail { offset, length } => {
                Self::new(MessageEntityType::Email, offset, length)
            }
            R::MessageEntityBold { offset, length } => {
                Self::new(MessageEntityType::Bold, offset, length)
            }
            R::MessageEntityItalic { offset, length } => {
                Self::new(MessageEntityType::Italic, offset, length)
            }
            R::MessageEntityCode { offset, length } => {
                Self::new(MessageEntityType::Code, offset, length)
            }
            R::MessageEntityPre {
                offset,
                length,
                language,
            } => {
                let mut e = Self::new(MessageEntityType::Pre, offset, length);
                e.language = Some(language);
                e
            }
            R::MessageEntityTextUrl {
                offset,
                length,
                url,
            } => {
                let mut e = Self::new(MessageEntityType::TextLink, offset, length);
                e.url = Some(url);
                e
            }
            R::MessageEntityMentionName {
                offset,
                length,
                user_id,
            } => {
                let mut e = Self::new(MessageEntityType::TextMention, offset, length);
                e.user_id = Some(user_id);
                e
            }
            R::InputMessageEntityMentionName {
                offset,
                length,
                user_id,
            } => {
                let mut e = Self::new(MessageEntityType::TextMention, offset, length);
                e.user_id = match *user_id {
                    mgngram_tl::generated::types::InputUser::InputUser { user_id, .. } => {
                        Some(user_id)
                    }
                    _ => None,
                };
                e
            }
            R::MessageEntityPhone { offset, length } => {
                Self::new(MessageEntityType::PhoneNumber, offset, length)
            }
            R::MessageEntityCashtag { offset, length } => {
                Self::new(MessageEntityType::Cashtag, offset, length)
            }
            R::MessageEntityUnderline { offset, length } => {
                Self::new(MessageEntityType::Underline, offset, length)
            }
            R::MessageEntityStrike { offset, length } => {
                Self::new(MessageEntityType::Strikethrough, offset, length)
            }
            R::MessageEntityBankCard { offset, length } => {
                Self::new(MessageEntityType::BankCardNumber, offset, length)
            }
            R::MessageEntitySpoiler { offset, length } => {
                Self::new(MessageEntityType::Spoiler, offset, length)
            }
            R::MessageEntityCustomEmoji {
                offset,
                length,
                document_id,
            } => {
                let mut e = Self::new(MessageEntityType::CustomEmoji, offset, length);
                e.custom_emoji_id = Some(document_id);
                e
            }
            R::MessageEntityBlockquote {
                collapsed,
                offset,
                length,
            } => {
                let mut e = Self::new(MessageEntityType::Blockquote, offset, length);
                e.expandable = Some(collapsed);
                e
            }
            R::MessageEntityFormattedDate {
                relative,
                short_time,
                long_time,
                short_date,
                long_date,
                day_of_week,
                offset,
                length,
                date,
            } => {
                let mut e = Self::new(MessageEntityType::DateTime, offset, length);
                e.unix_time = Some(date);
                e.date_time_format = Some(if relative {
                    "r".to_owned()
                } else {
                    let mut format = String::new();
                    if day_of_week {
                        format.push('w');
                    }
                    if short_date {
                        format.push('d');
                    } else if long_date {
                        format.push('D');
                    }
                    if short_time {
                        format.push('t');
                    } else if long_time {
                        format.push('T');
                    }
                    format
                })
                .filter(|format| !format.is_empty());
                e
            }
            R::MessageEntityTonAddress { offset, length } => {
                Self::new(MessageEntityType::TonAddress, offset, length)
            }
            other @ (R::MessageEntityDiffInsert { .. }
            | R::MessageEntityDiffReplace { .. }
            | R::MessageEntityDiffDelete { .. }) => {
                let (offset, length) = match &other {
                    R::MessageEntityDiffInsert { offset, length }
                    | R::MessageEntityDiffReplace { offset, length, .. }
                    | R::MessageEntityDiffDelete { offset, length } => (*offset, *length),
                    _ => unreachable!(),
                };
                let mut e = Self::new(MessageEntityType::Unknown, offset, length);
                e.unknown_raw = Some(Box::new(other));
                e
            }
        };
        if entity.entity_type == MessageEntityType::CustomEmoji && entity.custom_emoji_id == Some(0)
        {
            entity.custom_emoji_id = None;
        }
        entity
    }

    /// Convert back to raw TL. `TextMention` writes the received-message
    /// constructor; the input constructor needs an access hash only the
    /// client can resolve, so it is never invented here.
    ///
    /// # Errors
    /// Returns an error for an invalid date-time format string, matching
    /// Kurigram's `ValueError`.
    pub fn to_raw(&self) -> Result<RawMessageEntity, String> {
        use RawMessageEntity as R;
        if let Some(raw) = &self.unknown_raw {
            return Ok((**raw).clone());
        }
        let (offset, length) = (self.offset, self.length);
        Ok(match self.entity_type {
            MessageEntityType::Unknown => R::MessageEntityUnknown { offset, length },
            MessageEntityType::Mention => R::MessageEntityMention { offset, length },
            MessageEntityType::Hashtag => R::MessageEntityHashtag { offset, length },
            MessageEntityType::BotCommand => R::MessageEntityBotCommand { offset, length },
            MessageEntityType::Url => R::MessageEntityUrl { offset, length },
            MessageEntityType::Email => R::MessageEntityEmail { offset, length },
            MessageEntityType::Bold => R::MessageEntityBold { offset, length },
            MessageEntityType::Italic => R::MessageEntityItalic { offset, length },
            MessageEntityType::Code => R::MessageEntityCode { offset, length },
            MessageEntityType::Pre => R::MessageEntityPre {
                offset,
                length,
                language: self.language.clone().unwrap_or_default(),
            },
            MessageEntityType::TextLink => R::MessageEntityTextUrl {
                offset,
                length,
                url: self.url.clone().unwrap_or_default(),
            },
            MessageEntityType::TextMention => R::MessageEntityMentionName {
                offset,
                length,
                user_id: self.user_id.unwrap_or_default(),
            },
            MessageEntityType::PhoneNumber => R::MessageEntityPhone { offset, length },
            MessageEntityType::Cashtag => R::MessageEntityCashtag { offset, length },
            MessageEntityType::Underline => R::MessageEntityUnderline { offset, length },
            MessageEntityType::Strikethrough => R::MessageEntityStrike { offset, length },
            MessageEntityType::BankCardNumber => R::MessageEntityBankCard { offset, length },
            MessageEntityType::Spoiler => R::MessageEntitySpoiler { offset, length },
            MessageEntityType::CustomEmoji => R::MessageEntityCustomEmoji {
                offset,
                length,
                document_id: self.custom_emoji_id.unwrap_or_default(),
            },
            MessageEntityType::Blockquote => R::MessageEntityBlockquote {
                collapsed: self.expandable.unwrap_or_default(),
                offset,
                length,
            },
            MessageEntityType::DateTime => {
                let format = self.date_time_format.as_deref().unwrap_or_default();
                if !format.is_empty() && !valid_date_time_format(format) {
                    return Err(format!("Invalid date-time format string: '{format}'"));
                }
                R::MessageEntityFormattedDate {
                    relative: format == "r",
                    short_time: format.contains('t'),
                    long_time: format.contains('T'),
                    short_date: format.contains('d'),
                    long_date: format.contains('D'),
                    day_of_week: format.contains('w'),
                    offset,
                    length,
                    date: self.unix_time.unwrap_or_default(),
                }
            }
            MessageEntityType::TonAddress => R::MessageEntityTonAddress { offset, length },
        })
    }
}

/// Kurigram's date-time format grammar: `r`, or optional `w`, `d`/`D`, `t`/`T`.
#[must_use]
pub fn valid_date_time_format(format: &str) -> bool {
    if format == "r" {
        return true;
    }
    let mut chars = format.chars().peekable();
    if chars.peek() == Some(&'w') {
        chars.next();
    }
    if matches!(chars.peek(), Some('d' | 'D')) {
        chars.next();
    }
    if matches!(chars.peek(), Some('t' | 'T')) {
        chars.next();
    }
    chars.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_roundtrip_preserves_fields() {
        let raw = RawMessageEntity::MessageEntityPre {
            offset: 1,
            length: 4,
            language: "rust".to_owned(),
        };
        let entity = MessageEntity::from_raw(raw.clone());
        assert_eq!(entity.entity_type, MessageEntityType::Pre);
        assert_eq!(entity.language.as_deref(), Some("rust"));
        assert_eq!(entity.to_raw().unwrap(), raw);
    }

    #[test]
    fn diff_entity_is_preserved_whole() {
        let raw = RawMessageEntity::MessageEntityDiffReplace {
            offset: 2,
            length: 3,
            old_text: "old".to_owned(),
        };
        let entity = MessageEntity::from_raw(raw.clone());
        assert_eq!(entity.entity_type, MessageEntityType::Unknown);
        assert_eq!(entity.to_raw().unwrap(), raw);
    }

    #[test]
    fn formatted_date_format_roundtrip() {
        let raw = RawMessageEntity::MessageEntityFormattedDate {
            relative: false,
            short_time: false,
            long_time: true,
            short_date: false,
            long_date: true,
            day_of_week: true,
            offset: 0,
            length: 5,
            date: 1_700_000_000,
        };
        let entity = MessageEntity::from_raw(raw.clone());
        assert_eq!(entity.date_time_format.as_deref(), Some("wDT"));
        assert_eq!(entity.to_raw().unwrap(), raw);
    }
}
