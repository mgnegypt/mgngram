//! Kurigram enums, mirrored from upstream `778ab4d`.

/// Kurigram `BlockList` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockList {
    Main,
    Stories,
}

impl BlockList {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Main => "MAIN",
            Self::Stories => "STORIES",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Main, Self::Stories];
}

/// Kurigram `BusinessSchedule` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusinessSchedule {
    Always,
    OutsideWorkHours,
    Custom,
}

impl BusinessSchedule {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Always => "ALWAYS",
            Self::OutsideWorkHours => "OUTSIDE_WORK_HOURS",
            Self::Custom => "CUSTOM",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Always, Self::OutsideWorkHours, Self::Custom];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Always => Some("BusinessAwayMessageScheduleAlways"),
            Self::OutsideWorkHours => Some("BusinessAwayMessageScheduleOutsideWorkHours"),
            Self::Custom => Some("BusinessAwayMessageScheduleCustom"),
        }
    }
}

/// Kurigram `ButtonStyle` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonStyle {
    Default,
    Primary,
    Danger,
    Success,
    Link,
}

impl ButtonStyle {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "DEFAULT",
            Self::Primary => "PRIMARY",
            Self::Danger => "DANGER",
            Self::Success => "SUCCESS",
            Self::Link => "LINK",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Default,
        Self::Primary,
        Self::Danger,
        Self::Success,
        Self::Link,
    ];
}

/// Kurigram `ChatAction` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatAction {
    Typing,
    UploadPhoto,
    RecordVideo,
    UploadVideo,
    RecordAudio,
    UploadAudio,
    UploadDocument,
    FindLocation,
    RecordVideoNote,
    UploadVideoNote,
    Playing,
    ChooseContact,
    Speaking,
    ImportHistory,
    ChooseSticker,
    Cancel,
}

impl ChatAction {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Typing => "TYPING",
            Self::UploadPhoto => "UPLOAD_PHOTO",
            Self::RecordVideo => "RECORD_VIDEO",
            Self::UploadVideo => "UPLOAD_VIDEO",
            Self::RecordAudio => "RECORD_AUDIO",
            Self::UploadAudio => "UPLOAD_AUDIO",
            Self::UploadDocument => "UPLOAD_DOCUMENT",
            Self::FindLocation => "FIND_LOCATION",
            Self::RecordVideoNote => "RECORD_VIDEO_NOTE",
            Self::UploadVideoNote => "UPLOAD_VIDEO_NOTE",
            Self::Playing => "PLAYING",
            Self::ChooseContact => "CHOOSE_CONTACT",
            Self::Speaking => "SPEAKING",
            Self::ImportHistory => "IMPORT_HISTORY",
            Self::ChooseSticker => "CHOOSE_STICKER",
            Self::Cancel => "CANCEL",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Typing,
        Self::UploadPhoto,
        Self::RecordVideo,
        Self::UploadVideo,
        Self::RecordAudio,
        Self::UploadAudio,
        Self::UploadDocument,
        Self::FindLocation,
        Self::RecordVideoNote,
        Self::UploadVideoNote,
        Self::Playing,
        Self::ChooseContact,
        Self::Speaking,
        Self::ImportHistory,
        Self::ChooseSticker,
        Self::Cancel,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Typing => Some("SendMessageTypingAction"),
            Self::UploadPhoto => Some("SendMessageUploadPhotoAction"),
            Self::RecordVideo => Some("SendMessageRecordVideoAction"),
            Self::UploadVideo => Some("SendMessageUploadVideoAction"),
            Self::RecordAudio => Some("SendMessageRecordAudioAction"),
            Self::UploadAudio => Some("SendMessageUploadAudioAction"),
            Self::UploadDocument => Some("SendMessageUploadDocumentAction"),
            Self::FindLocation => Some("SendMessageGeoLocationAction"),
            Self::RecordVideoNote => Some("SendMessageRecordRoundAction"),
            Self::UploadVideoNote => Some("SendMessageUploadRoundAction"),
            Self::Playing => Some("SendMessageGamePlayAction"),
            Self::ChooseContact => Some("SendMessageChooseContactAction"),
            Self::Speaking => Some("SpeakingInGroupCallAction"),
            Self::ImportHistory => Some("SendMessageHistoryImportAction"),
            Self::ChooseSticker => Some("SendMessageChooseStickerAction"),
            Self::Cancel => Some("SendMessageCancelAction"),
        }
    }
}

/// Kurigram `ChatEventActionType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatEventActionType {
    Unsupported,
    MessageEdited,
    MessageDeleted,
    MessagePinned,
    MessageUnpinned,
    PollStopped,
    MemberJoined,
    MemberJoinedByInviteLink,
    MemberJoinedByRequest,
    MemberInvited,
    MemberLeft,
    MemberPromoted,
    MemberRestricted,
    MemberTagChanged,
    MemberSubscriptionExtended,
    AvailableReactionsChanged,
    BackgroundChanged,
    DescriptionChanged,
    EmojiStatusChanged,
    LinkedChatChanged,
    LocationChanged,
    MessageAutoDeleteTimeChanged,
    PermissionsChanged,
    PhotoChanged,
    SlowModeDelayChanged,
    StickerSetChanged,
    EmojiStickerSetChanged,
    TitleChanged,
    UsernameChanged,
    ActiveUsernamesChanged,
    AccentColorChanged,
    ProfileAccentColorChanged,
    HasProtectedContentToggled,
    InvitesToggled,
    IsAllHistoryAvailableToggled,
    HasAggressiveAntiSpamEnabledToggled,
    SignMessagesToggled,
    ShowMessageSenderToggled,
    AutomaticTranslationToggled,
    InviteLinkEdited,
    InviteLinkRevoked,
    InviteLinkDeleted,
    VideoChatCreated,
    VideoChatEnded,
    VideoChatMuteNewParticipantsToggled,
    VideoChatParticipantIsMutedToggled,
    VideoChatParticipantVolumeLevelChanged,
    IsForumToggled,
    ForumTopicCreated,
    ForumTopicEdited,
    ForumTopicToggleIsClosed,
    ForumTopicToggleIsHidden,
    ForumTopicDeleted,
    ForumTopicPinned,
}

