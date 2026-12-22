//! User-side high-level types: [`User`] and the small types it carries.
//!
//! Field extraction mirrors Kurigram's `User._parse` at `778ab4d`. The
//! whole raw constructor is preserved in [`User::raw`], exactly as
//! Kurigram keeps `user.raw`, so conversion back to raw TL drops nothing
//! the server sent, including fields Kurigram does not expose by name.

use crate::enums::UserStatus;
use crate::types::chat::ChatPhoto;
use mgngram_tl::generated::types::{
    EmojiStatus as RawEmojiStatus, PeerColor as RawPeerColor,
    RestrictionReason as RawRestrictionReason, User as RawUser, UserStatus as RawUserStatus,
    Username as RawUsername,
};

/// A restriction applied to a bot or chat, Kurigram's `Restriction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restriction {
    pub platform: String,
    pub reason: String,
    pub text: String,
}

impl Restriction {
    #[must_use]
    pub fn from_raw(raw: RawRestrictionReason) -> Self {
        match raw {
            RawRestrictionReason::RestrictionReason {
                platform,
                reason,
                text,
            } => Self {
                platform,
                reason,
                text,
            },
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawRestrictionReason {
        RawRestrictionReason::RestrictionReason {
            platform: self.platform.clone(),
            reason: self.reason.clone(),
            text: self.text.clone(),
        }
    }
}

/// One username of a user or chat, Kurigram's `Username`. The
/// `deletable` and `expired` flags Kurigram does not expose are kept so
/// raw conversion drops nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Username {
    pub username: String,
    pub editable: bool,
    pub active: bool,
    pub deletable: bool,
    pub expired: bool,
}

impl Username {
    #[must_use]
    pub fn from_raw(raw: RawUsername) -> Self {
        match raw {
            RawUsername::Username {
                editable,
                active,
                deletable,
                expired,
                username,
            } => Self {
                username,
                editable,
                active,
                deletable,
                expired,
            },
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawUsername {
        RawUsername::Username {
            editable: self.editable,
            active: self.active,
            deletable: self.deletable,
            expired: self.expired,
            username: self.username.clone(),
        }
    }
}

/// Verification flags, Kurigram's `VerificationStatus`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationStatus {
    pub is_verified: bool,
    pub is_scam: bool,
    pub is_fake: bool,
    pub bot_verification_icon_custom_emoji_id: Option<String>,
}

impl VerificationStatus {
    #[must_use]
    pub fn new(
        is_verified: bool,
        is_scam: bool,
        is_fake: bool,
        bot_verification_icon: Option<i64>,
    ) -> Self {
        Self {
            is_verified,
            is_scam,
            is_fake,
            bot_verification_icon_custom_emoji_id: bot_verification_icon
                .filter(|icon| *icon != 0)
                .map(|icon| icon.to_string()),
        }
    }
}

/// Emoji status, Kurigram's `EmojiStatus` core fields. The collectible
/// constructor is preserved whole in `raw_collectible`.
#[derive(Debug, Clone, PartialEq)]
pub struct EmojiStatus {
    pub custom_emoji_id: Option<i64>,
    pub until_date: Option<i32>,
    pub raw_collectible: Option<Box<RawEmojiStatus>>,
}

impl EmojiStatus {
    #[must_use]
    pub fn from_raw(raw: RawEmojiStatus) -> Option<Self> {
        match raw {
            RawEmojiStatus::EmojiStatusEmpty => None,
            RawEmojiStatus::EmojiStatus { document_id, until } => Some(Self {
                custom_emoji_id: Some(document_id),
                until_date: until,
                raw_collectible: None,
            }),
            collectible @ (RawEmojiStatus::EmojiStatusCollectible { .. }
            | RawEmojiStatus::InputEmojiStatusCollectible { .. }) => {
                let (document_id, until) = match &collectible {
                    RawEmojiStatus::EmojiStatusCollectible {
                        document_id, until, ..
                    } => (Some(*document_id), *until),
                    RawEmojiStatus::InputEmojiStatusCollectible { until, .. } => (None, *until),
                    _ => unreachable!(),
                };
                Some(Self {
                    custom_emoji_id: document_id,
                    until_date: until,
                    raw_collectible: Some(Box::new(collectible)),
                })
            }
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawEmojiStatus {
        if let Some(raw) = &self.raw_collectible {
            return (**raw).clone();
        }
        match self.custom_emoji_id {
            Some(document_id) => RawEmojiStatus::EmojiStatus {
                document_id,
                until: self.until_date,
            },
            None => RawEmojiStatus::EmojiStatusEmpty,
        }
    }
}

/// Accent colour extraction shared by user and chat parsing, matching
/// Kurigram: `(accent_color_id, background_custom_emoji_id)`.
#[must_use]
pub fn parse_peer_color(color: Option<&RawPeerColor>) -> (Option<i32>, Option<String>) {
    match color {
        Some(RawPeerColor::PeerColor {
            color,
            background_emoji_id,
        }) => (*color, background_emoji_id.map(|id| id.to_string())),
        Some(RawPeerColor::PeerColorCollectible {
            accent_color,
            background_emoji_id,
            ..
        }) => (Some(*accent_color), Some(background_emoji_id.to_string())),
        Some(RawPeerColor::InputPeerColorCollectible { .. }) | None => (None, None),
    }
}

/// Kurigram's `User._parse_status`: status plus the one date it carries.
/// Bots get no status. Dates stay unix timestamps in this batch; the
/// datetime surface lands with the methods that expose it.
#[must_use]
pub fn parse_user_status(
    status: Option<&RawUserStatus>,
    is_bot: bool,
) -> (Option<UserStatus>, Option<i32>, Option<i32>) {
    let (status, date) = match status {
        Some(RawUserStatus::UserStatusOnline { expires }) => (UserStatus::Online, Some(*expires)),
        Some(RawUserStatus::UserStatusOffline { was_online }) => {
            (UserStatus::Offline, Some(*was_online))
        }
        Some(RawUserStatus::UserStatusRecently { .. }) => (UserStatus::Recently, None),
        Some(RawUserStatus::UserStatusLastWeek { .. }) => (UserStatus::LastWeek, None),
        Some(RawUserStatus::UserStatusLastMonth { .. }) => (UserStatus::LastMonth, None),
        _ => (UserStatus::LongAgo, None),
    };
    if is_bot {
        return (None, None, None);
    }
    let last_online_date = if status == UserStatus::Offline {
        date
    } else {
        None
    };
    let next_offline_date = if status == UserStatus::Online {
        date
    } else {
        None
    };
    (Some(status), last_online_date, next_offline_date)
}

/// A Telegram user or bot, Kurigram's `User` core surface.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct User {
    pub id: i64,
    pub is_self: bool,
    pub is_contact: bool,
    pub is_mutual_contact: bool,
    pub is_deleted: bool,
    pub is_bot: bool,
    pub is_restricted: bool,
    pub is_support: bool,
    pub is_premium: bool,
    pub is_contact_require_premium: bool,
    pub is_close_friend: bool,
    pub is_stories_hidden: bool,
    pub is_stories_unavailable: bool,
    pub is_min: bool,
    pub verification_status: Option<VerificationStatus>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub status: Option<UserStatus>,
    pub last_online_date: Option<i32>,
    pub next_offline_date: Option<i32>,
    pub username: Option<String>,
    pub usernames: Option<Vec<Username>>,
    pub language_code: Option<String>,
    pub emoji_status: Option<EmojiStatus>,
    pub dc_id: Option<i32>,
    pub phone_number: Option<String>,
    pub photo: Option<ChatPhoto>,
    pub restrictions: Option<Vec<Restriction>>,
    pub accent_color_id: Option<i32>,
    pub background_custom_emoji_id: Option<String>,
    pub profile_accent_color_id: Option<i32>,
    pub profile_background_custom_emoji_id: Option<String>,
    pub added_to_attachment_menu: bool,
    pub active_users_count: Option<i32>,
    pub inline_need_location: bool,
    pub inline_query_placeholder: Option<String>,
    pub can_be_edited: bool,
    pub can_be_added_to_attachment_menu: bool,
    pub can_join_groups: bool,
    pub can_read_all_group_messages: bool,
    pub can_connect_to_business: bool,
    pub can_manage_bots: bool,
    pub has_main_web_app: bool,
    pub has_topics: bool,
    pub allows_users_to_create_topics: bool,
    pub paid_message_star_count: Option<i64>,
    pub supports_guest_queries: bool,
    pub supports_join_request_queries: bool,
    pub community_id: Option<i64>,
    /// Whole raw constructor as received, Kurigram's `user.raw`.
    pub raw: Option<Box<RawUser>>,
}

impl User {
    /// Parse a raw user. `UserEmpty` yields `None`, as in Kurigram.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn from_raw(raw: RawUser) -> Option<Self> {
        let fields = match &raw {
            RawUser::UserEmpty { .. } => return None,
            RawUser::User { .. } => raw.clone(),
        };
        let RawUser::User {
            self_,
            contact,
            mutual_contact,
            deleted,
            bot,
            bot_chat_history,
            bot_nochats,
            verified,
            restricted,
            min,
            bot_inline_geo,
            support,
            scam,
            fake,
            bot_attach_menu,
            premium,
            attach_menu_enabled,
            bot_can_edit,
            close_friend,
            stories_hidden,
            stories_unavailable,
            contact_require_premium,
            bot_business,
            bot_has_main_app,
            bot_forum_view,
            bot_forum_can_manage_topics,
            bot_can_manage_bots,
            bot_guestchat,
            bot_guard,
            id,
            access_hash,
            first_name,
            last_name,
            username,
            phone,
            photo,
            status,
            restriction_reason,
            bot_inline_placeholder,
            lang_code,
            emoji_status,
            usernames,
            color,
            profile_color,
            bot_active_users,
            bot_verification_icon,
            send_paid_messages_stars,
            linked_community_id,
            ..
        } = fields
        else {
            unreachable!()
        };
        let (accent_color_id, background_custom_emoji_id) = parse_peer_color(color.as_deref());
        let (profile_accent_color_id, profile_background_custom_emoji_id) =
            parse_peer_color(profile_color.as_deref());
        let (status, last_online_date, next_offline_date) =
            parse_user_status(status.as_deref(), bot);
        let usernames: Vec<Username> = usernames
            .unwrap_or_default()
            .into_iter()
            .map(|u| Username::from_raw(*u))
            .collect();
        let restrictions: Vec<Restriction> = restriction_reason
            .unwrap_or_default()
            .into_iter()
            .map(|r| Restriction::from_raw(*r))
            .collect();
        Some(Self {
            id,
            is_self: self_,
            is_contact: contact,
            is_mutual_contact: mutual_contact,
            is_deleted: deleted,
            is_bot: bot,
            is_restricted: restricted,
            is_support: support,
            is_premium: premium,
            is_contact_require_premium: contact_require_premium,
            is_close_friend: close_friend,
            is_stories_hidden: stories_hidden,
            is_stories_unavailable: stories_unavailable,
            is_min: min,
            verification_status: Some(VerificationStatus::new(
                verified,
                scam,
                fake,
                bot_verification_icon,
            )),
            first_name,
            last_name,
            status,
            last_online_date,
            next_offline_date,
            username: username.or_else(|| usernames.first().map(|u| u.username.clone())),
            usernames: (!usernames.is_empty()).then_some(usernames),
            language_code: lang_code,
            emoji_status: emoji_status.and_then(|e| EmojiStatus::from_raw(*e)),
            dc_id: photo.as_deref().and_then(ChatPhoto::dc_id_of_user_photo),
            phone_number: phone,
            photo: photo.and_then(|p| {
                ChatPhoto::from_user_profile_photo(*p, id, access_hash.unwrap_or_default())
            }),
            restrictions: (!restrictions.is_empty()).then_some(restrictions),
            accent_color_id,
            background_custom_emoji_id,
            profile_accent_color_id,
            profile_background_custom_emoji_id,
            added_to_attachment_menu: attach_menu_enabled,
            active_users_count: bot_active_users,
            inline_need_location: bot_inline_geo,
            inline_query_placeholder: bot_inline_placeholder,
            can_be_edited: bot_can_edit,
            can_be_added_to_attachment_menu: bot_attach_menu,
            can_join_groups: bot_nochats,
            can_read_all_group_messages: bot_chat_history,
            can_connect_to_business: bot_business,
            can_manage_bots: bot_can_manage_bots,
            has_main_web_app: bot_has_main_app,
            has_topics: bot_forum_view,
            allows_users_to_create_topics: bot_forum_can_manage_topics,
            paid_message_star_count: send_paid_messages_stars,
            supports_guest_queries: bot_guestchat,
            supports_join_request_queries: bot_guard,
            community_id: linked_community_id,
            raw: Some(Box::new(raw)),
        })
    }

