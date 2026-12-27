//! Business and account types, Kurigram's business/account family
//! (batch 21): the `Business*` types, `Birthday`, `BotVerification`,
//! `GlobalPrivacySettings`, `PrivacyRule`, `UserRating`, the
//! `EmojiType` family, and `ChatSettings`.
//!
//! Kurigram resolves `User`/`Chat` objects from the users/chats maps
//! inside several parsers. That is client-layer work: peers stay
//! explicit `*_id` fields here, never invented. Dates are Unix
//! timestamps; a zero or absent timestamp stays absent, matching
//! Kurigram's `timestamp_to_datetime`. Whole raw constructors are
//! preserved wherever Kurigram keeps them, and fields Kurigram does
//! not name stay reachable through that raw instead of being dropped.
//!
//! One declared deviation: Kurigram's `GlobalPrivacySettings._parse`
//! copies the raw `hide_read_marks` flag into `show_read_date` and
//! `new_noncontact_peers_require_premium` into
//! `allow_new_chats_from_unknown_users` without inverting them, so
//! both fields read opposite to their names and its `write` writes
//! the inverted meaning back. Here both are inverted on parse and
//! on write, so the typed fields mean what they say and the raw
//! roundtrip stays exact.

use crate::enums::{BusinessSchedule, PrivacyRuleType};
use crate::types::content::FormattedText;
use crate::types::media::Sticker;
use crate::types::sticker_gift::AcceptedGiftTypes;
use mgngram_tl::generated::types::{
    Birthday as RawBirthday, BotBusinessConnection as RawBotBusinessConnection,
    BotVerification as RawBotVerification, BusinessAwayMessage as RawBusinessAwayMessage,
    BusinessAwayMessageSchedule as RawBusinessAwayMessageSchedule,
    BusinessBotRights as RawBusinessBotRights,
    BusinessGreetingMessage as RawBusinessGreetingMessage, BusinessIntro as RawBusinessIntro,
    BusinessRecipients as RawBusinessRecipients, BusinessWeeklyOpen as RawBusinessWeeklyOpen,
    BusinessWorkHours as RawBusinessWorkHours, GlobalPrivacySettings as RawGlobalPrivacySettings,
    PeerSettings as RawPeerSettings, PrivacyRule as RawPrivacyRule, Reaction as RawReaction,
    StarsRating as RawStarsRating,
};

fn ts(value: Option<i32>) -> Option<i32> {
    value.filter(|v| *v != 0)
}

/// Kurigram's `BusinessBotRights`: what a connected business bot may
/// do. Every flag is `Some` after parsing, exactly as Kurigram sets
/// each field from the raw flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BusinessBotRights {
    pub can_reply: Option<bool>,
    pub can_read_messages: Option<bool>,
    pub can_delete_sent_messages: Option<bool>,
    pub can_delete_all_messages: Option<bool>,
    pub can_edit_name: Option<bool>,
    pub can_edit_bio: Option<bool>,
    pub can_edit_profile_photo: Option<bool>,
    pub can_edit_username: Option<bool>,
    pub can_view_gifts: Option<bool>,
    pub can_sell_gifts: Option<bool>,
    pub can_change_gift_settings: Option<bool>,
    pub can_transfer_and_upgrade_gifts: Option<bool>,
    pub can_transfer_stars: Option<bool>,
    pub can_manage_stories: Option<bool>,
}