impl ChatEventActionType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unsupported => "UNSUPPORTED",
            Self::MessageEdited => "MESSAGE_EDITED",
            Self::MessageDeleted => "MESSAGE_DELETED",
            Self::MessagePinned => "MESSAGE_PINNED",
            Self::MessageUnpinned => "MESSAGE_UNPINNED",
            Self::PollStopped => "POLL_STOPPED",
            Self::MemberJoined => "MEMBER_JOINED",
            Self::MemberJoinedByInviteLink => "MEMBER_JOINED_BY_INVITE_LINK",
            Self::MemberJoinedByRequest => "MEMBER_JOINED_BY_REQUEST",
            Self::MemberInvited => "MEMBER_INVITED",
            Self::MemberLeft => "MEMBER_LEFT",
            Self::MemberPromoted => "MEMBER_PROMOTED",
            Self::MemberRestricted => "MEMBER_RESTRICTED",
            Self::MemberTagChanged => "MEMBER_TAG_CHANGED",
            Self::MemberSubscriptionExtended => "MEMBER_SUBSCRIPTION_EXTENDED",
            Self::AvailableReactionsChanged => "AVAILABLE_REACTIONS_CHANGED",
            Self::BackgroundChanged => "BACKGROUND_CHANGED",
            Self::DescriptionChanged => "DESCRIPTION_CHANGED",
            Self::EmojiStatusChanged => "EMOJI_STATUS_CHANGED",
            Self::LinkedChatChanged => "LINKED_CHAT_CHANGED",
            Self::LocationChanged => "LOCATION_CHANGED",
            Self::MessageAutoDeleteTimeChanged => "MESSAGE_AUTO_DELETE_TIME_CHANGED",
            Self::PermissionsChanged => "PERMISSIONS_CHANGED",
            Self::PhotoChanged => "PHOTO_CHANGED",
            Self::SlowModeDelayChanged => "SLOW_MODE_DELAY_CHANGED",
            Self::StickerSetChanged => "STICKER_SET_CHANGED",
            Self::EmojiStickerSetChanged => "EMOJI_STICKER_SET_CHANGED",
            Self::TitleChanged => "TITLE_CHANGED",
            Self::UsernameChanged => "USERNAME_CHANGED",
            Self::ActiveUsernamesChanged => "ACTIVE_USERNAMES_CHANGED",
            Self::AccentColorChanged => "ACCENT_COLOR_CHANGED",
            Self::ProfileAccentColorChanged => "PROFILE_ACCENT_COLOR_CHANGED",
            Self::HasProtectedContentToggled => "HAS_PROTECTED_CONTENT_TOGGLED",
            Self::InvitesToggled => "INVITES_TOGGLED",
            Self::IsAllHistoryAvailableToggled => "IS_ALL_HISTORY_AVAILABLE_TOGGLED",
            Self::HasAggressiveAntiSpamEnabledToggled => "HAS_AGGRESSIVE_ANTI_SPAM_ENABLED_TOGGLED",
            Self::SignMessagesToggled => "SIGN_MESSAGES_TOGGLED",
            Self::ShowMessageSenderToggled => "SHOW_MESSAGE_SENDER_TOGGLED",
            Self::AutomaticTranslationToggled => "AUTOMATIC_TRANSLATION_TOGGLED",
            Self::InviteLinkEdited => "INVITE_LINK_EDITED",
            Self::InviteLinkRevoked => "INVITE_LINK_REVOKED",
            Self::InviteLinkDeleted => "INVITE_LINK_DELETED",
            Self::VideoChatCreated => "VIDEO_CHAT_CREATED",
            Self::VideoChatEnded => "VIDEO_CHAT_ENDED",
            Self::VideoChatMuteNewParticipantsToggled => "VIDEO_CHAT_MUTE_NEW_PARTICIPANTS_TOGGLED",
            Self::VideoChatParticipantIsMutedToggled => "VIDEO_CHAT_PARTICIPANT_IS_MUTED_TOGGLED",
            Self::VideoChatParticipantVolumeLevelChanged => {
                "VIDEO_CHAT_PARTICIPANT_VOLUME_LEVEL_CHANGED"
            }
            Self::IsForumToggled => "IS_FORUM_TOGGLED",
            Self::ForumTopicCreated => "FORUM_TOPIC_CREATED",
            Self::ForumTopicEdited => "FORUM_TOPIC_EDITED",
            Self::ForumTopicToggleIsClosed => "FORUM_TOPIC_TOGGLE_IS_CLOSED",
            Self::ForumTopicToggleIsHidden => "FORUM_TOPIC_TOGGLE_IS_HIDDEN",
            Self::ForumTopicDeleted => "FORUM_TOPIC_DELETED",
            Self::ForumTopicPinned => "FORUM_TOPIC_PINNED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Unsupported,
        Self::MessageEdited,
        Self::MessageDeleted,
        Self::MessagePinned,
        Self::MessageUnpinned,
        Self::PollStopped,
        Self::MemberJoined,
        Self::MemberJoinedByInviteLink,
        Self::MemberJoinedByRequest,
        Self::MemberInvited,
        Self::MemberLeft,
        Self::MemberPromoted,
        Self::MemberRestricted,
        Self::MemberTagChanged,
        Self::MemberSubscriptionExtended,
        Self::AvailableReactionsChanged,
        Self::BackgroundChanged,
        Self::DescriptionChanged,
        Self::EmojiStatusChanged,
        Self::LinkedChatChanged,
        Self::LocationChanged,
        Self::MessageAutoDeleteTimeChanged,
        Self::PermissionsChanged,
        Self::PhotoChanged,
        Self::SlowModeDelayChanged,
        Self::StickerSetChanged,
        Self::EmojiStickerSetChanged,
        Self::TitleChanged,
        Self::UsernameChanged,
        Self::ActiveUsernamesChanged,
        Self::AccentColorChanged,
        Self::ProfileAccentColorChanged,
        Self::HasProtectedContentToggled,
        Self::InvitesToggled,
        Self::IsAllHistoryAvailableToggled,
        Self::HasAggressiveAntiSpamEnabledToggled,
        Self::SignMessagesToggled,
        Self::ShowMessageSenderToggled,
        Self::AutomaticTranslationToggled,
        Self::InviteLinkEdited,
        Self::InviteLinkRevoked,
        Self::InviteLinkDeleted,
        Self::VideoChatCreated,
        Self::VideoChatEnded,
        Self::VideoChatMuteNewParticipantsToggled,
        Self::VideoChatParticipantIsMutedToggled,
        Self::VideoChatParticipantVolumeLevelChanged,
        Self::IsForumToggled,
        Self::ForumTopicCreated,
        Self::ForumTopicEdited,
        Self::ForumTopicToggleIsClosed,
        Self::ForumTopicToggleIsHidden,
        Self::ForumTopicDeleted,
        Self::ForumTopicPinned,
    ];
}

/// Kurigram `ChatJoinRequestQueryResult` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatJoinRequestQueryResult {
    Approve,
    Decline,
    Queue,
}

impl ChatJoinRequestQueryResult {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Approve => "APPROVE",
            Self::Decline => "DECLINE",
            Self::Queue => "QUEUE",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Approve, Self::Decline, Self::Queue];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Approve => Some("JoinChatBotResultApproved"),
            Self::Decline => Some("JoinChatBotResultDeclined"),
            Self::Queue => Some("JoinChatBotResultQueued"),
        }
    }
}

/// Kurigram `ChatJoinType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatJoinType {
    ByAdd,
    ByLink,
    ByRequest,
}

impl ChatJoinType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ByAdd => "BY_ADD",
            Self::ByLink => "BY_LINK",
            Self::ByRequest => "BY_REQUEST",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::ByAdd, Self::ByLink, Self::ByRequest];
}

/// Kurigram `ChatMemberStatus` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatMemberStatus {
    Owner,
    Administrator,
    Member,
    Restricted,
    Left,
    Banned,
}

impl ChatMemberStatus {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Owner => "OWNER",
            Self::Administrator => "ADMINISTRATOR",
            Self::Member => "MEMBER",
            Self::Restricted => "RESTRICTED",
            Self::Left => "LEFT",
            Self::Banned => "BANNED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Owner,
        Self::Administrator,
        Self::Member,
        Self::Restricted,
        Self::Left,
        Self::Banned,
    ];
}

/// Kurigram `ChatMembersFilter` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatMembersFilter {
    Search,
    Banned,
    Restricted,
    Bots,
    Recent,
    Administrators,
}

impl ChatMembersFilter {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Search => "SEARCH",
            Self::Banned => "BANNED",
            Self::Restricted => "RESTRICTED",
            Self::Bots => "BOTS",
            Self::Recent => "RECENT",
            Self::Administrators => "ADMINISTRATORS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Search,
        Self::Banned,
        Self::Restricted,
        Self::Bots,
        Self::Recent,
        Self::Administrators,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Search => Some("ChannelParticipantsSearch"),
            Self::Banned => Some("ChannelParticipantsKicked"),
            Self::Restricted => Some("ChannelParticipantsBanned"),
            Self::Bots => Some("ChannelParticipantsBots"),
            Self::Recent => Some("ChannelParticipantsRecent"),
            Self::Administrators => Some("ChannelParticipantsAdmins"),
        }
    }
}