    /// Convert back to raw TL. A preserved raw constructor is returned
    /// whole; without one, the exposed fields are written and every
    /// non-exposed field stays absent, never invented.
    #[must_use]
    pub fn to_raw(&self) -> RawUser {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        let verification = self.verification_status.as_ref();
        RawUser::User {
            self_: self.is_self,
            contact: self.is_contact,
            mutual_contact: self.is_mutual_contact,
            deleted: self.is_deleted,
            bot: self.is_bot,
            bot_chat_history: self.can_read_all_group_messages,
            bot_nochats: self.can_join_groups,
            verified: verification.is_some_and(|v| v.is_verified),
            restricted: self.is_restricted,
            min: self.is_min,
            bot_inline_geo: self.inline_need_location,
            support: self.is_support,
            scam: verification.is_some_and(|v| v.is_scam),
            apply_min_photo: false,
            fake: verification.is_some_and(|v| v.is_fake),
            bot_attach_menu: self.can_be_added_to_attachment_menu,
            premium: self.is_premium,
            attach_menu_enabled: self.added_to_attachment_menu,
            bot_can_edit: self.can_be_edited,
            close_friend: self.is_close_friend,
            stories_hidden: self.is_stories_hidden,
            stories_unavailable: self.is_stories_unavailable,
            contact_require_premium: self.is_contact_require_premium,
            bot_business: self.can_connect_to_business,
            bot_has_main_app: self.has_main_web_app,
            bot_forum_view: self.has_topics,
            bot_forum_can_manage_topics: self.allows_users_to_create_topics,
            bot_can_manage_bots: self.can_manage_bots,
            bot_guestchat: self.supports_guest_queries,
            bot_guard: self.supports_join_request_queries,
            bot_forum_sidebar: false,
            id: self.id,
            access_hash: None,
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            username: self.username.clone(),
            phone: self.phone_number.clone(),
            photo: None,
            status: None,
            bot_info_version: None,
            restriction_reason: self
                .restrictions
                .as_ref()
                .map(|list| list.iter().map(|r| Box::new(r.to_raw())).collect()),
            bot_inline_placeholder: self.inline_query_placeholder.clone(),
            lang_code: self.language_code.clone(),
            emoji_status: self.emoji_status.as_ref().map(|e| Box::new(e.to_raw())),
            usernames: self
                .usernames
                .as_ref()
                .map(|list| list.iter().map(|u| Box::new(u.to_raw())).collect()),
            stories_max_id: None,
            color: None,
            profile_color: None,
            bot_active_users: self.active_users_count,
            bot_verification_icon: verification.and_then(|v| {
                v.bot_verification_icon_custom_emoji_id
                    .as_deref()
                    .and_then(|icon| icon.parse().ok())
            }),
            send_paid_messages_stars: self.paid_message_star_count,
            linked_community_id: self.community_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        RestrictionReason as RawRestriction, UserProfilePhoto, Username as RawName,
    };

    fn full_raw_user() -> RawUser {
        RawUser::User {
            self_: true,
            contact: true,
            mutual_contact: false,
            deleted: false,
            bot: true,
            bot_chat_history: true,
            bot_nochats: true,
            verified: true,
            restricted: true,
            min: false,
            bot_inline_geo: true,
            support: false,
            scam: false,
            apply_min_photo: true,
            fake: false,
            bot_attach_menu: true,
            premium: true,
            attach_menu_enabled: true,
            bot_can_edit: true,
            close_friend: false,
            stories_hidden: false,
            stories_unavailable: false,
            contact_require_premium: false,
            bot_business: true,
            bot_has_main_app: true,
            bot_forum_view: true,
            bot_forum_can_manage_topics: true,
            bot_can_manage_bots: true,
            bot_guestchat: true,
            bot_guard: false,
            bot_forum_sidebar: true,
            id: 42,
            access_hash: Some(99),
            first_name: Some("Mahmoud".to_owned()),
            last_name: Some("Nassar".to_owned()),
            username: None,
            phone: Some("201_000_000_000".to_owned()),
            photo: Some(Box::new(UserProfilePhoto::UserProfilePhoto {
                has_video: true,
                personal: false,
                photo_id: 777,
                stripped_thumb: Some(vec![1, 2, 3]),
                dc_id: 4,
            })),
            status: Some(Box::new(RawUserStatus::UserStatusOnline { expires: 123 })),
            bot_info_version: Some(3),
            restriction_reason: Some(vec![Box::new(RawRestriction::RestrictionReason {
                platform: "ios".to_owned(),
                reason: "porn".to_owned(),
                text: "restricted".to_owned(),
            })]),
            bot_inline_placeholder: Some("search".to_owned()),
            lang_code: Some("ar".to_owned()),
            emoji_status: Some(Box::new(RawEmojiStatus::EmojiStatus {
                document_id: 555,
                until: Some(999),
            })),
            usernames: Some(vec![Box::new(RawName::Username {
                editable: false,
                active: true,
                deletable: true,
                expired: false,
                username: "mgnegypt".to_owned(),
            })]),
            stories_max_id: None,
            color: Some(Box::new(RawPeerColor::PeerColor {
                color: Some(2),
                background_emoji_id: Some(12345),
            })),
            profile_color: None,
            bot_active_users: Some(1000),
            bot_verification_icon: Some(888),
            send_paid_messages_stars: Some(5),
            linked_community_id: Some(314),
        }
    }

    #[test]
    fn user_roundtrip_drops_no_field() {
        let raw = full_raw_user();
        let user = User::from_raw(raw.clone()).unwrap();
        assert_eq!(user.id, 42);
        assert!(user.is_bot && user.is_self && user.is_premium);
        assert_eq!(user.username.as_deref(), Some("mgnegypt"));
        assert_eq!(user.dc_id, Some(4));
        assert_eq!(user.status, None); // bots carry no status in Kurigram
        assert_eq!(user.accent_color_id, Some(2));
        assert_eq!(user.background_custom_emoji_id.as_deref(), Some("12345"));
        assert_eq!(user.restrictions.as_ref().unwrap()[0].platform, "ios");
        assert!(user.photo.is_some());
        assert_eq!(user.to_raw(), raw);
    }

    #[test]
    fn user_empty_is_none() {
        assert!(User::from_raw(RawUser::UserEmpty { id: 1 }).is_none());
    }

    #[test]
    fn status_dates_match_kurigram() {
        let (status, last, next) = parse_user_status(
            Some(&RawUserStatus::UserStatusOffline { was_online: 50 }),
            false,
        );
        assert_eq!(status, Some(UserStatus::Offline));
        assert_eq!(last, Some(50));
        assert_eq!(next, None);
        let (status, _, next) = parse_user_status(
            Some(&RawUserStatus::UserStatusOnline { expires: 60 }),
            false,
        );
        assert_eq!(status, Some(UserStatus::Online));
        assert_eq!(next, Some(60));
    }
}
