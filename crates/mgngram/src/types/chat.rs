//! Chat-side high-level types: [`Chat`] and the small types it carries.
//!
//! Field extraction mirrors Kurigram's `Chat._parse_user_chat`,
//! `_parse_chat_chat`, and `_parse_channel_chat` at `778ab4d`. The whole
//! raw constructor is preserved in [`Chat::raw`], exactly as Kurigram
//! keeps `chat.raw`, so conversion back drops nothing the server sent.

use crate::enums::ChatType;
use crate::file_id::{FileId, FileType, FileUniqueId, FileUniqueType, ThumbnailSource};
use crate::storage::ZERO_CHANNEL_ID;
use crate::types::media_extra2::{AnimatedChatPhoto, ChatPhotoSticker};
use crate::types::user::{
    EmojiStatus, Restriction, Username, VerificationStatus, parse_peer_color,
};
use mgngram_tl::generated::types::{
    Chat as RawChat, ChatAdminRights as RawAdminRights, ChatBannedRights as RawBannedRights,
    ChatPhoto as RawChatPhoto, Photo as RawPhoto, PhotoSize as RawPhotoSize, User as RawUser,
    UserProfilePhoto as RawUserProfilePhoto,
};

/// A chat photo, Kurigram's `ChatPhoto`. The file ids are derived with
/// the same `FileId` construction Kurigram uses; the raw photo
/// constructor is preserved so nothing it carries is lost.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatPhoto {
    pub small_file_id: String,
    pub small_photo_unique_id: String,
    pub big_file_id: String,
    pub big_photo_unique_id: String,
    pub added_date: Option<i32>,
    /// Animated variant, when the photo carries one.
    pub animation: Option<AnimatedChatPhoto>,
    /// Sticker the photo was created from, when it carries one.
    pub sticker: Option<ChatPhotoSticker>,
    /// Raw `userProfilePhoto` as received, when parsed from one.
    pub raw_user_photo: Option<Box<RawUserProfilePhoto>>,
    /// Raw `chatPhoto` as received, when parsed from one.
    pub raw_chat_photo: Option<Box<RawChatPhoto>>,
    /// Raw `photo` as received, when parsed from a full photo.
    pub raw_photo: Option<Box<RawPhoto>>,
}

impl ChatPhoto {
    fn build(
        photo_id: i64,
        dc_id: i32,
        peer_id: i64,
        peer_access_hash: i64,
    ) -> Option<(String, String, String)> {
        let make = |source: ThumbnailSource| {
            let mut file_id = FileId::new(FileType::ChatPhoto, dc_id);
            file_id.media_id = Some(photo_id);
            file_id.access_hash = Some(0);
            file_id.volume_id = Some(0);
            file_id.thumbnail_source = Some(source);
            file_id.local_id = Some(0);
            file_id.chat_id = Some(peer_id);
            file_id.chat_access_hash = Some(peer_access_hash);
            file_id.encode().ok()
        };
        let unique = FileUniqueId::new(FileUniqueType::Document);
        let mut unique = unique;
        unique.media_id = Some(photo_id);
        Some((
            make(ThumbnailSource::ChatPhotoSmall)?,
            make(ThumbnailSource::ChatPhotoBig)?,
            unique.encode().ok()?,
        ))
    }

    /// Parse a raw `userProfilePhoto`. The empty constructor yields
    /// `None`, as in Kurigram.
    #[must_use]
    pub fn from_user_profile_photo(
        raw: RawUserProfilePhoto,
        peer_id: i64,
        peer_access_hash: i64,
    ) -> Option<Self> {
        let (photo_id, dc_id) = match &raw {
            RawUserProfilePhoto::UserProfilePhotoEmpty => return None,
            RawUserProfilePhoto::UserProfilePhoto {
                photo_id, dc_id, ..
            } => (*photo_id, *dc_id),
        };
        let (small, big, unique) = Self::build(photo_id, dc_id, peer_id, peer_access_hash)?;
        Some(Self {
            small_file_id: small,
            small_photo_unique_id: unique.clone(),
            big_file_id: big,
            big_photo_unique_id: unique,
            added_date: None,
            animation: None,
            sticker: None,
            raw_user_photo: Some(Box::new(raw)),
            raw_chat_photo: None,
            raw_photo: None,
        })
    }