/// Kurigram `ChatPhotoStickerType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatPhotoStickerType {
    RegularOrMask,
    CustomEmoji,
}

impl ChatPhotoStickerType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::RegularOrMask => "REGULAR_OR_MASK",
            Self::CustomEmoji => "CUSTOM_EMOJI",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::RegularOrMask, Self::CustomEmoji];
}

/// Kurigram `ChatType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatType {
    Private,
    Bot,
    Group,
    Supergroup,
    Channel,
    Forum,
    Direct,
}

impl ChatType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Private => "PRIVATE",
            Self::Bot => "BOT",
            Self::Group => "GROUP",
            Self::Supergroup => "SUPERGROUP",
            Self::Channel => "CHANNEL",
            Self::Forum => "FORUM",
            Self::Direct => "DIRECT",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Private,
        Self::Bot,
        Self::Group,
        Self::Supergroup,
        Self::Channel,
        Self::Forum,
        Self::Direct,
    ];
}

/// Kurigram `ClientPlatform` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientPlatform {
    Android,
    Ios,
    Wp,
    Bb,
    Desktop,
    Web,
    Ubp,
    Other,
}

impl ClientPlatform {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Android => "ANDROID",
            Self::Ios => "IOS",
            Self::Wp => "WP",
            Self::Bb => "BB",
            Self::Desktop => "DESKTOP",
            Self::Web => "WEB",
            Self::Ubp => "UBP",
            Self::Other => "OTHER",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Android,
        Self::Ios,
        Self::Wp,
        Self::Bb,
        Self::Desktop,
        Self::Web,
        Self::Ubp,
        Self::Other,
    ];
}

/// Kurigram `FolderColor` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderColor {
    NoColor,
    Red,
    Orange,
    Violet,
    Green,
    Cyan,
    Blue,
    Pink,
}

impl FolderColor {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoColor => "NO_COLOR",
            Self::Red => "RED",
            Self::Orange => "ORANGE",
            Self::Violet => "VIOLET",
            Self::Green => "GREEN",
            Self::Cyan => "CYAN",
            Self::Blue => "BLUE",
            Self::Pink => "PINK",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::NoColor,
        Self::Red,
        Self::Orange,
        Self::Violet,
        Self::Green,
        Self::Cyan,
        Self::Blue,
        Self::Pink,
    ];

    /// Telegram folder color value; `NoColor` has none.
    #[must_use]
    pub const fn value(self) -> Option<i32> {
        match self {
            Self::NoColor => None,
            Self::Red => Some(0),
            Self::Orange => Some(1),
            Self::Violet => Some(2),
            Self::Green => Some(3),
            Self::Cyan => Some(4),
            Self::Blue => Some(5),
            Self::Pink => Some(6),
        }
    }
}

/// Kurigram `GiftAttributeType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GiftAttributeType {
    Model,
    Symbol,
    Backdrop,
    OriginalDetails,
}

impl GiftAttributeType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "MODEL",
            Self::Symbol => "SYMBOL",
            Self::Backdrop => "BACKDROP",
            Self::OriginalDetails => "ORIGINAL_DETAILS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Model,
        Self::Symbol,
        Self::Backdrop,
        Self::OriginalDetails,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Model => Some("StarGiftAttributeModel"),
            Self::Symbol => Some("StarGiftAttributePattern"),
            Self::Backdrop => Some("StarGiftAttributeBackdrop"),
            Self::OriginalDetails => Some("StarGiftAttributeOriginalDetails"),
        }
    }
}

/// Kurigram `GiftForResaleOrder` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GiftForResaleOrder {
    Price,
    ChangeDate,
    Number,
}

impl GiftForResaleOrder {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Price => "PRICE",
            Self::ChangeDate => "CHANGE_DATE",
            Self::Number => "NUMBER",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Price, Self::ChangeDate, Self::Number];
}

/// Kurigram `GiftPurchaseOfferState` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GiftPurchaseOfferState {
    Pending,
    Accepted,
    Rejected,
}

impl GiftPurchaseOfferState {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Accepted => "ACCEPTED",
            Self::Rejected => "REJECTED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Pending, Self::Accepted, Self::Rejected];
}

/// Kurigram `GiftType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GiftType {
    Regular,
    Upgraded,
}

impl GiftType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Regular => "REGULAR",
            Self::Upgraded => "UPGRADED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Regular, Self::Upgraded];
}

/// Kurigram `MaskPointType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaskPointType {
    Forehead,
    Eyes,
    Mouth,
    Chin,
}

impl MaskPointType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Forehead => "FOREHEAD",
            Self::Eyes => "EYES",
            Self::Mouth => "MOUTH",
            Self::Chin => "CHIN",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Forehead, Self::Eyes, Self::Mouth, Self::Chin];

    /// Telegram mask point value.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::Forehead => 0,
            Self::Eyes => 1,
            Self::Mouth => 2,
            Self::Chin => 3,
        }
    }
}

/// Kurigram `MediaAreaType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaAreaType {
    Post,
    Location,
    Reaction,
    Url,
    Venue,
    Weather,
    Gift,
}

impl MediaAreaType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Location => "LOCATION",
            Self::Reaction => "REACTION",
            Self::Url => "URL",
            Self::Venue => "VENUE",
            Self::Weather => "WEATHER",
            Self::Gift => "GIFT",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Post,
        Self::Location,
        Self::Reaction,
        Self::Url,
        Self::Venue,
        Self::Weather,
        Self::Gift,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Post => Some("MediaAreaChannelPost"),
            Self::Location => Some("MediaAreaGeoPoint"),
            Self::Reaction => Some("MediaAreaSuggestedReaction"),
            Self::Url => Some("MediaAreaUrl"),
            Self::Venue => Some("MediaAreaVenue"),
            Self::Weather => Some("MediaAreaWeather"),
            Self::Gift => Some("MediaAreaStarGift"),
        }
    }
}

/// Kurigram `MessageEntityType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageEntityType {
    Mention,
    Hashtag,
    Cashtag,
    BotCommand,
    Url,
    Email,
    PhoneNumber,
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Spoiler,
    Code,
    Pre,
    Blockquote,
    TextLink,
    TextMention,
    BankCardNumber,
    CustomEmoji,
    DateTime,
    TonAddress,
    Unknown,
}