impl BusinessBotRights {
    #[must_use]
    pub fn from_raw(raw: &RawBusinessBotRights) -> Self {
        let RawBusinessBotRights::BusinessBotRights {
            reply,
            read_messages,
            delete_sent_messages,
            delete_received_messages,
            edit_name,
            edit_bio,
            edit_profile_photo,
            edit_username,
            view_gifts,
            sell_gifts,
            change_gift_settings,
            transfer_and_upgrade_gifts,
            transfer_stars,
            manage_stories,
        } = raw;
        Self {
            can_reply: Some(*reply),
            can_read_messages: Some(*read_messages),
            can_delete_sent_messages: Some(*delete_sent_messages),
            can_delete_all_messages: Some(*delete_received_messages),
            can_edit_name: Some(*edit_name),
            can_edit_bio: Some(*edit_bio),
            can_edit_profile_photo: Some(*edit_profile_photo),
            can_edit_username: Some(*edit_username),
            can_view_gifts: Some(*view_gifts),
            can_sell_gifts: Some(*sell_gifts),
            can_change_gift_settings: Some(*change_gift_settings),
            can_transfer_and_upgrade_gifts: Some(*transfer_and_upgrade_gifts),
            can_transfer_stars: Some(*transfer_stars),
            can_manage_stories: Some(*manage_stories),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBusinessBotRights {
        RawBusinessBotRights::BusinessBotRights {
            reply: self.can_reply.unwrap_or(false),
            read_messages: self.can_read_messages.unwrap_or(false),
            delete_sent_messages: self.can_delete_sent_messages.unwrap_or(false),
            delete_received_messages: self.can_delete_all_messages.unwrap_or(false),
            edit_name: self.can_edit_name.unwrap_or(false),
            edit_bio: self.can_edit_bio.unwrap_or(false),
            edit_profile_photo: self.can_edit_profile_photo.unwrap_or(false),
            edit_username: self.can_edit_username.unwrap_or(false),
            view_gifts: self.can_view_gifts.unwrap_or(false),
            sell_gifts: self.can_sell_gifts.unwrap_or(false),
            change_gift_settings: self.can_change_gift_settings.unwrap_or(false),
            transfer_and_upgrade_gifts: self.can_transfer_and_upgrade_gifts.unwrap_or(false),
            transfer_stars: self.can_transfer_stars.unwrap_or(false),
            manage_stories: self.can_manage_stories.unwrap_or(false),
        }
    }
}

/// Kurigram's `BusinessConnection`. The business account user stays
/// an explicit `user_id` until the client layer resolves it.
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessConnection {
    pub id: String,
    pub user_id: i64,
    pub dc_id: i32,
    pub date: Option<i32>,
    pub is_enabled: Option<bool>,
    pub rights: Option<BusinessBotRights>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawBotBusinessConnection>>,
}

impl BusinessConnection {
    #[must_use]
    pub fn from_raw(raw: RawBotBusinessConnection) -> Self {
        let RawBotBusinessConnection::BotBusinessConnection {
            disabled,
            connection_id,
            user_id,
            dc_id,
            date,
            rights,
        } = &raw;
        Self {
            id: connection_id.clone(),
            user_id: *user_id,
            dc_id: *dc_id,
            date: ts(Some(*date)),
            is_enabled: Some(!disabled),
            rights: rights.as_deref().map(BusinessBotRights::from_raw),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBotBusinessConnection {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawBotBusinessConnection::BotBusinessConnection {
            disabled: !self.is_enabled.unwrap_or(true),
            connection_id: self.id.clone(),
            user_id: self.user_id,
            dc_id: self.dc_id,
            date: self.date.unwrap_or(0),
            rights: self.rights.map(|rights| Box::new(rights.to_raw())),
        }
    }
}

/// Kurigram's `BusinessIntro`. A sticker document that is not a
/// sticker (for example `DocumentEmpty`) leaves `sticker` absent and
/// stays whole in `raw`, as Kurigram's `isinstance` check does.
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessIntro {
    pub title: Option<String>,
    pub text: Option<String>,
    pub sticker: Option<Sticker>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawBusinessIntro>>,
}

impl BusinessIntro {
    #[must_use]
    pub fn from_raw(raw: RawBusinessIntro) -> Self {
        let RawBusinessIntro::BusinessIntro {
            title,
            description,
            sticker,
        } = &raw;
        Self {
            title: Some(title.clone()),
            text: Some(description.clone()),
            sticker: sticker.as_deref().cloned().and_then(Sticker::from_raw),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBusinessIntro {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawBusinessIntro::BusinessIntro {
            title: self.title.clone().unwrap_or_default(),
            description: self.text.clone().unwrap_or_default(),
            sticker: self
                .sticker
                .as_ref()
                .and_then(Sticker::to_raw)
                .map(Box::new),
        }
    }
}

/// Kurigram's `BusinessRecipients`. Recipient users stay explicit
/// ids until the client layer resolves them; an empty raw user list
/// stays absent in `users` and whole in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessRecipients {
    pub existing_chats: Option<bool>,
    pub new_chats: Option<bool>,
    pub contacts: Option<bool>,
    pub non_contacts: Option<bool>,
    pub exclude_selected: Option<bool>,
    pub users: Option<Vec<i64>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawBusinessRecipients>>,
}

impl BusinessRecipients {
    #[must_use]
    pub fn from_raw(raw: RawBusinessRecipients) -> Self {
        let RawBusinessRecipients::BusinessRecipients {
            existing_chats,
            new_chats,
            contacts,
            non_contacts,
            exclude_selected,
            users,
        } = &raw;
        Self {
            existing_chats: Some(*existing_chats),
            new_chats: Some(*new_chats),
            contacts: Some(*contacts),
            non_contacts: Some(*non_contacts),
            exclude_selected: Some(*exclude_selected),
            users: users.as_ref().filter(|users| !users.is_empty()).cloned(),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBusinessRecipients {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawBusinessRecipients::BusinessRecipients {
            existing_chats: self.existing_chats.unwrap_or(false),
            new_chats: self.new_chats.unwrap_or(false),
            contacts: self.contacts.unwrap_or(false),
            non_contacts: self.non_contacts.unwrap_or(false),
            exclude_selected: self.exclude_selected.unwrap_or(false),
            users: self.users.clone(),
        }
    }
}

/// Kurigram's `BusinessWeeklyOpen`: one open interval in minutes
/// from the start of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusinessWeeklyOpen {
    pub start_minute: i32,
    pub end_minute: i32,
}

impl BusinessWeeklyOpen {
    #[must_use]
    pub fn from_raw(raw: &RawBusinessWeeklyOpen) -> Self {
        let RawBusinessWeeklyOpen::BusinessWeeklyOpen {
            start_minute,
            end_minute,
        } = raw;
        Self {
            start_minute: *start_minute,
            end_minute: *end_minute,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBusinessWeeklyOpen {
        RawBusinessWeeklyOpen::BusinessWeeklyOpen {
            start_minute: self.start_minute,
            end_minute: self.end_minute,
        }
    }
}

/// Kurigram's `BusinessWorkingHours`.
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessWorkingHours {
    pub timezone: String,
    pub is_open_now: Option<bool>,
    pub working_hours: Vec<BusinessWeeklyOpen>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawBusinessWorkHours>>,
}

impl BusinessWorkingHours {
    #[must_use]
    pub fn from_raw(raw: RawBusinessWorkHours) -> Self {
        let RawBusinessWorkHours::BusinessWorkHours {
            open_now,
            timezone_id,
            weekly_open,
        } = &raw;
        Self {
            timezone: timezone_id.clone(),
            is_open_now: Some(*open_now),
            working_hours: weekly_open
                .iter()
                .map(|open| BusinessWeeklyOpen::from_raw(open))
                .collect(),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBusinessWorkHours {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawBusinessWorkHours::BusinessWorkHours {
            open_now: self.is_open_now.unwrap_or(false),
            timezone_id: self.timezone.clone(),
            weekly_open: self
                .working_hours
                .iter()
                .map(|open| Box::new(open.to_raw()))
                .collect(),
        }
    }
}

/// Whole raw constructor behind a [`BusinessMessage`], greeting or
/// away, preserved as received.
#[derive(Debug, Clone, PartialEq)]
pub enum BusinessMessageRaw {
    Greeting(Box<RawBusinessGreetingMessage>),
    Away(Box<RawBusinessAwayMessage>),
}

/// Kurigram's `BusinessMessage`: a greeting or away message.
/// `no_activity_days` belongs to the greeting constructor,
/// `offline_only`/`schedule`/dates to the away one; the other side
/// stays absent, exactly as Kurigram's `getattr` defaults do.
#[derive(Debug, Clone, PartialEq)]
pub struct BusinessMessage {
    pub shortcut_id: i32,
    pub is_greeting: Option<bool>,
    pub is_away: Option<bool>,
    pub no_activity_days: Option<i32>,
    pub offline_only: Option<bool>,
    pub recipients: Option<BusinessRecipients>,
    pub schedule: Option<BusinessSchedule>,
    pub start_date: Option<i32>,
    pub end_date: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<BusinessMessageRaw>,
}

impl BusinessMessage {
    #[must_use]
    pub fn from_greeting_raw(raw: RawBusinessGreetingMessage) -> Self {
        let RawBusinessGreetingMessage::BusinessGreetingMessage {
            shortcut_id,
            recipients,
            no_activity_days,
        } = &raw;
        Self {
            shortcut_id: *shortcut_id,
            is_greeting: Some(true),
            is_away: Some(false),
            no_activity_days: Some(*no_activity_days),
            offline_only: None,
            recipients: Some(BusinessRecipients::from_raw((**recipients).clone())),
            schedule: None,
            start_date: None,
            end_date: None,
            raw: Some(BusinessMessageRaw::Greeting(Box::new(raw))),
        }
    }

    #[must_use]
    pub fn from_away_raw(raw: RawBusinessAwayMessage) -> Self {
        let RawBusinessAwayMessage::BusinessAwayMessage {
            offline_only,
            shortcut_id,
            schedule,
            recipients,
        } = &raw;
        let (schedule, start_date, end_date) = match &**schedule {
            RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleAlways => {
                (BusinessSchedule::Always, None, None)
            }
            RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleOutsideWorkHours => {
                (BusinessSchedule::OutsideWorkHours, None, None)
            }
            RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleCustom {
                start_date,
                end_date,
            } => (
                BusinessSchedule::Custom,
                ts(Some(*start_date)),
                ts(Some(*end_date)),
            ),
        };
        Self {
            shortcut_id: *shortcut_id,
            is_greeting: Some(false),
            is_away: Some(true),
            no_activity_days: None,
            offline_only: Some(*offline_only),
            recipients: Some(BusinessRecipients::from_raw((**recipients).clone())),
            schedule: Some(schedule),
            start_date,
            end_date,
            raw: Some(BusinessMessageRaw::Away(Box::new(raw))),
        }
    }

    /// Rebuild the greeting constructor.
    ///
    /// # Errors
    /// Returns a named error when this message is an away message,
    /// or when `recipients` is absent and cannot be invented.
    pub fn to_greeting_raw(&self) -> Result<RawBusinessGreetingMessage, String> {
        if let Some(BusinessMessageRaw::Greeting(raw)) = &self.raw {
            return Ok((**raw).clone());
        }
        if self.is_away == Some(true) {
            return Err("BusinessMessage is an away message, not a greeting message".to_owned());
        }
        let recipients = self
            .recipients
            .as_ref()
            .ok_or_else(|| "BusinessMessage recipients are absent".to_owned())?;
        Ok(RawBusinessGreetingMessage::BusinessGreetingMessage {
            shortcut_id: self.shortcut_id,
            recipients: Box::new(recipients.to_raw()),
            no_activity_days: self.no_activity_days.unwrap_or(0),
        })
    }

    /// Rebuild the away constructor.
    ///
    /// # Errors
    /// Returns a named error when this message is a greeting
    /// message, when `recipients` is absent, or when a custom
    /// schedule lacks its dates.
    pub fn to_away_raw(&self) -> Result<RawBusinessAwayMessage, String> {
        if let Some(BusinessMessageRaw::Away(raw)) = &self.raw {
            return Ok((**raw).clone());
        }
        if self.is_greeting == Some(true) {
            return Err("BusinessMessage is a greeting message, not an away message".to_owned());
        }
        let recipients = self
            .recipients
            .as_ref()
            .ok_or_else(|| "BusinessMessage recipients are absent".to_owned())?;
        let schedule = match self.schedule {
            Some(BusinessSchedule::Always) | None => {
                RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleAlways
            }
            Some(BusinessSchedule::OutsideWorkHours) => {
                RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleOutsideWorkHours
            }
            Some(BusinessSchedule::Custom) => {
                let (Some(start_date), Some(end_date)) = (self.start_date, self.end_date) else {
                    return Err("BusinessMessage custom schedule dates are absent".to_owned());
                };
                RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleCustom {
                    start_date,
                    end_date,
                }
            }
        };
        Ok(RawBusinessAwayMessage::BusinessAwayMessage {
            offline_only: self.offline_only.unwrap_or(false),
            shortcut_id: self.shortcut_id,
            schedule: Box::new(schedule),
            recipients: Box::new(recipients.to_raw()),
        })
    }
}

/// Kurigram's `Birthday`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Birthday {
    pub day: i32,
    pub month: i32,
    pub year: Option<i32>,
}

impl Birthday {
    #[must_use]
    pub fn from_raw(raw: &RawBirthday) -> Self {
        let RawBirthday::Birthday { day, month, year } = raw;
        Self {
            day: *day,
            month: *month,
            year: *year,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBirthday {
        RawBirthday::Birthday {
            day: self.day,
            month: self.month,
            year: self.year,
        }
    }
}

/// Kurigram's `BotVerification`. The verifying bot stays an
/// explicit `bot_id` until the client layer resolves it, and
/// `custom_emoji_id` is the raw icon id as a string, as Kurigram
/// stringifies it.
#[derive(Debug, Clone, PartialEq)]
pub struct BotVerification {
    pub bot_id: i64,
    pub custom_emoji_id: String,
    pub description: Option<FormattedText>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawBotVerification>>,
}

impl BotVerification {
    #[must_use]
    pub fn from_raw(raw: RawBotVerification) -> Self {
        let RawBotVerification::BotVerification {
            bot_id,
            icon,
            description,
        } = &raw;
        Self {
            bot_id: *bot_id,
            custom_emoji_id: icon.to_string(),
            description: Some(FormattedText::from_raw(description)),
            raw: Some(Box::new(raw)),
        }
    }

    /// Rebuild the raw constructor, preserving a received `raw`
    /// whole.
    ///
    /// # Errors
    /// Returns a named error when a hand-built `custom_emoji_id`
    /// is not an integer id, or the description entities cannot be
    /// named in raw TL.
    pub fn to_raw(&self) -> Result<RawBotVerification, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        let icon = self.custom_emoji_id.parse::<i64>().map_err(|_| {
            format!(
                "BotVerification custom_emoji_id is not an integer id: {:?}",
                self.custom_emoji_id
            )
        })?;
        let description = match &self.description {
            Some(description) => description.to_raw()?,
            None => mgngram_tl::generated::types::TextWithEntities::TextWithEntities {
                text: String::new(),
                entities: Vec::new(),
            },
        };
        Ok(RawBotVerification::BotVerification {
            bot_id: self.bot_id,
            icon,
            description: Box::new(description),
        })
    }
}

/// Kurigram's `GlobalPrivacySettings`. See the module docs for the
/// declared inversion of `show_read_date` and
/// `allow_new_chats_from_unknown_users` against Kurigram's parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GlobalPrivacySettings {
    pub archive_and_mute_new_chats: Option<bool>,
    pub keep_unmuted_chats_archived: Option<bool>,
    pub keep_chats_from_folders_archived: Option<bool>,
    pub show_read_date: Option<bool>,
    pub allow_new_chats_from_unknown_users: Option<bool>,
    pub incoming_paid_message_star_count: Option<i64>,
    pub show_gift_button: Option<bool>,
    pub accepted_gift_types: Option<AcceptedGiftTypes>,
}

impl GlobalPrivacySettings {
    #[must_use]
    pub fn from_raw(raw: &RawGlobalPrivacySettings) -> Self {
        let RawGlobalPrivacySettings::GlobalPrivacySettings {
            archive_and_mute_new_noncontact_peers,
            keep_archived_unmuted,
            keep_archived_folders,
            hide_read_marks,
            new_noncontact_peers_require_premium,
            display_gifts_button,
            noncontact_peers_paid_stars,
            disallowed_gifts,
        } = raw;
        Self {
            archive_and_mute_new_chats: Some(*archive_and_mute_new_noncontact_peers),
            keep_unmuted_chats_archived: Some(*keep_archived_unmuted),
            keep_chats_from_folders_archived: Some(*keep_archived_folders),
            show_read_date: Some(!hide_read_marks),
            allow_new_chats_from_unknown_users: Some(!new_noncontact_peers_require_premium),
            incoming_paid_message_star_count: *noncontact_peers_paid_stars,
            show_gift_button: Some(*display_gifts_button),
            accepted_gift_types: disallowed_gifts.as_deref().map(AcceptedGiftTypes::from_raw),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawGlobalPrivacySettings {
        RawGlobalPrivacySettings::GlobalPrivacySettings {
            archive_and_mute_new_noncontact_peers: self.archive_and_mute_new_chats.unwrap_or(false),
            keep_archived_unmuted: self.keep_unmuted_chats_archived.unwrap_or(false),
            keep_archived_folders: self.keep_chats_from_folders_archived.unwrap_or(false),
            hide_read_marks: !self.show_read_date.unwrap_or(true),
            new_noncontact_peers_require_premium: !self
                .allow_new_chats_from_unknown_users
                .unwrap_or(true),
            display_gifts_button: self.show_gift_button.unwrap_or(false),
            noncontact_peers_paid_stars: self.incoming_paid_message_star_count,
            disallowed_gifts: self
                .accepted_gift_types
                .map(|types| Box::new(types.to_raw())),
        }
    }
}

/// Kurigram's `PrivacyRule`. Users and chats stay explicit ids
/// until the client layer resolves them; an empty raw list stays
/// absent in the typed field and whole in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct PrivacyRule {
    pub rule_type: PrivacyRuleType,
    pub users: Option<Vec<i64>>,
    pub chats: Option<Vec<i64>>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPrivacyRule>>,
}

impl PrivacyRule {
    #[must_use]
    pub fn from_raw(raw: RawPrivacyRule) -> Self {
        let (rule_type, users, chats) = match &raw {
            RawPrivacyRule::PrivacyValueAllowContacts => {
                (PrivacyRuleType::AllowContacts, None, None)
            }
            RawPrivacyRule::PrivacyValueAllowAll => (PrivacyRuleType::AllowAll, None, None),
            RawPrivacyRule::PrivacyValueAllowUsers { users } => (
                PrivacyRuleType::AllowUsers,
                (!users.is_empty()).then(|| users.clone()),
                None,
            ),
            RawPrivacyRule::PrivacyValueDisallowContacts => {
                (PrivacyRuleType::DisallowContacts, None, None)
            }
            RawPrivacyRule::PrivacyValueDisallowAll => (PrivacyRuleType::DisallowAll, None, None),
            RawPrivacyRule::PrivacyValueDisallowUsers { users } => (
                PrivacyRuleType::DisallowUsers,
                (!users.is_empty()).then(|| users.clone()),
                None,
            ),
            RawPrivacyRule::PrivacyValueAllowChatParticipants { chats } => (
                PrivacyRuleType::AllowChatParticipants,
                None,
                (!chats.is_empty()).then(|| chats.clone()),
            ),
            RawPrivacyRule::PrivacyValueDisallowChatParticipants { chats } => (
                PrivacyRuleType::DisallowChatParticipants,
                None,
                (!chats.is_empty()).then(|| chats.clone()),
            ),
            RawPrivacyRule::PrivacyValueAllowCloseFriends => {
                (PrivacyRuleType::AllowCloseFriends, None, None)
            }
            RawPrivacyRule::PrivacyValueAllowPremium => (PrivacyRuleType::AllowPremium, None, None),
            RawPrivacyRule::PrivacyValueAllowBots => (PrivacyRuleType::AllowBots, None, None),
            RawPrivacyRule::PrivacyValueDisallowBots => (PrivacyRuleType::DisallowBots, None, None),
        };
        Self {
            rule_type,
            users,
            chats,
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPrivacyRule {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        match self.rule_type {
            PrivacyRuleType::AllowContacts => RawPrivacyRule::PrivacyValueAllowContacts,
            PrivacyRuleType::AllowAll => RawPrivacyRule::PrivacyValueAllowAll,
            PrivacyRuleType::AllowUsers => RawPrivacyRule::PrivacyValueAllowUsers {
                users: self.users.clone().unwrap_or_default(),
            },
            PrivacyRuleType::DisallowContacts => RawPrivacyRule::PrivacyValueDisallowContacts,
            PrivacyRuleType::DisallowAll => RawPrivacyRule::PrivacyValueDisallowAll,
            PrivacyRuleType::DisallowUsers => RawPrivacyRule::PrivacyValueDisallowUsers {
                users: self.users.clone().unwrap_or_default(),
            },
            PrivacyRuleType::AllowChatParticipants => {
                RawPrivacyRule::PrivacyValueAllowChatParticipants {
                    chats: self.chats.clone().unwrap_or_default(),
                }
            }
            PrivacyRuleType::DisallowChatParticipants => {
                RawPrivacyRule::PrivacyValueDisallowChatParticipants {
                    chats: self.chats.clone().unwrap_or_default(),
                }
            }
            PrivacyRuleType::AllowCloseFriends => RawPrivacyRule::PrivacyValueAllowCloseFriends,
            PrivacyRuleType::AllowPremium => RawPrivacyRule::PrivacyValueAllowPremium,
            PrivacyRuleType::AllowBots => RawPrivacyRule::PrivacyValueAllowBots,
            PrivacyRuleType::DisallowBots => RawPrivacyRule::PrivacyValueDisallowBots,
        }
    }
}

/// Kurigram's `UserRating`. `next_level_rating` keeps a received
/// zero, which is how Kurigram detects the maximum level.
#[derive(Debug, Clone, PartialEq)]
pub struct UserRating {
    pub level: i32,
    pub is_maximum_level_reached: bool,
    pub rating: i64,
    pub current_level_rating: i64,
    pub next_level_rating: Option<i64>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawStarsRating>>,
}

impl UserRating {
    #[must_use]
    pub fn from_raw(raw: RawStarsRating) -> Self {
        let RawStarsRating::StarsRating {
            level,
            current_level_stars,
            stars,
            next_level_stars,
        } = &raw;
        Self {
            level: *level,
            is_maximum_level_reached: *next_level_stars == Some(0) && *level > 0,
            rating: *stars,
            current_level_rating: *current_level_stars,
            next_level_rating: *next_level_stars,
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawStarsRating {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawStarsRating::StarsRating {
            level: self.level,
            current_level_stars: self.current_level_rating,
            stars: self.rating,
            next_level_stars: self.next_level_rating,
        }
    }
}

/// Kurigram's `EmojiTypeEmoji`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmojiTypeEmoji {
    pub emoji: String,
}

impl EmojiTypeEmoji {
    #[must_use]
    pub fn to_raw(&self) -> RawReaction {
        RawReaction::ReactionEmoji {
            emoticon: self.emoji.clone(),
        }
    }
}

/// Kurigram's `EmojiTypeCustomEmoji`. The id is a string, as
/// Kurigram stringifies the raw document id.
#[derive(Debug, Clone, PartialEq)]
pub struct EmojiTypeCustomEmoji {
    pub custom_emoji_id: String,
}

impl EmojiTypeCustomEmoji {
    /// Rebuild the raw constructor.
    ///
    /// # Errors
    /// Returns a named error when a hand-built `custom_emoji_id`
    /// is not an integer id.
    pub fn to_raw(&self) -> Result<RawReaction, String> {
        let document_id = self.custom_emoji_id.parse::<i64>().map_err(|_| {
            format!(
                "EmojiTypeCustomEmoji custom_emoji_id is not an integer id: {:?}",
                self.custom_emoji_id
            )
        })?;
        Ok(RawReaction::ReactionCustomEmoji { document_id })
    }
}

/// Kurigram's `EmojiType`. Constructors Kurigram's family does not
/// name (the paid reaction) are preserved whole in
/// [`EmojiType::Other`] instead of being dropped, where Kurigram
/// returns `None`.
#[derive(Debug, Clone, PartialEq)]
pub enum EmojiType {
    Emoji(EmojiTypeEmoji),
    CustomEmoji(EmojiTypeCustomEmoji),
    Other(Box<RawReaction>),
}

impl EmojiType {
    #[must_use]
    pub fn from_raw(raw: RawReaction) -> Self {
        match raw {
            RawReaction::ReactionEmoji { emoticon } => {
                Self::Emoji(EmojiTypeEmoji { emoji: emoticon })
            }
            RawReaction::ReactionCustomEmoji { document_id } => {
                Self::CustomEmoji(EmojiTypeCustomEmoji {
                    custom_emoji_id: document_id.to_string(),
                })
            }
            other => Self::Other(Box::new(other)),
        }
    }

    /// Rebuild the raw constructor.
    ///
    /// # Errors
    /// Returns a named error when a hand-built custom emoji id is
    /// not an integer id.
    pub fn to_raw(&self) -> Result<RawReaction, String> {
        match self {
            Self::Emoji(emoji) => Ok(emoji.to_raw()),
            Self::CustomEmoji(custom) => custom.to_raw(),
            Self::Other(raw) => Ok((**raw).clone()),
        }
    }
}

/// Kurigram's `ChatSettings`, from the raw `PeerSettings`. The
/// business bot stays an explicit `business_bot_id` until the
/// client layer resolves it. `spam`, `bot_inviter_id`, and
/// `bot_owner_id` are raw fields Kurigram does not name, exposed
/// as a declared extension so a hand-built value roundtrips.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatSettings {
    pub can_report_spam: Option<bool>,
    pub can_add_contact: Option<bool>,
    pub can_block_contact: Option<bool>,
    pub can_share_contact: Option<bool>,
    pub can_report_geo: Option<bool>,
    pub can_invite_members: Option<bool>,
    pub is_autoarchived: Option<bool>,
    pub is_business_bot_paused: Option<bool>,
    pub is_business_bot_can_reply: Option<bool>,
    pub need_contacts_exception: Option<bool>,
    pub request_chat_broadcast: Option<bool>,
    pub geo_distance: Option<i32>,
    pub request_chat_title: Option<String>,
    pub request_chat_date: Option<i32>,
    pub business_bot_id: Option<i64>,
    pub business_bot_manage_url: Option<String>,
    pub charge_paid_message_stars: Option<i64>,
    pub registration_date: Option<String>,
    pub phone_number_country_code: Option<String>,
    pub last_name_change_date: Option<i32>,
    pub last_photo_change_date: Option<i32>,
    /// Declared extension: raw `spam` flag Kurigram does not name.
    pub spam: Option<bool>,
    /// Declared extension: raw `bot_inviter_id` Kurigram does not name.
    pub bot_inviter_id: Option<i64>,
    /// Declared extension: raw `bot_owner_id` Kurigram does not name.
    pub bot_owner_id: Option<i64>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPeerSettings>>,
}

impl ChatSettings {
    #[must_use]
    pub fn from_raw(raw: RawPeerSettings) -> Self {
        let RawPeerSettings::PeerSettings {
            report_spam,
            add_contact,
            block_contact,
            share_contact,
            need_contacts_exception,
            report_geo,
            autoarchived,
            invite_members,
            request_chat_broadcast,
            business_bot_paused,
            business_bot_can_reply,
            spam,
            geo_distance,
            request_chat_title,
            request_chat_date,
            business_bot_id,
            business_bot_manage_url,
            charge_paid_message_stars,
            registration_month,
            phone_country,
            name_change_date,
            photo_change_date,
            bot_inviter_id,
            bot_owner_id,
        } = &raw;
        Self {
            can_report_spam: Some(*report_spam),
            can_add_contact: Some(*add_contact),
            can_block_contact: Some(*block_contact),
            can_share_contact: Some(*share_contact),
            can_report_geo: Some(*report_geo),
            can_invite_members: Some(*invite_members),
            is_autoarchived: Some(*autoarchived),
            is_business_bot_paused: Some(*business_bot_paused),
            is_business_bot_can_reply: Some(*business_bot_can_reply),
            need_contacts_exception: Some(*need_contacts_exception),
            request_chat_broadcast: Some(*request_chat_broadcast),
            geo_distance: *geo_distance,
            request_chat_title: request_chat_title.clone(),
            request_chat_date: ts(*request_chat_date),
            business_bot_id: *business_bot_id,
            business_bot_manage_url: business_bot_manage_url.clone(),
            charge_paid_message_stars: *charge_paid_message_stars,
            registration_date: registration_month.clone(),
            phone_number_country_code: phone_country.clone(),
            last_name_change_date: ts(*name_change_date),
            last_photo_change_date: ts(*photo_change_date),
            spam: Some(*spam),
            bot_inviter_id: *bot_inviter_id,
            bot_owner_id: *bot_owner_id,
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPeerSettings {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawPeerSettings::PeerSettings {
            report_spam: self.can_report_spam.unwrap_or(false),
            add_contact: self.can_add_contact.unwrap_or(false),
            block_contact: self.can_block_contact.unwrap_or(false),
            share_contact: self.can_share_contact.unwrap_or(false),
            need_contacts_exception: self.need_contacts_exception.unwrap_or(false),
            report_geo: self.can_report_geo.unwrap_or(false),
            autoarchived: self.is_autoarchived.unwrap_or(false),
            invite_members: self.can_invite_members.unwrap_or(false),
            request_chat_broadcast: self.request_chat_broadcast.unwrap_or(false),
            business_bot_paused: self.is_business_bot_paused.unwrap_or(false),
            business_bot_can_reply: self.is_business_bot_can_reply.unwrap_or(false),
            spam: self.spam.unwrap_or(false),
            geo_distance: self.geo_distance,
            request_chat_title: self.request_chat_title.clone(),
            request_chat_date: self.request_chat_date,
            business_bot_id: self.business_bot_id,
            business_bot_manage_url: self.business_bot_manage_url.clone(),
            charge_paid_message_stars: self.charge_paid_message_stars,
            registration_month: self.registration_date.clone(),
            phone_country: self.phone_number_country_code.clone(),
            name_change_date: self.last_name_change_date,
            photo_change_date: self.last_photo_change_date,
            bot_inviter_id: self.bot_inviter_id,
            bot_owner_id: self.bot_owner_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        DisallowedGiftsSettings as RawDisallowedGifts, Document as RawDocument,
        TextWithEntities as RawTextWithEntities,
    };

    fn recipients_raw() -> RawBusinessRecipients {
        RawBusinessRecipients::BusinessRecipients {
            existing_chats: true,
            new_chats: false,
            contacts: true,
            non_contacts: false,
            exclude_selected: true,
            users: Some(vec![11, 22]),
        }
    }

    #[test]
    fn business_bot_rights_roundtrip() {
        let raw = RawBusinessBotRights::BusinessBotRights {
            reply: true,
            read_messages: true,
            delete_sent_messages: false,
            delete_received_messages: true,
            edit_name: false,
            edit_bio: true,
            edit_profile_photo: false,
            edit_username: true,
            view_gifts: true,
            sell_gifts: false,
            change_gift_settings: true,
            transfer_and_upgrade_gifts: false,
            transfer_stars: true,
            manage_stories: true,
        };
        let rights = BusinessBotRights::from_raw(&raw);
        assert_eq!(rights.can_reply, Some(true));
        assert_eq!(rights.can_delete_all_messages, Some(true));
        assert_eq!(rights.can_view_gifts, Some(true));
        assert_eq!(rights.to_raw(), raw);
    }

    #[test]
    fn business_connection_roundtrip_and_zero_date_absent() {
        let raw = RawBotBusinessConnection::BotBusinessConnection {
            disabled: true,
            connection_id: "conn-1".to_owned(),
            user_id: 42,
            dc_id: 4,
            date: 0,
            rights: None,
        };
        let connection = BusinessConnection::from_raw(raw.clone());
        assert_eq!(connection.id, "conn-1");
        assert_eq!(connection.user_id, 42);
        assert_eq!(connection.date, None);
        assert_eq!(connection.is_enabled, Some(false));
        assert_eq!(connection.rights, None);
        assert_eq!(connection.to_raw(), raw);
    }

    #[test]
    fn business_intro_empty_sticker_document_stays_raw_only() {
        let raw = RawBusinessIntro::BusinessIntro {
            title: "Shop".to_owned(),
            description: "Welcome".to_owned(),
            sticker: Some(Box::new(RawDocument::DocumentEmpty { id: 7 })),
        };
        let intro = BusinessIntro::from_raw(raw.clone());
        assert_eq!(intro.title.as_deref(), Some("Shop"));
        assert_eq!(intro.text.as_deref(), Some("Welcome"));
        assert!(intro.sticker.is_none());
        assert_eq!(intro.to_raw(), raw);
    }

    #[test]
    fn business_intro_hand_built_sticker_is_rebuilt_not_dropped() {
        let document = RawDocument::Document {
            id: 7,
            access_hash: 8,
            file_reference: vec![1, 2, 3],
            date: 1_700_000_000,
            mime_type: "application/x-tgsticker".to_owned(),
            size: 100,
            thumbs: None,
            video_thumbs: None,
            dc_id: 4,
            attributes: Vec::new(),
        };
        let mut sticker = Sticker::from_raw(document).expect("sticker document parses");
        sticker.raw = None;
        let intro = BusinessIntro {
            title: Some("Shop".to_owned()),
            text: None,
            sticker: Some(sticker),
            raw: None,
        };
        let RawBusinessIntro::BusinessIntro { sticker, .. } = intro.to_raw();
        assert!(sticker.is_some());
    }

    #[test]
    fn business_recipients_and_working_hours_roundtrip() {
        let recipients = BusinessRecipients::from_raw(recipients_raw());
        assert_eq!(recipients.existing_chats, Some(true));
        assert_eq!(recipients.users, Some(vec![11, 22]));
        assert_eq!(recipients.to_raw(), recipients_raw());

        let raw = RawBusinessWorkHours::BusinessWorkHours {
            open_now: true,
            timezone_id: "Africa/Cairo".to_owned(),
            weekly_open: vec![
                Box::new(RawBusinessWeeklyOpen::BusinessWeeklyOpen {
                    start_minute: 540,
                    end_minute: 1020,
                }),
                Box::new(RawBusinessWeeklyOpen::BusinessWeeklyOpen {
                    start_minute: 1980,
                    end_minute: 2460,
                }),
            ],
        };
        let hours = BusinessWorkingHours::from_raw(raw.clone());
        assert_eq!(hours.timezone, "Africa/Cairo");
        assert_eq!(hours.is_open_now, Some(true));
        assert_eq!(hours.working_hours.len(), 2);
        assert_eq!(hours.working_hours[1].start_minute, 1980);
        assert_eq!(hours.to_raw(), raw);
    }

    #[test]
    fn business_message_greeting_and_away_roundtrip() {
        let greeting_raw = RawBusinessGreetingMessage::BusinessGreetingMessage {
            shortcut_id: 3,
            recipients: Box::new(recipients_raw()),
            no_activity_days: 14,
        };
        let greeting = BusinessMessage::from_greeting_raw(greeting_raw.clone());
        assert_eq!(greeting.is_greeting, Some(true));
        assert_eq!(greeting.is_away, Some(false));
        assert_eq!(greeting.no_activity_days, Some(14));
        assert_eq!(greeting.offline_only, None);
        assert_eq!(greeting.schedule, None);
        assert_eq!(greeting.to_greeting_raw().unwrap(), greeting_raw);
        assert!(greeting.to_away_raw().is_err());

        let away_raw = RawBusinessAwayMessage::BusinessAwayMessage {
            offline_only: true,
            shortcut_id: 5,
            schedule: Box::new(
                RawBusinessAwayMessageSchedule::BusinessAwayMessageScheduleCustom {
                    start_date: 1_700_000_000,
                    end_date: 0,
                },
            ),
            recipients: Box::new(recipients_raw()),
        };
        let away = BusinessMessage::from_away_raw(away_raw.clone());
        assert_eq!(away.is_away, Some(true));
        assert_eq!(away.offline_only, Some(true));
        assert_eq!(away.schedule, Some(BusinessSchedule::Custom));
        assert_eq!(away.start_date, Some(1_700_000_000));
        assert_eq!(away.end_date, None);
        assert_eq!(away.to_away_raw().unwrap(), away_raw);
        assert!(away.to_greeting_raw().is_err());
    }

    #[test]
    fn birthday_and_bot_verification_roundtrip() {
        let raw = RawBirthday::Birthday {
            day: 29,
            month: 2,
            year: None,
        };
        let birthday = Birthday::from_raw(&raw);
        assert_eq!(birthday.year, None);
        assert_eq!(birthday.to_raw(), raw);

        let raw = RawBotVerification::BotVerification {
            bot_id: 99,
            icon: 123_456,
            description: Box::new(RawTextWithEntities::TextWithEntities {
                text: "Verified shop".to_owned(),
                entities: Vec::new(),
            }),
        };
        let verification = BotVerification::from_raw(raw.clone());
        assert_eq!(verification.bot_id, 99);
        assert_eq!(verification.custom_emoji_id, "123456");
        assert_eq!(
            verification.description.as_ref().map(|d| d.text.as_str()),
            Some("Verified shop")
        );
        assert_eq!(verification.to_raw().unwrap(), raw);

        let bad = BotVerification {
            bot_id: 1,
            custom_emoji_id: "not-an-id".to_owned(),
            description: None,
            raw: None,
        };
        assert!(bad.to_raw().is_err());
    }

    #[test]
    fn global_privacy_settings_inverted_fields_roundtrip() {
        let raw = RawGlobalPrivacySettings::GlobalPrivacySettings {
            archive_and_mute_new_noncontact_peers: true,
            keep_archived_unmuted: false,
            keep_archived_folders: true,
            hide_read_marks: true,
            new_noncontact_peers_require_premium: true,
            display_gifts_button: true,
            noncontact_peers_paid_stars: Some(10),
            disallowed_gifts: Some(Box::new(RawDisallowedGifts::DisallowedGiftsSettings {
                disallow_unlimited_stargifts: false,
                disallow_limited_stargifts: true,
                disallow_unique_stargifts: false,
                disallow_premium_gifts: true,
                disallow_stargifts_from_channels: false,
            })),
        };
        let settings = GlobalPrivacySettings::from_raw(&raw);
        assert_eq!(settings.show_read_date, Some(false));
        assert_eq!(settings.allow_new_chats_from_unknown_users, Some(false));
        assert_eq!(settings.incoming_paid_message_star_count, Some(10));
        assert_eq!(
            settings.accepted_gift_types.unwrap().unlimited_gifts,
            Some(true)
        );
        assert_eq!(settings.to_raw(), raw);
    }

    #[test]
    fn privacy_rule_roundtrip_all_kinds() {
        let raws = vec![
            RawPrivacyRule::PrivacyValueAllowContacts,
            RawPrivacyRule::PrivacyValueAllowAll,
            RawPrivacyRule::PrivacyValueAllowUsers { users: vec![1, 2] },
            RawPrivacyRule::PrivacyValueDisallowContacts,
            RawPrivacyRule::PrivacyValueDisallowAll,
            RawPrivacyRule::PrivacyValueDisallowUsers { users: Vec::new() },
            RawPrivacyRule::PrivacyValueAllowChatParticipants { chats: vec![3] },
            RawPrivacyRule::PrivacyValueDisallowChatParticipants { chats: vec![4] },
            RawPrivacyRule::PrivacyValueAllowCloseFriends,
            RawPrivacyRule::PrivacyValueAllowPremium,
            RawPrivacyRule::PrivacyValueAllowBots,
            RawPrivacyRule::PrivacyValueDisallowBots,
        ];
        for raw in raws {
            let rule = PrivacyRule::from_raw(raw.clone());
            assert_eq!(rule.to_raw(), raw);
        }
        let rule =
            PrivacyRule::from_raw(RawPrivacyRule::PrivacyValueAllowUsers { users: vec![1, 2] });
        assert_eq!(rule.rule_type, PrivacyRuleType::AllowUsers);
        assert_eq!(rule.users, Some(vec![1, 2]));
        assert_eq!(rule.chats, None);
    }

    #[test]
    fn user_rating_maximum_level_and_emoji_type() {
        let raw = RawStarsRating::StarsRating {
            level: 5,
            current_level_stars: 100,
            stars: 250,
            next_level_stars: Some(0),
        };
        let rating = UserRating::from_raw(raw.clone());
        assert!(rating.is_maximum_level_reached);
        assert_eq!(rating.next_level_rating, Some(0));
        assert_eq!(rating.to_raw(), raw);

        let emoji = EmojiType::from_raw(RawReaction::ReactionEmoji {
            emoticon: "ok".to_owned(),
        });
        assert_eq!(
            emoji.to_raw().unwrap(),
            RawReaction::ReactionEmoji {
                emoticon: "ok".to_owned(),
            }
        );
        let custom = EmojiType::from_raw(RawReaction::ReactionCustomEmoji { document_id: 777 });
        match &custom {
            EmojiType::CustomEmoji(custom) => assert_eq!(custom.custom_emoji_id, "777"),
            other => panic!("expected custom emoji, got {other:?}"),
        }
        let paid = EmojiType::from_raw(RawReaction::ReactionPaid);
        assert_eq!(paid.to_raw().unwrap(), RawReaction::ReactionPaid);
        let bad = EmojiType::CustomEmoji(EmojiTypeCustomEmoji {
            custom_emoji_id: "x".to_owned(),
        });
        assert!(bad.to_raw().is_err());
    }

    #[test]
    fn chat_settings_roundtrip_and_zero_dates_absent() {
        let raw = RawPeerSettings::PeerSettings {
            report_spam: true,
            add_contact: true,
            block_contact: false,
            share_contact: true,
            need_contacts_exception: false,
            report_geo: false,
            autoarchived: true,
            invite_members: false,
            request_chat_broadcast: true,
            business_bot_paused: true,
            business_bot_can_reply: false,
            spam: true,
            geo_distance: Some(120),
            request_chat_title: Some("Shop".to_owned()),
            request_chat_date: Some(0),
            business_bot_id: Some(55),
            business_bot_manage_url: Some("https://t.me/example".to_owned()),
            charge_paid_message_stars: Some(5),
            registration_month: Some("01.2020".to_owned()),
            phone_country: Some("EG".to_owned()),
            name_change_date: Some(1_700_000_000),
            photo_change_date: None,
            bot_inviter_id: Some(66),
            bot_owner_id: Some(77),
        };
        let settings = ChatSettings::from_raw(raw.clone());
        assert_eq!(settings.can_report_spam, Some(true));
        assert_eq!(settings.is_business_bot_paused, Some(true));
        assert_eq!(settings.request_chat_date, None);
        assert_eq!(settings.business_bot_id, Some(55));
        assert_eq!(settings.registration_date.as_deref(), Some("01.2020"));
        assert_eq!(settings.spam, Some(true));
        assert_eq!(settings.bot_owner_id, Some(77));
        assert_eq!(settings.to_raw(), raw);
    }
}