    /// Parse a raw `chatPhoto`. The empty constructor yields `None`.
    #[must_use]
    pub fn from_chat_photo(raw: RawChatPhoto, peer_id: i64, peer_access_hash: i64) -> Option<Self> {
        let (photo_id, dc_id) = match &raw {
            RawChatPhoto::ChatPhotoEmpty => return None,
            RawChatPhoto::ChatPhoto {
                photo_id, dc_id, ..
            } => (*photo_id, *dc_id),
        };
        let (small, big, unique) = Self::build(photo_id, dc_id, peer_id, peer_access_hash)?;
        Some(Self {
            small_file_id: small,
            small_photo_unique_id: unique.clone(),
            big_file_id: big,
            big_photo_unique_id: unique,
            added_date: None,
            animation: None,
            sticker: None,
            raw_user_photo: None,
            raw_chat_photo: Some(Box::new(raw)),
            raw_photo: None,
        })
    }

    /// Parse a full raw `photo`, Kurigram's `ChatPhoto._parse`
    /// photo branch: concrete sizes give thumbnail file ids, and
    /// with no concrete size the chat-photo ids stay, exactly as
    /// Kurigram keeps them. The empty constructor yields `None`.
    #[must_use]
    pub fn from_photo(raw: RawPhoto, peer_id: i64, peer_access_hash: i64) -> Option<Self> {
        let RawPhoto::Photo {
            id,
            access_hash,
            file_reference,
            date,
            sizes,
            video_sizes,
            dc_id,
            ..
        } = &raw
        else {
            return None;
        };
        let (mut small, mut big, unique) = Self::build(*id, *dc_id, peer_id, peer_access_hash)?;
        let mut concrete: Vec<(&String, i64)> = sizes
            .iter()
            .filter_map(|size| match &**size {
                RawPhotoSize::PhotoSize { r#type, w, h, .. }
                | RawPhotoSize::PhotoSizeProgressive { r#type, w, h, .. } => {
                    Some((r#type, i64::from(*w) * i64::from(*h)))
                }
                _ => None,
            })
            .collect();
        concrete.sort_by_key(|(_, area)| *area);
        if let (Some((small_type, _)), Some((big_type, _))) = (concrete.first(), concrete.last()) {
            let make = |thumbnail_size: &str| {
                let mut file_id = FileId::new(FileType::Photo, *dc_id);
                file_id.media_id = Some(*id);
                file_id.access_hash = Some(*access_hash);
                file_id.file_reference.clone_from(file_reference);
                file_id.thumbnail_source = Some(ThumbnailSource::Thumbnail);
                file_id.thumbnail_file_type = Some(FileType::Photo as i32);
                thumbnail_size.clone_into(&mut file_id.thumbnail_size);
                file_id.volume_id = Some(0);
                file_id.local_id = Some(0);
                file_id.chat_id = Some(peer_id);
                file_id.chat_access_hash = Some(peer_access_hash);
                file_id.encode().ok()
            };
            small = make(small_type)?;
            big = make(big_type)?;
        }
        Some(Self {
            small_file_id: small,
            small_photo_unique_id: unique.clone(),
            big_file_id: big,
            big_photo_unique_id: unique,
            added_date: (*date != 0).then_some(*date),
            animation: AnimatedChatPhoto::from_photo(&raw),
            sticker: video_sizes
                .as_deref()
                .and_then(ChatPhotoSticker::from_video_sizes),
            raw_user_photo: None,
            raw_chat_photo: None,
            raw_photo: Some(Box::new(raw)),
        })
    }

    /// DC of a raw user profile photo, Kurigram's `dc_id` extraction.
    #[must_use]
    pub fn dc_id_of_user_photo(raw: &RawUserProfilePhoto) -> Option<i32> {
        match raw {
            RawUserProfilePhoto::UserProfilePhoto { dc_id, .. } => Some(*dc_id),
            RawUserProfilePhoto::UserProfilePhotoEmpty => None,
        }
    }

    /// DC of a raw chat photo.
    #[must_use]
    pub fn dc_id_of_chat_photo(raw: &RawChatPhoto) -> Option<i32> {
        match raw {
            RawChatPhoto::ChatPhoto { dc_id, .. } => Some(*dc_id),
            RawChatPhoto::ChatPhotoEmpty => None,
        }
    }
}

/// Chat permissions, Kurigram's `ChatPermissions`: the inverse of the
/// raw denied rights. Flags Kurigram does not expose are kept so raw
/// conversion drops nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ChatPermissions {
    pub can_send_messages: bool,
    pub can_send_audios: bool,
    pub can_send_documents: bool,
    pub can_send_photos: bool,
    pub can_send_videos: bool,
    pub can_send_video_notes: bool,
    pub can_send_voice_notes: bool,
    pub can_send_polls: bool,
    pub can_send_other_messages: bool,
    pub can_add_web_page_previews: bool,
    pub can_react_to_messages: bool,
    pub can_edit_tag: bool,
    pub can_change_info: bool,
    pub can_invite_users: bool,
    pub can_pin_messages: bool,
    pub can_manage_topics: bool,
    // Raw denied flags Kurigram does not name, preserved for roundtrip.
    pub denied_view_messages: bool,
    pub denied_send_media: bool,
    pub denied_send_plain: bool,
    pub denied_manage_linked_peers: bool,
    pub denied_send_stickers: bool,
    pub denied_send_gifs: bool,
    pub denied_send_games: bool,
    pub denied_send_inline: bool,
    pub until_date: i32,
}

impl ChatPermissions {
    #[must_use]
    pub fn from_raw(raw: &RawBannedRights) -> Self {
        match *raw {
            RawBannedRights::ChatBannedRights {
                view_messages,
                send_messages,
                send_media,
                send_stickers,
                send_gifs,
                send_games,
                send_inline,
                embed_links,
                send_polls,
                change_info,
                invite_users,
                pin_messages,
                manage_topics,
                send_photos,
                send_videos,
                send_roundvideos,
                send_audios,
                send_voices,
                send_docs,
                send_plain,
                edit_rank,
                send_reactions,
                manage_linked_peers,
                until_date,
            } => Self {
                can_send_messages: !send_messages,
                can_send_audios: !send_audios,
                can_send_documents: !send_docs,
                can_send_photos: !send_photos,
                can_send_videos: !send_videos,
                can_send_video_notes: !send_roundvideos,
                can_send_voice_notes: !send_voices,
                can_send_polls: !send_polls,
                can_send_other_messages: !send_stickers
                    || !send_gifs
                    || !send_games
                    || !send_inline,
                can_add_web_page_previews: !embed_links,
                can_react_to_messages: !send_reactions,
                can_edit_tag: !edit_rank,
                can_change_info: !change_info,
                can_invite_users: !invite_users,
                can_pin_messages: !pin_messages,
                can_manage_topics: !manage_topics,
                denied_view_messages: view_messages,
                denied_send_media: send_media,
                denied_send_plain: send_plain,
                denied_manage_linked_peers: manage_linked_peers,
                denied_send_stickers: send_stickers,
                denied_send_gifs: send_gifs,
                denied_send_games: send_games,
                denied_send_inline: send_inline,
                until_date,
            },
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBannedRights {
        RawBannedRights::ChatBannedRights {
            view_messages: self.denied_view_messages,
            send_messages: !self.can_send_messages,
            send_media: self.denied_send_media,
            send_stickers: self.denied_send_stickers,
            send_gifs: self.denied_send_gifs,
            send_games: self.denied_send_games,
            send_inline: self.denied_send_inline,
            embed_links: !self.can_add_web_page_previews,
            send_polls: !self.can_send_polls,
            change_info: !self.can_change_info,
            invite_users: !self.can_invite_users,
            pin_messages: !self.can_pin_messages,
            manage_topics: !self.can_manage_topics,
            send_photos: !self.can_send_photos,
            send_videos: !self.can_send_videos,
            send_roundvideos: !self.can_send_video_notes,
            send_audios: !self.can_send_audios,
            send_voices: !self.can_send_voice_notes,
            send_docs: !self.can_send_documents,
            send_plain: self.denied_send_plain,
            edit_rank: !self.can_edit_tag,
            send_reactions: !self.can_react_to_messages,
            manage_linked_peers: self.denied_manage_linked_peers,
            until_date: self.until_date,
        }
    }
}

/// Administrator rights, Kurigram's `ChatAdministratorRights`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ChatAdministratorRights {
    pub is_anonymous: bool,
    pub can_manage_chat: bool,
    pub can_delete_messages: bool,
    pub can_manage_video_chats: bool,
    pub can_restrict_members: bool,
    pub can_promote_members: bool,
    pub can_change_info: bool,
    pub can_invite_users: bool,
    pub can_post_stories: bool,
    pub can_edit_stories: bool,
    pub can_delete_stories: bool,
    pub can_post_messages: bool,
    pub can_edit_messages: bool,
    pub can_pin_messages: bool,
    pub can_manage_topics: bool,
    pub can_manage_direct_messages: bool,
    pub can_manage_tags: bool,
    pub can_send_welcome_messages: bool,
    // Raw flag Kurigram does not name, preserved for roundtrip.
    pub manage_linked_peers: bool,
}

impl ChatAdministratorRights {
    #[must_use]
    pub fn from_raw(raw: &RawAdminRights) -> Self {
        match *raw {
            RawAdminRights::ChatAdminRights {
                change_info,
                post_messages,
                edit_messages,
                delete_messages,
                ban_users,
                invite_users,
                pin_messages,
                add_admins,
                anonymous,
                manage_call,
                other,
                manage_topics,
                post_stories,
                edit_stories,
                delete_stories,
                manage_direct_messages,
                manage_ranks,
                manage_linked_peers,
                manage_welcome_messages,
            } => Self {
                is_anonymous: anonymous,
                can_manage_chat: other,
                can_delete_messages: delete_messages,
                can_manage_video_chats: manage_call,
                can_restrict_members: ban_users,
                can_promote_members: add_admins,
                can_change_info: change_info,
                can_invite_users: invite_users,
                can_post_stories: post_stories,
                can_edit_stories: edit_stories,
                can_delete_stories: delete_stories,
                can_post_messages: post_messages,
                can_edit_messages: edit_messages,
                can_pin_messages: pin_messages,
                can_manage_topics: manage_topics,
                can_manage_direct_messages: manage_direct_messages,
                can_manage_tags: manage_ranks,
                can_send_welcome_messages: manage_welcome_messages,
                manage_linked_peers,
            },
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawAdminRights {
        RawAdminRights::ChatAdminRights {
            change_info: self.can_change_info,
            post_messages: self.can_post_messages,
            edit_messages: self.can_edit_messages,
            delete_messages: self.can_delete_messages,
            ban_users: self.can_restrict_members,
            invite_users: self.can_invite_users,
            pin_messages: self.can_pin_messages,
            add_admins: self.can_promote_members,
            anonymous: self.is_anonymous,
            manage_call: self.can_manage_video_chats,
            other: self.can_manage_chat,
            manage_topics: self.can_manage_topics,
            post_stories: self.can_post_stories,
            edit_stories: self.can_edit_stories,
            delete_stories: self.can_delete_stories,
            manage_direct_messages: self.can_manage_direct_messages,
            manage_ranks: self.can_manage_tags,
            manage_linked_peers: self.manage_linked_peers,
            manage_welcome_messages: self.can_send_welcome_messages,
        }
    }
}

/// Which raw constructor a [`Chat`] came from, so `to_raw` can return
/// the same shape.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatRaw {
    User(Box<RawUser>),
    Chat(Box<RawChat>),
}

/// A chat, Kurigram's `Chat` core surface.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Chat {
    pub id: i64,
    pub chat_type: ChatType,
    pub is_forum: bool,
    pub is_direct_messages: bool,
    pub is_min: bool,
    pub is_restricted: bool,
    pub is_creator: bool,
    pub is_admin: Option<bool>,
    pub is_deactivated: bool,
    pub is_support: bool,
    pub is_stories_hidden: bool,
    pub is_stories_unavailable: bool,
    pub is_business_bot: bool,
    pub is_banned: bool,
    pub is_call_active: bool,
    pub is_call_not_empty: bool,
    pub verification_status: Option<VerificationStatus>,
    pub title: Option<String>,
    pub username: Option<String>,
    pub usernames: Option<Vec<Username>>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub photo: Option<ChatPhoto>,
    pub show_message_sender_name: bool,
    pub sign_messages: bool,
    pub emoji_status: Option<EmojiStatus>,
    pub dc_id: Option<i32>,
    pub has_protected_content: bool,
    pub has_automatic_translation: bool,
    pub has_forum_tabs: bool,
    pub has_forum_sidebar: bool,
    pub has_direct_messages_group: bool,
    pub members_count: Option<i32>,
    pub restrictions: Option<Vec<Restriction>>,
    pub permissions: Option<ChatPermissions>,
    pub level: Option<i32>,
    pub accent_color_id: Option<i32>,
    pub background_custom_emoji_id: Option<String>,
    pub profile_accent_color_id: Option<i32>,
    pub profile_background_custom_emoji_id: Option<String>,
    pub subscription_until_date: Option<i32>,
    pub banned_until_date: Option<i32>,
    pub paid_message_star_count: Option<i64>,
    pub can_manage_bots: bool,
    pub community_id: Option<i64>,
    /// Whole raw constructor as received, Kurigram's `chat.raw`.
    pub raw: Option<ChatRaw>,
}

impl Chat {
    fn empty(id: i64, chat_type: ChatType) -> Self {
        Self {
            id,
            chat_type,
            is_forum: false,
            is_direct_messages: false,
            is_min: false,
            is_restricted: false,
            is_creator: false,
            is_admin: None,
            is_deactivated: false,
            is_support: false,
            is_stories_hidden: false,
            is_stories_unavailable: false,
            is_business_bot: false,
            is_banned: false,
            is_call_active: false,
            is_call_not_empty: false,
            verification_status: None,
            title: None,
            username: None,
            usernames: None,
            first_name: None,
            last_name: None,
            photo: None,
            show_message_sender_name: false,
            sign_messages: false,
            emoji_status: None,
            dc_id: None,
            has_protected_content: false,
            has_automatic_translation: false,
            has_forum_tabs: false,
            has_forum_sidebar: false,
            has_direct_messages_group: false,
            members_count: None,
            restrictions: None,
            permissions: None,
            level: None,
            accent_color_id: None,
            background_custom_emoji_id: None,
            profile_accent_color_id: None,
            profile_background_custom_emoji_id: None,
            subscription_until_date: None,
            banned_until_date: None,
            paid_message_star_count: None,
            can_manage_bots: false,
            community_id: None,
            raw: None,
        }
    }

    /// Parse a private/bot chat from a raw user, Kurigram's
    /// `_parse_user_chat`. `UserEmpty` yields `None`.
    #[must_use]
    pub fn from_raw_user(raw: RawUser) -> Option<Self> {
        let user = crate::types::user::User::from_raw(raw.clone())?;
        let mut chat = Self::empty(
            user.id,
            if user.is_bot {
                ChatType::Bot
            } else {
                ChatType::Private
            },
        );
        chat.is_restricted = user.is_restricted;
        chat.is_support = user.is_support;
        chat.is_stories_hidden = user.is_stories_hidden;
        chat.is_stories_unavailable = user.is_stories_unavailable;
        chat.is_business_bot = user.can_connect_to_business;
        chat.verification_status = user.verification_status;
        chat.username = user.username;
        chat.usernames = user.usernames;
        chat.first_name = user.first_name;
        chat.last_name = user.last_name;
        chat.photo = user.photo;
        chat.restrictions = user.restrictions;
        chat.dc_id = user.dc_id;
        chat.emoji_status = user.emoji_status;
        chat.accent_color_id = user.accent_color_id;
        chat.background_custom_emoji_id = user.background_custom_emoji_id;
        chat.profile_accent_color_id = user.profile_accent_color_id;
        chat.profile_background_custom_emoji_id = user.profile_background_custom_emoji_id;
        chat.paid_message_star_count = user.paid_message_star_count;
        chat.can_manage_bots = user.can_manage_bots;
        chat.community_id = user.community_id.map(|id| ZERO_CHANNEL_ID - id);
        chat.raw = Some(ChatRaw::User(Box::new(raw)));
        Some(chat)
    }

    /// Parse a basic group, supergroup, or channel from a raw chat,
    /// Kurigram's `_parse_chat_chat` and `_parse_channel_chat`.
    /// `ChatEmpty` yields `None`.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn from_raw_chat(raw: RawChat) -> Option<Self> {
        match &raw {
            // Community is its own Kurigram type, landed in a later
            // batch; it is not squeezed into Chat here.
            RawChat::ChatEmpty { .. }
            | RawChat::CommunityForbidden { .. }
            | RawChat::Community { .. } => None,
            RawChat::ChatForbidden { id, title } => {
                let mut chat = Self::empty(-id, ChatType::Group);
                chat.title = Some(title.clone());
                chat.is_banned = true;
                chat.raw = Some(ChatRaw::Chat(Box::new(raw)));
                Some(chat)
            }
            RawChat::Chat {
                creator,
                deactivated,
                call_active,
                call_not_empty,
                noforwards,
                id,
                title,
                photo,
                participants_count,
                admin_rights,
                default_banned_rights,
                ..
            } => {
                let peer_id = -id;
                let mut chat = Self::empty(peer_id, ChatType::Group);
                chat.title = Some(title.clone());
                chat.is_creator = *creator;
                chat.is_admin = admin_rights.as_ref().map(|_| true);
                chat.is_deactivated = *deactivated;
                chat.is_call_active = *call_active;
                chat.is_call_not_empty = *call_not_empty;
                chat.dc_id = ChatPhoto::dc_id_of_chat_photo(photo);
                chat.photo = ChatPhoto::from_chat_photo((**photo).clone(), peer_id, 0);
                chat.permissions = default_banned_rights
                    .as_ref()
                    .map(|rights| ChatPermissions::from_raw(rights));
                chat.members_count = Some(*participants_count);
                chat.has_protected_content = *noforwards;
                chat.raw = Some(ChatRaw::Chat(Box::new(raw)));
                Some(chat)
            }
            RawChat::ChannelForbidden {
                broadcast: _,
                megagroup,
                monoforum,
                id,
                title,
                until_date,
                ..
            } => {
                let chat_type = if *monoforum {
                    ChatType::Direct
                } else if *megagroup {
                    ChatType::Supergroup
                } else {
                    ChatType::Channel
                };
                let mut chat = Self::empty(ZERO_CHANNEL_ID - id, chat_type);
                chat.title = Some(title.clone());
                chat.is_banned = true;
                chat.banned_until_date = *until_date;
                chat.raw = Some(ChatRaw::Chat(Box::new(raw)));
                Some(chat)
            }
            RawChat::Channel {
                creator,
                broadcast: _,
                verified,
                megagroup,
                restricted,
                signatures,
                min,
                scam,
                call_active,
                call_not_empty,
                fake,
                noforwards,
                forum,
                stories_hidden,
                stories_unavailable,
                signature_profiles,
                autotranslation,
                broadcast_messages_allowed,
                monoforum,
                forum_tabs,
                forum_sidebar,
                id,
                access_hash,
                title,
                username,
                photo,
                restriction_reason,
                admin_rights,
                default_banned_rights,
                participants_count,
                usernames,
                color,
                profile_color,
                emoji_status,
                level,
                subscription_until_date,
                bot_verification_icon,
                send_paid_messages_stars,
                linked_community_id,
                ..
            } => {
                let peer_id = ZERO_CHANNEL_ID - id;
                let chat_type = if *monoforum {
                    ChatType::Direct
                } else if *forum {
                    ChatType::Forum
                } else if *megagroup {
                    ChatType::Supergroup
                } else {
                    ChatType::Channel
                };
                let (accent_color_id, background_custom_emoji_id) =
                    parse_peer_color(color.as_deref());
                let (profile_accent_color_id, profile_background_custom_emoji_id) =
                    parse_peer_color(profile_color.as_deref());
                let usernames: Vec<Username> = usernames
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|u| Username::from_raw(*u))
                    .collect();
                let restrictions: Vec<Restriction> = restriction_reason
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| Restriction::from_raw(*r))
                    .collect();
                let mut chat = Self::empty(peer_id, chat_type);
                chat.is_forum = *forum;
                chat.is_direct_messages = *monoforum;
                chat.is_min = *min;
                chat.is_restricted = *restricted;
                chat.is_creator = *creator;
                chat.is_admin = admin_rights.as_ref().map(|_| true);
                chat.is_stories_hidden = *stories_hidden;
                chat.is_stories_unavailable = *stories_unavailable;
                chat.is_call_active = *call_active;
                chat.is_call_not_empty = *call_not_empty;
                chat.verification_status = Some(VerificationStatus::new(
                    *verified,
                    *scam,
                    *fake,
                    *bot_verification_icon,
                ));
                chat.title = Some(title.clone());
                chat.username = username
                    .clone()
                    .or_else(|| usernames.first().map(|u| u.username.clone()));
                chat.usernames = (!usernames.is_empty()).then_some(usernames);
                chat.dc_id = ChatPhoto::dc_id_of_chat_photo(photo);
                chat.photo = ChatPhoto::from_chat_photo(
                    (**photo).clone(),
                    peer_id,
                    access_hash.unwrap_or_default(),
                );
                chat.show_message_sender_name = *signature_profiles;
                chat.sign_messages = *signatures;
                chat.restrictions = (!restrictions.is_empty()).then_some(restrictions);
                chat.permissions = default_banned_rights
                    .as_ref()
                    .map(|rights| ChatPermissions::from_raw(rights));
                chat.members_count = *participants_count;
                chat.emoji_status = emoji_status.clone().and_then(|e| EmojiStatus::from_raw(*e));
                chat.has_protected_content = *noforwards;
                chat.level = *level;
                chat.accent_color_id = accent_color_id;
                chat.background_custom_emoji_id = background_custom_emoji_id;
                chat.profile_accent_color_id = profile_accent_color_id;
                chat.profile_background_custom_emoji_id = profile_background_custom_emoji_id;
                chat.subscription_until_date = *subscription_until_date;
                chat.paid_message_star_count = *send_paid_messages_stars;
                chat.has_automatic_translation = *autotranslation;
                chat.has_forum_tabs = *forum_tabs;
                chat.has_forum_sidebar = *forum_sidebar;
                chat.has_direct_messages_group = *broadcast_messages_allowed;
                chat.community_id = linked_community_id.map(|id| ZERO_CHANNEL_ID - id);
                chat.raw = Some(ChatRaw::Chat(Box::new(raw)));
                Some(chat)
            }
        }
    }