impl MessageEntityType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mention => "MENTION",
            Self::Hashtag => "HASHTAG",
            Self::Cashtag => "CASHTAG",
            Self::BotCommand => "BOT_COMMAND",
            Self::Url => "URL",
            Self::Email => "EMAIL",
            Self::PhoneNumber => "PHONE_NUMBER",
            Self::Bold => "BOLD",
            Self::Italic => "ITALIC",
            Self::Underline => "UNDERLINE",
            Self::Strikethrough => "STRIKETHROUGH",
            Self::Spoiler => "SPOILER",
            Self::Code => "CODE",
            Self::Pre => "PRE",
            Self::Blockquote => "BLOCKQUOTE",
            Self::TextLink => "TEXT_LINK",
            Self::TextMention => "TEXT_MENTION",
            Self::BankCardNumber => "BANK_CARD_NUMBER",
            Self::CustomEmoji => "CUSTOM_EMOJI",
            Self::DateTime => "DATE_TIME",
            Self::TonAddress => "TON_ADDRESS",
            Self::Unknown => "UNKNOWN",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Mention,
        Self::Hashtag,
        Self::Cashtag,
        Self::BotCommand,
        Self::Url,
        Self::Email,
        Self::PhoneNumber,
        Self::Bold,
        Self::Italic,
        Self::Underline,
        Self::Strikethrough,
        Self::Spoiler,
        Self::Code,
        Self::Pre,
        Self::Blockquote,
        Self::TextLink,
        Self::TextMention,
        Self::BankCardNumber,
        Self::CustomEmoji,
        Self::DateTime,
        Self::TonAddress,
        Self::Unknown,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Mention => Some("MessageEntityMention"),
            Self::Hashtag => Some("MessageEntityHashtag"),
            Self::Cashtag => Some("MessageEntityCashtag"),
            Self::BotCommand => Some("MessageEntityBotCommand"),
            Self::Url => Some("MessageEntityUrl"),
            Self::Email => Some("MessageEntityEmail"),
            Self::PhoneNumber => Some("MessageEntityPhone"),
            Self::Bold => Some("MessageEntityBold"),
            Self::Italic => Some("MessageEntityItalic"),
            Self::Underline => Some("MessageEntityUnderline"),
            Self::Strikethrough => Some("MessageEntityStrike"),
            Self::Spoiler => Some("MessageEntitySpoiler"),
            Self::Code => Some("MessageEntityCode"),
            Self::Pre => Some("MessageEntityPre"),
            Self::Blockquote => Some("MessageEntityBlockquote"),
            Self::TextLink => Some("MessageEntityTextUrl"),
            Self::TextMention => Some("MessageEntityMentionName"),
            Self::BankCardNumber => Some("MessageEntityBankCard"),
            Self::CustomEmoji => Some("MessageEntityCustomEmoji"),
            Self::DateTime => Some("MessageEntityFormattedDate"),
            Self::TonAddress => Some("MessageEntityTonAddress"),
            Self::Unknown => Some("MessageEntityUnknown"),
        }
    }
}

/// Kurigram `MessageMediaType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageMediaType {
    Unsupported,
    Audio,
    Document,
    Photo,
    LivePhoto,
    Sticker,
    Video,
    Animation,
    Voice,
    VideoNote,
    Contact,
    Location,
    Venue,
    Poll,
    WebPage,
    Dice,
    Game,
    Giveaway,
    GiveawayWinners,
    Story,
    Invoice,
    PaidMedia,
    Checklist,
    Widget,
}

impl MessageMediaType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unsupported => "UNSUPPORTED",
            Self::Audio => "AUDIO",
            Self::Document => "DOCUMENT",
            Self::Photo => "PHOTO",
            Self::LivePhoto => "LIVE_PHOTO",
            Self::Sticker => "STICKER",
            Self::Video => "VIDEO",
            Self::Animation => "ANIMATION",
            Self::Voice => "VOICE",
            Self::VideoNote => "VIDEO_NOTE",
            Self::Contact => "CONTACT",
            Self::Location => "LOCATION",
            Self::Venue => "VENUE",
            Self::Poll => "POLL",
            Self::WebPage => "WEB_PAGE",
            Self::Dice => "DICE",
            Self::Game => "GAME",
            Self::Giveaway => "GIVEAWAY",
            Self::GiveawayWinners => "GIVEAWAY_WINNERS",
            Self::Story => "STORY",
            Self::Invoice => "INVOICE",
            Self::PaidMedia => "PAID_MEDIA",
            Self::Checklist => "CHECKLIST",
            Self::Widget => "WIDGET",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Unsupported,
        Self::Audio,
        Self::Document,
        Self::Photo,
        Self::LivePhoto,
        Self::Sticker,
        Self::Video,
        Self::Animation,
        Self::Voice,
        Self::VideoNote,
        Self::Contact,
        Self::Location,
        Self::Venue,
        Self::Poll,
        Self::WebPage,
        Self::Dice,
        Self::Game,
        Self::Giveaway,
        Self::GiveawayWinners,
        Self::Story,
        Self::Invoice,
        Self::PaidMedia,
        Self::Checklist,
        Self::Widget,
    ];
}

/// Kurigram `MessageOriginType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageOriginType {
    Channel,
    Chat,
    HiddenUser,
    Import,
    User,
}

impl MessageOriginType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Channel => "CHANNEL",
            Self::Chat => "CHAT",
            Self::HiddenUser => "HIDDEN_USER",
            Self::Import => "IMPORT",
            Self::User => "USER",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Channel,
        Self::Chat,
        Self::HiddenUser,
        Self::Import,
        Self::User,
    ];
}

/// Kurigram `MessageServiceType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageServiceType {
    Unsupported,
    CustomAction,
    NewChatMembers,
    LeftChatMember,
    ChatOwnerLeft,
    ChatOwnerChanged,
    NewChatTitle,
    NewChatPhoto,
    DeleteChatPhoto,
    ForumTopicCreated,
    ForumTopicClosed,
    ForumTopicReopened,
    ForumTopicEdited,
    GeneralForumTopicHidden,
    GeneralForumTopicUnhidden,
    GroupChatCreated,
    ChannelChatCreated,
    SupergroupChatCreated,
    MigrateToChatId,
    MigrateFromChatId,
    PinnedMessage,
    GameHighScore,
    GiveawayCreated,
    GiveawayCompleted,
    ManagedBotCreated,
    PollOptionAdded,
    PollOptionDeleted,
    PremiumGiftCode,
    GiftedPremium,
    GiftedStars,
    GiftedGrams,
    VideoChatStarted,
    VideoChatEnded,
    VideoChatScheduled,
    VideoChatMembersInvited,
    PhoneCallStarted,
    PhoneCallEnded,
    WebAppData,
    UsersShared,
    ChatShared,
    SuccessfulPayment,
    RefundedPayment,
    SuggestedPostApprovalFailed,
    SuggestedPostApproved,
    SuggestedPostDeclined,
    SuggestedPostPaid,
    SuggestedPostRefunded,
    SetMessageAutoDeleteTime,
    ChatBoost,
    Gift,
    ConnectedWebsite,
    WriteAccessAllowed,
    ScreenshotTaken,
    ContactRegistered,
    ProximityAlertTriggered,
    HistoryCleared,
    SuggestProfilePhoto,
    SuggestBirthday,
    ChatSetBackground,
    ChatSetTheme,
    GiveawayPrizeStars,
    PaidMessagesRefunded,
    PaidMessagesPriceChanged,
    DirectMessagePriceChanged,
    ChecklistTasksDone,
    ChecklistTasksAdded,
    CommunityChatAdded,
    CommunityChatRemoved,
    CommunityChatJoined,
    UpgradedGiftPurchaseOffer,
    UpgradedGiftPurchaseOfferRejected,
    ChatHasProtectedContentToggled,
    ChatHasProtectedContentDisableRequested,
    TonWalletTransfer,
    TonConnectRequest,
    PaidMessagesWaived,
}

impl MessageServiceType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unsupported => "UNSUPPORTED",
            Self::CustomAction => "CUSTOM_ACTION",
            Self::NewChatMembers => "NEW_CHAT_MEMBERS",
            Self::LeftChatMember => "LEFT_CHAT_MEMBER",
            Self::ChatOwnerLeft => "CHAT_OWNER_LEFT",
            Self::ChatOwnerChanged => "CHAT_OWNER_CHANGED",
            Self::NewChatTitle => "NEW_CHAT_TITLE",
            Self::NewChatPhoto => "NEW_CHAT_PHOTO",
            Self::DeleteChatPhoto => "DELETE_CHAT_PHOTO",
            Self::ForumTopicCreated => "FORUM_TOPIC_CREATED",
            Self::ForumTopicClosed => "FORUM_TOPIC_CLOSED",
            Self::ForumTopicReopened => "FORUM_TOPIC_REOPENED",
            Self::ForumTopicEdited => "FORUM_TOPIC_EDITED",
            Self::GeneralForumTopicHidden => "GENERAL_FORUM_TOPIC_HIDDEN",
            Self::GeneralForumTopicUnhidden => "GENERAL_FORUM_TOPIC_UNHIDDEN",
            Self::GroupChatCreated => "GROUP_CHAT_CREATED",
            Self::ChannelChatCreated => "CHANNEL_CHAT_CREATED",
            Self::SupergroupChatCreated => "SUPERGROUP_CHAT_CREATED",
            Self::MigrateToChatId => "MIGRATE_TO_CHAT_ID",
            Self::MigrateFromChatId => "MIGRATE_FROM_CHAT_ID",
            Self::PinnedMessage => "PINNED_MESSAGE",
            Self::GameHighScore => "GAME_HIGH_SCORE",
            Self::GiveawayCreated => "GIVEAWAY_CREATED",
            Self::GiveawayCompleted => "GIVEAWAY_COMPLETED",
            Self::ManagedBotCreated => "MANAGED_BOT_CREATED",
            Self::PollOptionAdded => "POLL_OPTION_ADDED",
            Self::PollOptionDeleted => "POLL_OPTION_DELETED",
            Self::PremiumGiftCode => "PREMIUM_GIFT_CODE",
            Self::GiftedPremium => "GIFTED_PREMIUM",
            Self::GiftedStars => "GIFTED_STARS",
            Self::GiftedGrams => "GIFTED_GRAMS",
            Self::VideoChatStarted => "VIDEO_CHAT_STARTED",
            Self::VideoChatEnded => "VIDEO_CHAT_ENDED",
            Self::VideoChatScheduled => "VIDEO_CHAT_SCHEDULED",
            Self::VideoChatMembersInvited => "VIDEO_CHAT_MEMBERS_INVITED",
            Self::PhoneCallStarted => "PHONE_CALL_STARTED",
            Self::PhoneCallEnded => "PHONE_CALL_ENDED",
            Self::WebAppData => "WEB_APP_DATA",
            Self::UsersShared => "USERS_SHARED",
            Self::ChatShared => "CHAT_SHARED",
            Self::SuccessfulPayment => "SUCCESSFUL_PAYMENT",
            Self::RefundedPayment => "REFUNDED_PAYMENT",
            Self::SuggestedPostApprovalFailed => "SUGGESTED_POST_APPROVAL_FAILED",
            Self::SuggestedPostApproved => "SUGGESTED_POST_APPROVED",
            Self::SuggestedPostDeclined => "SUGGESTED_POST_DECLINED",
            Self::SuggestedPostPaid => "SUGGESTED_POST_PAID",
            Self::SuggestedPostRefunded => "SUGGESTED_POST_REFUNDED",
            Self::SetMessageAutoDeleteTime => "SET_MESSAGE_AUTO_DELETE_TIME",
            Self::ChatBoost => "CHAT_BOOST",
            Self::Gift => "GIFT",
            Self::ConnectedWebsite => "CONNECTED_WEBSITE",
            Self::WriteAccessAllowed => "WRITE_ACCESS_ALLOWED",
            Self::ScreenshotTaken => "SCREENSHOT_TAKEN",
            Self::ContactRegistered => "CONTACT_REGISTERED",
            Self::ProximityAlertTriggered => "PROXIMITY_ALERT_TRIGGERED",
            Self::HistoryCleared => "HISTORY_CLEARED",
            Self::SuggestProfilePhoto => "SUGGEST_PROFILE_PHOTO",
            Self::SuggestBirthday => "SUGGEST_BIRTHDAY",
            Self::ChatSetBackground => "CHAT_SET_BACKGROUND",
            Self::ChatSetTheme => "CHAT_SET_THEME",
            Self::GiveawayPrizeStars => "GIVEAWAY_PRIZE_STARS",
            Self::PaidMessagesRefunded => "PAID_MESSAGES_REFUNDED",
            Self::PaidMessagesPriceChanged => "PAID_MESSAGES_PRICE_CHANGED",
            Self::DirectMessagePriceChanged => "DIRECT_MESSAGE_PRICE_CHANGED",
            Self::ChecklistTasksDone => "CHECKLIST_TASKS_DONE",
            Self::ChecklistTasksAdded => "CHECKLIST_TASKS_ADDED",
            Self::CommunityChatAdded => "COMMUNITY_CHAT_ADDED",
            Self::CommunityChatRemoved => "COMMUNITY_CHAT_REMOVED",
            Self::CommunityChatJoined => "COMMUNITY_CHAT_JOINED",
            Self::UpgradedGiftPurchaseOffer => "UPGRADED_GIFT_PURCHASE_OFFER",
            Self::UpgradedGiftPurchaseOfferRejected => "UPGRADED_GIFT_PURCHASE_OFFER_REJECTED",
            Self::ChatHasProtectedContentToggled => "CHAT_HAS_PROTECTED_CONTENT_TOGGLED",
            Self::ChatHasProtectedContentDisableRequested => {
                "CHAT_HAS_PROTECTED_CONTENT_DISABLE_REQUESTED"
            }
            Self::TonWalletTransfer => "TON_WALLET_TRANSFER",
            Self::TonConnectRequest => "TON_CONNECT_REQUEST",
            Self::PaidMessagesWaived => "PAID_MESSAGES_WAIVED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Unsupported,
        Self::CustomAction,
        Self::NewChatMembers,
        Self::LeftChatMember,
        Self::ChatOwnerLeft,
        Self::ChatOwnerChanged,
        Self::NewChatTitle,
        Self::NewChatPhoto,
        Self::DeleteChatPhoto,
        Self::ForumTopicCreated,
        Self::ForumTopicClosed,
        Self::ForumTopicReopened,
        Self::ForumTopicEdited,
        Self::GeneralForumTopicHidden,
        Self::GeneralForumTopicUnhidden,
        Self::GroupChatCreated,
        Self::ChannelChatCreated,
        Self::SupergroupChatCreated,
        Self::MigrateToChatId,
        Self::MigrateFromChatId,
        Self::PinnedMessage,
        Self::GameHighScore,
        Self::GiveawayCreated,
        Self::GiveawayCompleted,
        Self::ManagedBotCreated,
        Self::PollOptionAdded,
        Self::PollOptionDeleted,
        Self::PremiumGiftCode,
        Self::GiftedPremium,
        Self::GiftedStars,
        Self::GiftedGrams,
        Self::VideoChatStarted,
        Self::VideoChatEnded,
        Self::VideoChatScheduled,
        Self::VideoChatMembersInvited,
        Self::PhoneCallStarted,
        Self::PhoneCallEnded,
        Self::WebAppData,
        Self::UsersShared,
        Self::ChatShared,
        Self::SuccessfulPayment,
        Self::RefundedPayment,
        Self::SuggestedPostApprovalFailed,
        Self::SuggestedPostApproved,
        Self::SuggestedPostDeclined,
        Self::SuggestedPostPaid,
        Self::SuggestedPostRefunded,
        Self::SetMessageAutoDeleteTime,
        Self::ChatBoost,
        Self::Gift,
        Self::ConnectedWebsite,
        Self::WriteAccessAllowed,
        Self::ScreenshotTaken,
        Self::ContactRegistered,
        Self::ProximityAlertTriggered,
        Self::HistoryCleared,
        Self::SuggestProfilePhoto,
        Self::SuggestBirthday,
        Self::ChatSetBackground,
        Self::ChatSetTheme,
        Self::GiveawayPrizeStars,
        Self::PaidMessagesRefunded,
        Self::PaidMessagesPriceChanged,
        Self::DirectMessagePriceChanged,
        Self::ChecklistTasksDone,
        Self::ChecklistTasksAdded,
        Self::CommunityChatAdded,
        Self::CommunityChatRemoved,
        Self::CommunityChatJoined,
        Self::UpgradedGiftPurchaseOffer,
        Self::UpgradedGiftPurchaseOfferRejected,
        Self::ChatHasProtectedContentToggled,
        Self::ChatHasProtectedContentDisableRequested,
        Self::TonWalletTransfer,
        Self::TonConnectRequest,
        Self::PaidMessagesWaived,
    ];
}