    /// Convert back to the raw chat constructor as received. A chat
    /// built by hand has no raw form in this batch and yields `None`
    /// rather than an invented constructor.
    #[must_use]
    pub fn to_raw_chat(&self) -> Option<RawChat> {
        match &self.raw {
            Some(ChatRaw::Chat(raw)) => Some((**raw).clone()),
            _ => None,
        }
    }

    /// Convert back to the raw user constructor as received.
    #[must_use]
    pub fn to_raw_user(&self) -> Option<RawUser> {
        match &self.raw {
            Some(ChatRaw::User(raw)) => Some((**raw).clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::ChatPhoto as RawPhoto;

    fn banned() -> RawBannedRights {
        RawBannedRights::ChatBannedRights {
            view_messages: true,
            send_messages: true,
            send_media: false,
            send_stickers: true,
            send_gifs: false,
            send_games: true,
            send_inline: true,
            embed_links: true,
            send_polls: false,
            change_info: true,
            invite_users: false,
            pin_messages: true,
            manage_topics: false,
            send_photos: true,
            send_videos: false,
            send_roundvideos: true,
            send_audios: false,
            send_voices: true,
            send_docs: false,
            send_plain: true,
            edit_rank: false,
            send_reactions: true,
            manage_linked_peers: true,
            until_date: 1234,
        }
    }

    #[test]
    fn permissions_roundtrip_drops_no_flag() {
        let raw = banned();
        let permissions = ChatPermissions::from_raw(&raw);
        assert!(!permissions.can_send_messages);
        assert!(permissions.can_send_audios);
        assert!(permissions.can_send_other_messages); // gifs allowed
        assert_eq!(permissions.to_raw(), raw);
    }

    #[test]
    fn admin_rights_roundtrip() {
        let raw = RawAdminRights::ChatAdminRights {
            change_info: true,
            post_messages: false,
            edit_messages: true,
            delete_messages: true,
            ban_users: false,
            invite_users: true,
            pin_messages: false,
            add_admins: true,
            anonymous: false,
            manage_call: true,
            other: true,
            manage_topics: false,
            post_stories: true,
            edit_stories: false,
            delete_stories: true,
            manage_direct_messages: false,
            manage_ranks: true,
            manage_linked_peers: true,
            manage_welcome_messages: false,
        };
        let rights = ChatAdministratorRights::from_raw(&raw);
        assert!(rights.can_manage_chat && rights.can_manage_tags);
        assert_eq!(rights.to_raw(), raw);
    }

    #[test]
    fn channel_chat_roundtrip_and_id() {
        let raw = RawChat::Channel {
            creator: true,
            left: false,
            broadcast: false,
            verified: true,
            megagroup: true,
            restricted: false,
            signatures: true,
            min: false,
            scam: false,
            has_link: true,
            has_geo: false,
            slowmode_enabled: false,
            call_active: false,
            call_not_empty: false,
            fake: false,
            gigagroup: false,
            noforwards: true,
            join_to_send: false,
            join_request: false,
            forum: false,
            stories_hidden: false,
            stories_hidden_min: false,
            stories_unavailable: false,
            signature_profiles: true,
            autotranslation: false,
            broadcast_messages_allowed: false,
            monoforum: false,
            forum_tabs: false,
            in_news: false,
            forum_sidebar: false,
            id: 1_234_567_890,
            access_hash: Some(42),
            title: "mgngram".to_owned(),
            username: Some("mgngram".to_owned()),
            photo: Box::new(RawPhoto::ChatPhoto {
                has_video: false,
                photo_id: 777,
                stripped_thumb: None,
                dc_id: 2,
            }),
            date: 1_700_000_000,
            restriction_reason: None,
            admin_rights: None,
            banned_rights: None,
            default_banned_rights: Some(Box::new(banned())),
            participants_count: Some(10),
            usernames: None,
            stories_max_id: None,
            color: None,
            profile_color: None,
            emoji_status: None,
            level: Some(3),
            subscription_until_date: None,
            bot_verification_icon: None,
            send_paid_messages_stars: None,
            linked_monoforum_id: None,
            linked_community_id: None,
            pinned_msg_id: Some(9),
        };
        let chat = Chat::from_raw_chat(raw.clone()).unwrap();
        assert_eq!(chat.id, ZERO_CHANNEL_ID - 1_234_567_890);
        assert_eq!(chat.chat_type, ChatType::Supergroup);
        assert_eq!(chat.title.as_deref(), Some("mgngram"));
        assert_eq!(chat.dc_id, Some(2));
        assert!(chat.photo.is_some());
        assert!(chat.permissions.is_some());
        assert_eq!(chat.to_raw_chat(), Some(raw));
    }

    #[test]
    fn forbidden_and_empty_chats() {
        assert!(Chat::from_raw_chat(RawChat::ChatEmpty { id: 1 }).is_none());
        let chat = Chat::from_raw_chat(RawChat::ChatForbidden {
            id: 5,
            title: "gone".to_owned(),
        })
        .unwrap();
        assert_eq!(chat.id, -5);
        assert!(chat.is_banned);
    }
}