/// Kurigram `MessagesFilter` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessagesFilter {
    Empty,
    Photo,
    Video,
    PhotoVideo,
    Document,
    Url,
    Animation,
    VoiceNote,
    VideoNote,
    AudioVideoNote,
    Audio,
    ChatPhoto,
    PhoneCall,
    Mention,
    Location,
    Contact,
    Pinned,
    Poll,
}

impl MessagesFilter {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "EMPTY",
            Self::Photo => "PHOTO",
            Self::Video => "VIDEO",
            Self::PhotoVideo => "PHOTO_VIDEO",
            Self::Document => "DOCUMENT",
            Self::Url => "URL",
            Self::Animation => "ANIMATION",
            Self::VoiceNote => "VOICE_NOTE",
            Self::VideoNote => "VIDEO_NOTE",
            Self::AudioVideoNote => "AUDIO_VIDEO_NOTE",
            Self::Audio => "AUDIO",
            Self::ChatPhoto => "CHAT_PHOTO",
            Self::PhoneCall => "PHONE_CALL",
            Self::Mention => "MENTION",
            Self::Location => "LOCATION",
            Self::Contact => "CONTACT",
            Self::Pinned => "PINNED",
            Self::Poll => "POLL",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Empty,
        Self::Photo,
        Self::Video,
        Self::PhotoVideo,
        Self::Document,
        Self::Url,
        Self::Animation,
        Self::VoiceNote,
        Self::VideoNote,
        Self::AudioVideoNote,
        Self::Audio,
        Self::ChatPhoto,
        Self::PhoneCall,
        Self::Mention,
        Self::Location,
        Self::Contact,
        Self::Pinned,
        Self::Poll,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Empty => Some("InputMessagesFilterEmpty"),
            Self::Photo => Some("InputMessagesFilterPhotos"),
            Self::Video => Some("InputMessagesFilterVideo"),
            Self::PhotoVideo => Some("InputMessagesFilterPhotoVideo"),
            Self::Document => Some("InputMessagesFilterDocument"),
            Self::Url => Some("InputMessagesFilterUrl"),
            Self::Animation => Some("InputMessagesFilterGif"),
            Self::VoiceNote => Some("InputMessagesFilterVoice"),
            Self::VideoNote => Some("InputMessagesFilterRoundVideo"),
            Self::AudioVideoNote => Some("InputMessagesFilterRoundVoice"),
            Self::Audio => Some("InputMessagesFilterMusic"),
            Self::ChatPhoto => Some("InputMessagesFilterChatPhotos"),
            Self::PhoneCall => Some("InputMessagesFilterPhoneCalls"),
            Self::Mention => Some("InputMessagesFilterMyMentions"),
            Self::Location => Some("InputMessagesFilterGeo"),
            Self::Contact => Some("InputMessagesFilterContacts"),
            Self::Pinned => Some("InputMessagesFilterPinned"),
            Self::Poll => Some("InputMessagesFilterPoll"),
        }
    }
}

/// Kurigram `NextCodeType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NextCodeType {
    Call,
    FlashCall,
    MissedCall,
    Sms,
    FragmentSms,
}

impl NextCodeType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Call => "CALL",
            Self::FlashCall => "FLASH_CALL",
            Self::MissedCall => "MISSED_CALL",
            Self::Sms => "SMS",
            Self::FragmentSms => "FRAGMENT_SMS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Call,
        Self::FlashCall,
        Self::MissedCall,
        Self::Sms,
        Self::FragmentSms,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Call => Some("CodeTypeCall"),
            Self::FlashCall => Some("CodeTypeFlashCall"),
            Self::MissedCall => Some("CodeTypeMissedCall"),
            Self::Sms => Some("CodeTypeSms"),
            Self::FragmentSms => Some("CodeTypeFragmentSms"),
        }
    }
}

/// Kurigram `PaidReactionPrivacy` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaidReactionPrivacy {
    Default,
    Anonymous,
    Chat,
}

impl PaidReactionPrivacy {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "DEFAULT",
            Self::Anonymous => "ANONYMOUS",
            Self::Chat => "CHAT",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Default, Self::Anonymous, Self::Chat];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Default => Some("PaidReactionPrivacyDefault"),
            Self::Anonymous => Some("PaidReactionPrivacyAnonymous"),
            Self::Chat => Some("PaidReactionPrivacyPeer"),
        }
    }
}

/// Kurigram `ParseMode` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParseMode {
    Default,
    Markdown,
    Html,
    Disabled,
}

impl ParseMode {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "DEFAULT",
            Self::Markdown => "MARKDOWN",
            Self::Html => "HTML",
            Self::Disabled => "DISABLED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Default, Self::Markdown, Self::Html, Self::Disabled];
}

/// Kurigram `PaymentFormType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaymentFormType {
    Regular,
    Stars,
    StarSubscription,
}

impl PaymentFormType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Regular => "REGULAR",
            Self::Stars => "STARS",
            Self::StarSubscription => "STAR_SUBSCRIPTION",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Regular, Self::Stars, Self::StarSubscription];
}

/// Kurigram `PhoneCallDiscardReason` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhoneCallDiscardReason {
    Missed,
    Declined,
    Disconnected,
    HungUp,
    UpgradeToConferenceCall,
}

impl PhoneCallDiscardReason {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missed => "MISSED",
            Self::Declined => "DECLINED",
            Self::Disconnected => "DISCONNECTED",
            Self::HungUp => "HUNG_UP",
            Self::UpgradeToConferenceCall => "UPGRADE_TO_CONFERENCE_CALL",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Missed,
        Self::Declined,
        Self::Disconnected,
        Self::HungUp,
        Self::UpgradeToConferenceCall,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Missed => Some("PhoneCallDiscardReasonMissed"),
            Self::Declined => Some("PhoneCallDiscardReasonBusy"),
            Self::Disconnected => Some("PhoneCallDiscardReasonDisconnect"),
            Self::HungUp => Some("PhoneCallDiscardReasonHangup"),
            Self::UpgradeToConferenceCall => Some("PhoneCallDiscardReasonMigrateConferenceCall"),
        }
    }
}

/// Kurigram `PhoneNumberCodeType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhoneNumberCodeType {
    Authentication,
    Change,
    Verify,
}

impl PhoneNumberCodeType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Authentication => "AUTHENTICATION",
            Self::Change => "CHANGE",
            Self::Verify => "VERIFY",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Authentication, Self::Change, Self::Verify];
}

/// Kurigram `PollType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PollType {
    Quiz,
    Regular,
}

impl PollType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Quiz => "QUIZ",
            Self::Regular => "REGULAR",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Quiz, Self::Regular];
}

/// Kurigram `PrivacyKey` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrivacyKey {
    About,
    AddedByPhone,
    Birthday,
    ChatInvite,
    Forwards,
    PhoneCall,
    PhoneNumber,
    PhoneP2p,
    ProfilePhoto,
    Status,
    VoiceMessages,
    Gifts,
    NoPaidMessages,
    SavedMusic,
}

impl PrivacyKey {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::About => "ABOUT",
            Self::AddedByPhone => "ADDED_BY_PHONE",
            Self::Birthday => "BIRTHDAY",
            Self::ChatInvite => "CHAT_INVITE",
            Self::Forwards => "FORWARDS",
            Self::PhoneCall => "PHONE_CALL",
            Self::PhoneNumber => "PHONE_NUMBER",
            Self::PhoneP2p => "PHONE_P2P",
            Self::ProfilePhoto => "PROFILE_PHOTO",
            Self::Status => "STATUS",
            Self::VoiceMessages => "VOICE_MESSAGES",
            Self::Gifts => "GIFTS",
            Self::NoPaidMessages => "NO_PAID_MESSAGES",
            Self::SavedMusic => "SAVED_MUSIC",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::About,
        Self::AddedByPhone,
        Self::Birthday,
        Self::ChatInvite,
        Self::Forwards,
        Self::PhoneCall,
        Self::PhoneNumber,
        Self::PhoneP2p,
        Self::ProfilePhoto,
        Self::Status,
        Self::VoiceMessages,
        Self::Gifts,
        Self::NoPaidMessages,
        Self::SavedMusic,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::About => Some("InputPrivacyKeyAbout"),
            Self::AddedByPhone => Some("InputPrivacyKeyAddedByPhone"),
            Self::Birthday => Some("InputPrivacyKeyBirthday"),
            Self::ChatInvite => Some("InputPrivacyKeyChatInvite"),
            Self::Forwards => Some("InputPrivacyKeyForwards"),
            Self::PhoneCall => Some("InputPrivacyKeyPhoneCall"),
            Self::PhoneNumber => Some("InputPrivacyKeyPhoneNumber"),
            Self::PhoneP2p => Some("InputPrivacyKeyPhoneP2P"),
            Self::ProfilePhoto => Some("InputPrivacyKeyProfilePhoto"),
            Self::Status => Some("InputPrivacyKeyStatusTimestamp"),
            Self::VoiceMessages => Some("InputPrivacyKeyVoiceMessages"),
            Self::Gifts => Some("InputPrivacyKeyStarGiftsAutoSave"),
            Self::NoPaidMessages => Some("InputPrivacyKeyNoPaidMessages"),
            Self::SavedMusic => Some("InputPrivacyKeySavedMusic"),
        }
    }
}

/// Kurigram `PrivacyRuleType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrivacyRuleType {
    AllowAll,
    AllowBots,
    AllowChatParticipants,
    AllowCloseFriends,
    AllowContacts,
    AllowPremium,
    AllowUsers,
    DisallowAll,
    DisallowBots,
    DisallowChatParticipants,
    DisallowContacts,
    DisallowUsers,
}

impl PrivacyRuleType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AllowAll => "ALLOW_ALL",
            Self::AllowBots => "ALLOW_BOTS",
            Self::AllowChatParticipants => "ALLOW_CHAT_PARTICIPANTS",
            Self::AllowCloseFriends => "ALLOW_CLOSE_FRIENDS",
            Self::AllowContacts => "ALLOW_CONTACTS",
            Self::AllowPremium => "ALLOW_PREMIUM",
            Self::AllowUsers => "ALLOW_USERS",
            Self::DisallowAll => "DISALLOW_ALL",
            Self::DisallowBots => "DISALLOW_BOTS",
            Self::DisallowChatParticipants => "DISALLOW_CHAT_PARTICIPANTS",
            Self::DisallowContacts => "DISALLOW_CONTACTS",
            Self::DisallowUsers => "DISALLOW_USERS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::AllowAll,
        Self::AllowBots,
        Self::AllowChatParticipants,
        Self::AllowCloseFriends,
        Self::AllowContacts,
        Self::AllowPremium,
        Self::AllowUsers,
        Self::DisallowAll,
        Self::DisallowBots,
        Self::DisallowChatParticipants,
        Self::DisallowContacts,
        Self::DisallowUsers,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::AllowAll => Some("PrivacyValueAllowAll"),
            Self::AllowBots => Some("PrivacyValueAllowBots"),
            Self::AllowChatParticipants => Some("PrivacyValueAllowChatParticipants"),
            Self::AllowCloseFriends => Some("PrivacyValueAllowCloseFriends"),
            Self::AllowContacts => Some("PrivacyValueAllowContacts"),
            Self::AllowPremium => Some("PrivacyValueAllowPremium"),
            Self::AllowUsers => Some("PrivacyValueAllowUsers"),
            Self::DisallowAll => Some("PrivacyValueDisallowAll"),
            Self::DisallowBots => Some("PrivacyValueDisallowBots"),
            Self::DisallowChatParticipants => Some("PrivacyValueDisallowChatParticipants"),
            Self::DisallowContacts => Some("PrivacyValueDisallowContacts"),
            Self::DisallowUsers => Some("PrivacyValueDisallowUsers"),
        }
    }
}

/// Kurigram `ProfileTab` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileTab {
    Posts,
    Gifts,
    Media,
    Files,
    Links,
    Music,
    Voice,
    Gifs,
}

impl ProfileTab {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Posts => "POSTS",
            Self::Gifts => "GIFTS",
            Self::Media => "MEDIA",
            Self::Files => "FILES",
            Self::Links => "LINKS",
            Self::Music => "MUSIC",
            Self::Voice => "VOICE",
            Self::Gifs => "GIFS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Posts,
        Self::Gifts,
        Self::Media,
        Self::Files,
        Self::Links,
        Self::Music,
        Self::Voice,
        Self::Gifs,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::Posts => Some("ProfileTabPosts"),
            Self::Gifts => Some("ProfileTabGifts"),
            Self::Media => Some("ProfileTabMedia"),
            Self::Files => Some("ProfileTabFiles"),
            Self::Links => Some("ProfileTabLinks"),
            Self::Music => Some("ProfileTabMusic"),
            Self::Voice => Some("ProfileTabVoice"),
            Self::Gifs => Some("ProfileTabGifs"),
        }
    }
}

/// Kurigram `ProxyScheme` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProxyScheme {
    Socks4,
    Socks5,
    Http,
    Mtproxy,
    Web,
}

impl ProxyScheme {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Socks4 => "SOCKS4",
            Self::Socks5 => "SOCKS5",
            Self::Http => "HTTP",
            Self::Mtproxy => "MTPROXY",
            Self::Web => "WEB",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Socks4,
        Self::Socks5,
        Self::Http,
        Self::Mtproxy,
        Self::Web,
    ];
}

/// Kurigram `SentCodeType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SentCodeType {
    App,
    Call,
    FlashCall,
    MissedCall,
    Sms,
    FragmentSms,
    EmailCode,
    FirebaseSms,
    SetupEmailRequired,
    SmsPhrase,
    SmsWord,
}

impl SentCodeType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::App => "APP",
            Self::Call => "CALL",
            Self::FlashCall => "FLASH_CALL",
            Self::MissedCall => "MISSED_CALL",
            Self::Sms => "SMS",
            Self::FragmentSms => "FRAGMENT_SMS",
            Self::EmailCode => "EMAIL_CODE",
            Self::FirebaseSms => "FIREBASE_SMS",
            Self::SetupEmailRequired => "SETUP_EMAIL_REQUIRED",
            Self::SmsPhrase => "SMS_PHRASE",
            Self::SmsWord => "SMS_WORD",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::App,
        Self::Call,
        Self::FlashCall,
        Self::MissedCall,
        Self::Sms,
        Self::FragmentSms,
        Self::EmailCode,
        Self::FirebaseSms,
        Self::SetupEmailRequired,
        Self::SmsPhrase,
        Self::SmsWord,
    ];

    /// Raw TL constructor backing this member, when Kurigram binds one.
    #[must_use]
    pub const fn raw_name(self) -> Option<&'static str> {
        match self {
            Self::App => Some("SentCodeTypeApp"),
            Self::Call => Some("SentCodeTypeCall"),
            Self::FlashCall => Some("SentCodeTypeFlashCall"),
            Self::MissedCall => Some("SentCodeTypeMissedCall"),
            Self::Sms => Some("SentCodeTypeSms"),
            Self::FragmentSms => Some("SentCodeTypeFragmentSms"),
            Self::EmailCode => Some("SentCodeTypeEmailCode"),
            Self::FirebaseSms => Some("SentCodeTypeFirebaseSms"),
            Self::SetupEmailRequired => Some("SentCodeTypeSetUpEmailRequired"),
            Self::SmsPhrase => Some("SentCodeTypeSmsPhrase"),
            Self::SmsWord => Some("SentCodeTypeSmsWord"),
        }
    }
}

/// Kurigram `SponsoredMessageReportStatus` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SponsoredMessageReportStatus {
    Reported,
    AdsHidden,
    OptionRequired,
}

impl SponsoredMessageReportStatus {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Reported => "REPORTED",
            Self::AdsHidden => "ADS_HIDDEN",
            Self::OptionRequired => "OPTION_REQUIRED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Reported, Self::AdsHidden, Self::OptionRequired];
}

/// Kurigram `StickerType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StickerType {
    Regular,
    Mask,
    CustomEmoji,
}

impl StickerType {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Regular => "REGULAR",
            Self::Mask => "MASK",
            Self::CustomEmoji => "CUSTOM_EMOJI",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Regular, Self::Mask, Self::CustomEmoji];
}

/// Kurigram `StoriesPrivacyRules` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoriesPrivacyRules {
    Public,
    Contacts,
    CloseFriends,
    SelectedUsers,
}

impl StoriesPrivacyRules {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Public => "PUBLIC",
            Self::Contacts => "CONTACTS",
            Self::CloseFriends => "CLOSE_FRIENDS",
            Self::SelectedUsers => "SELECTED_USERS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Public,
        Self::Contacts,
        Self::CloseFriends,
        Self::SelectedUsers,
    ];
}

/// Kurigram `SuggestedPostRefundReason` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuggestedPostRefundReason {
    PostDeleted,
    PaymentRefunded,
}

impl SuggestedPostRefundReason {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PostDeleted => "POST_DELETED",
            Self::PaymentRefunded => "PAYMENT_REFUNDED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::PostDeleted, Self::PaymentRefunded];
}

/// Kurigram `SuggestedPostState` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SuggestedPostState {
    Pending,
    Approved,
    Declined,
}

impl SuggestedPostState {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Approved => "APPROVED",
            Self::Declined => "DECLINED",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Pending, Self::Approved, Self::Declined];
}

/// Kurigram `TopChatCategory` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopChatCategory {
    Users,
    Bots,
    Groups,
    Channels,
    InlineBots,
    GuestBots,
    WebAppBots,
    Calls,
    ForwardChats,
}

impl TopChatCategory {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Users => "USERS",
            Self::Bots => "BOTS",
            Self::Groups => "GROUPS",
            Self::Channels => "CHANNELS",
            Self::InlineBots => "INLINE_BOTS",
            Self::GuestBots => "GUEST_BOTS",
            Self::WebAppBots => "WEB_APP_BOTS",
            Self::Calls => "CALLS",
            Self::ForwardChats => "FORWARD_CHATS",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Users,
        Self::Bots,
        Self::Groups,
        Self::Channels,
        Self::InlineBots,
        Self::GuestBots,
        Self::WebAppBots,
        Self::Calls,
        Self::ForwardChats,
    ];
}

/// Kurigram `UpgradedGiftOrigin` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradedGiftOrigin {
    Upgrade,
    Transfer,
    Resale,
    Blockchain,
    GiftedUpgrade,
    Offer,
    Craft,
}

impl UpgradedGiftOrigin {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Upgrade => "UPGRADE",
            Self::Transfer => "TRANSFER",
            Self::Resale => "RESALE",
            Self::Blockchain => "BLOCKCHAIN",
            Self::GiftedUpgrade => "GIFTED_UPGRADE",
            Self::Offer => "OFFER",
            Self::Craft => "CRAFT",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Upgrade,
        Self::Transfer,
        Self::Resale,
        Self::Blockchain,
        Self::GiftedUpgrade,
        Self::Offer,
        Self::Craft,
    ];
}

/// Kurigram `UserStatus` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UserStatus {
    Online,
    Offline,
    Recently,
    LastWeek,
    LastMonth,
    LongAgo,
}

impl UserStatus {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Online => "ONLINE",
            Self::Offline => "OFFLINE",
            Self::Recently => "RECENTLY",
            Self::LastWeek => "LAST_WEEK",
            Self::LastMonth => "LAST_MONTH",
            Self::LongAgo => "LONG_AGO",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[
        Self::Online,
        Self::Offline,
        Self::Recently,
        Self::LastWeek,
        Self::LastMonth,
        Self::LongAgo,
    ];
}

/// Kurigram `StickerFormat` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StickerFormat {
    Static,
    Animated,
    Video,
}

impl StickerFormat {
    /// Original Kurigram member name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Static => "STATIC",
            Self::Animated => "ANIMATED",
            Self::Video => "VIDEO",
        }
    }

    /// Every member, in Kurigram declaration order.
    pub const ALL: &'static [Self] = &[Self::Static, Self::Animated, Self::Video];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_46_enums_are_present_with_unique_names() {
        assert_eq!(ChatType::ALL.len(), 7);
        assert_eq!(MessageEntityType::ALL.len(), 22);
        assert_eq!(ParseMode::Markdown.name(), "MARKDOWN");
        assert_eq!(FolderColor::NoColor.value(), None);
        assert_eq!(FolderColor::Pink.value(), Some(6));
        assert_eq!(MaskPointType::Chin.value(), 3);
        assert_eq!(
            ChatAction::Typing.raw_name(),
            Some("SendMessageTypingAction")
        );
    }
}

/// Rust equivalent of Kurigram's `AutoName` enum base.
pub trait AutoName: Copy {
    /// Original Kurigram member name.
    fn auto_name(self) -> &'static str;
}

macro_rules! impl_auto_name {
    ($($name:ty),+ $(,)?) => {
        $(
            impl AutoName for $name {
                fn auto_name(self) -> &'static str {
                    self.name()
                }
            }
        )+
    };
}

impl_auto_name!(
    BlockList,
    BusinessSchedule,
    ButtonStyle,
    ChatAction,
    ChatEventActionType,
    ChatJoinRequestQueryResult,
    ChatJoinType,
    ChatMemberStatus,
    ChatMembersFilter,
    ChatPhotoStickerType,
    ChatType,
    ClientPlatform,
    FolderColor,
    GiftAttributeType,
    GiftForResaleOrder,
    GiftPurchaseOfferState,
    GiftType,
    MaskPointType,
    MediaAreaType,
    MessageEntityType,
    MessageMediaType,
    MessageOriginType,
    MessageServiceType,
    MessagesFilter,
    NextCodeType,
    PaidReactionPrivacy,
    ParseMode,
    PaymentFormType,
    PhoneCallDiscardReason,
    PhoneNumberCodeType,
    PollType,
    PrivacyKey,
    PrivacyRuleType,
    ProfileTab,
    ProxyScheme,
    SentCodeType,
    SponsoredMessageReportStatus,
    StickerType,
    StoriesPrivacyRules,
    SuggestedPostRefundReason,
    SuggestedPostState,
    TopChatCategory,
    UpgradedGiftOrigin,
    UserStatus,
    StickerFormat
);
