//! Bot types, Kurigram's `types/bots_and_keyboards` slice:
//! [`BotCommand`], the `BotCommandScope*` family, the `MenuButton*`
//! family and [`CallbackQuery`].
//!
//! Kurigram models each scope and menu button as its own class with a
//! `type` string; Rust carries them as enum variants and
//! `type_str()` returns Kurigram's exact string. Scope variants that
//! name a chat or a member keep the raw `InputPeer`/`InputUser` whole:
//! resolving a chat id to an input peer (with its access hash) is the
//! client layer's job, and no access hash is ever invented here.
//! Bound methods (`CallbackQuery::answer` and friends) land with the
//! methods phase.

use crate::types::{Message, User, WebAppInfo};
use mgngram_tl::generated::types::{
    BotCommand as RawBotCommand, BotCommandScope as RawBotCommandScope,
    BotMenuButton as RawBotMenuButton, InputBotInlineMessageID as RawInlineMessageId,
    InputPeer as RawInputPeer, InputUser as RawInputUser, Update as RawUpdate, User as RawUser,
};

/// A bot command, Kurigram's `BotCommand`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BotCommand {
    pub command: String,
    pub description: String,
    /// True when the command sends an ephemeral message. Kurigram's
    /// `read` surfaces the raw flag as `False` when absent, so a
    /// parsed command carries `Some(false)`, never an invented value.
    pub is_ephemeral: Option<bool>,
}

impl BotCommand {
    #[must_use]
    pub fn new(command: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            description: description.into(),
            is_ephemeral: None,
        }
    }

    /// Kurigram's `BotCommand.read`.
    #[must_use]
    pub fn from_raw(raw: &RawBotCommand) -> Self {
        let RawBotCommand::BotCommand {
            ephemeral,
            command,
            description,
        } = raw;
        Self {
            command: command.clone(),
            description: description.clone(),
            is_ephemeral: Some(*ephemeral),
        }
    }

    /// Kurigram's `BotCommand.write`.
    #[must_use]
    pub fn to_raw(&self) -> RawBotCommand {
        RawBotCommand::BotCommand {
            ephemeral: self.is_ephemeral.unwrap_or(false),
            command: self.command.clone(),
            description: self.description.clone(),
        }
    }
}

/// Scope of bot commands, Kurigram's `BotCommandScope` family:
/// `BotCommandScopeDefault`, `BotCommandScopeAllPrivateChats`,
/// `BotCommandScopeAllGroupChats`,
/// `BotCommandScopeAllChatAdministrators`, `BotCommandScopeChat`,
/// `BotCommandScopeChatAdministrators` and
/// `BotCommandScopeChatMember`.
#[derive(Debug, Clone, PartialEq)]
pub enum BotCommandScope {
    Default,
    AllPrivateChats,
    AllGroupChats,
    AllChatAdministrators,
    Chat {
        peer: Box<RawInputPeer>,
    },
    ChatAdministrators {
        peer: Box<RawInputPeer>,
    },
    ChatMember {
        peer: Box<RawInputPeer>,
        user: Box<RawInputUser>,
    },
}

impl BotCommandScope {
    /// Kurigram's `type` string for this scope.
    #[must_use]
    pub fn type_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AllPrivateChats => "all_private_chats",
            Self::AllGroupChats => "all_group_chats",
            Self::AllChatAdministrators => "all_chat_administrators",
            Self::Chat { .. } => "chat",
            Self::ChatAdministrators { .. } => "chat_administrators",
            Self::ChatMember { .. } => "chat_member",
        }
    }

    #[must_use]
    pub fn from_raw(raw: &RawBotCommandScope) -> Self {
        match raw {
            RawBotCommandScope::BotCommandScopeDefault => Self::Default,
            RawBotCommandScope::BotCommandScopeUsers => Self::AllPrivateChats,
            RawBotCommandScope::BotCommandScopeChats => Self::AllGroupChats,
            RawBotCommandScope::BotCommandScopeChatAdmins => Self::AllChatAdministrators,
            RawBotCommandScope::BotCommandScopePeer { peer } => Self::Chat { peer: peer.clone() },
            RawBotCommandScope::BotCommandScopePeerAdmins { peer } => {
                Self::ChatAdministrators { peer: peer.clone() }
            }
            RawBotCommandScope::BotCommandScopePeerUser { peer, user_id } => Self::ChatMember {
                peer: peer.clone(),
                user: user_id.clone(),
            },
        }
    }

    /// Kurigram's `write`, with the peer already resolved by the
    /// client layer and carried in the variant.
    #[must_use]
    pub fn to_raw(&self) -> RawBotCommandScope {
        match self {
            Self::Default => RawBotCommandScope::BotCommandScopeDefault,
            Self::AllPrivateChats => RawBotCommandScope::BotCommandScopeUsers,
            Self::AllGroupChats => RawBotCommandScope::BotCommandScopeChats,
            Self::AllChatAdministrators => RawBotCommandScope::BotCommandScopeChatAdmins,
            Self::Chat { peer } => RawBotCommandScope::BotCommandScopePeer { peer: peer.clone() },
            Self::ChatAdministrators { peer } => {
                RawBotCommandScope::BotCommandScopePeerAdmins { peer: peer.clone() }
            }
            Self::ChatMember { peer, user } => RawBotCommandScope::BotCommandScopePeerUser {
                peer: peer.clone(),
                user_id: user.clone(),
            },
        }
    }
}

/// The bot menu button, Kurigram's `MenuButton` family:
/// `MenuButtonDefault`, `MenuButtonCommands` and `MenuButtonWebApp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuButton {
    Default,
    Commands,
    WebApp { text: String, web_app: WebAppInfo },
}

impl MenuButton {
    /// Kurigram's `type` string for this button.
    #[must_use]
    pub fn type_str(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Commands => "commands",
            Self::WebApp { .. } => "web_app",
        }
    }

    #[must_use]
    pub fn from_raw(raw: &RawBotMenuButton) -> Self {
        match raw {
            RawBotMenuButton::BotMenuButtonDefault => Self::Default,
            RawBotMenuButton::BotMenuButtonCommands => Self::Commands,
            RawBotMenuButton::BotMenuButton { text, url } => Self::WebApp {
                text: text.clone(),
                web_app: WebAppInfo { url: url.clone() },
            },
        }
    }

    /// Kurigram's `write`.
    #[must_use]
    pub fn to_raw(&self) -> RawBotMenuButton {
        match self {
            Self::Default => RawBotMenuButton::BotMenuButtonDefault,
            Self::Commands => RawBotMenuButton::BotMenuButtonCommands,
            Self::WebApp { text, web_app } => RawBotMenuButton::BotMenuButton {
                text: text.clone(),
                url: web_app.url.clone(),
            },
        }
    }
}

/// Callback button data: Kurigram decodes it to text when it can and
/// keeps the exact bytes otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackData {
    Text(String),
    Bytes(Vec<u8>),
}

fn parse_data(data: Option<&Vec<u8>>) -> Option<CallbackData> {
    let data = data?;
    if data.is_empty() {
        // Kurigram only attempts the decode for non-empty data and
        // leaves empty bytes as bytes.
        return Some(CallbackData::Bytes(Vec::new()));
    }
    Some(match std::str::from_utf8(data) {
        Ok(text) => CallbackData::Text(text.to_owned()),
        Err(_) => CallbackData::Bytes(data.clone()),
    })
}

fn pack_inline_message_id(raw: &RawInlineMessageId) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    // Kurigram's `pack_inline_message_id`: little-endian struct,
    // urlsafe base64 without padding.
    let mut bytes = Vec::with_capacity(28);
    match raw {
        RawInlineMessageId::InputBotInlineMessageID {
            dc_id,
            id,
            access_hash,
        } => {
            bytes.extend_from_slice(&dc_id.to_le_bytes());
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&access_hash.to_le_bytes());
        }
        RawInlineMessageId::InputBotInlineMessageID64 {
            dc_id,
            owner_id,
            id,
            access_hash,
        } => {
            bytes.extend_from_slice(&dc_id.to_le_bytes());
            bytes.extend_from_slice(&owner_id.to_le_bytes());
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&access_hash.to_le_bytes());
        }
    }
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

/// An incoming callback query, Kurigram's `CallbackQuery`. The whole
/// raw update is preserved; `message` is filled only where the
/// constructor itself carries the message (business and ephemeral
/// queries), because resolving a plain query's message needs the
/// client cache or a fetch, exactly as in Kurigram's `_parse`.
#[derive(Debug, Clone, PartialEq)]
pub struct CallbackQuery {
    /// Unique identifier for this query, as text.
    pub id: String,
    /// Sender, resolved from the users list; `None` when absent.
    pub from_user: Option<User>,
    pub from_user_id: i64,
    pub chat_instance: Option<String>,
    pub message: Option<Message>,
    pub inline_message_id: Option<String>,
    pub data: Option<CallbackData>,
    pub game_short_name: Option<String>,
    /// Whole raw update constructor as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl CallbackQuery {
    /// Parse one of the four callback-query update constructors;
    /// any other update yields `None`.
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let resolve_user = |user_id: i64| {
            users
                .iter()
                .find(|user| matches!(&***user, RawUser::User { id, .. } if *id == user_id))
                .and_then(|user| User::from_raw((**user).clone()))
        };
        let mut query = Self {
            id: String::new(),
            from_user: None,
            from_user_id: 0,
            chat_instance: None,
            message: None,
            inline_message_id: None,
            data: None,
            game_short_name: None,
            raw: Some(Box::new(raw.clone())),
        };
        match raw {
            RawUpdate::UpdateBotCallbackQuery {
                query_id,
                user_id,
                chat_instance,
                data,
                game_short_name,
                ..
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.from_user = resolve_user(*user_id);
                query.chat_instance = Some(chat_instance.to_string());
                query.data = parse_data(data.as_ref());
                query.game_short_name.clone_from(game_short_name);
            }
            RawUpdate::UpdateInlineBotCallbackQuery {
                query_id,
                user_id,
                msg_id,
                chat_instance,
                data,
                game_short_name,
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.from_user = resolve_user(*user_id);
                query.chat_instance = Some(chat_instance.to_string());
                query.inline_message_id = Some(pack_inline_message_id(msg_id));
                query.data = parse_data(data.as_ref());
                query.game_short_name.clone_from(game_short_name);
            }
            RawUpdate::UpdateBusinessBotCallbackQuery {
                query_id,
                user_id,
                message,
                chat_instance,
                data,
                ..
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.from_user = resolve_user(*user_id);
                query.chat_instance = Some(chat_instance.to_string());
                query.message = Some(Message::from_raw((**message).clone(), None, None, None));
                query.data = parse_data(data.as_ref());
            }
            RawUpdate::UpdateEphemeralBotCallbackQuery {
                query_id,
                user_id,
                data,
                chat_instance,
                message,
                ..
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.from_user = resolve_user(*user_id);
                query.chat_instance = chat_instance.map(|value| value.to_string());
                query.message = Some(Message::from_ephemeral_raw(
                    (**message).clone(),
                    None,
                    None,
                    None,
                    None,
                ));
                query.data = parse_data(Some(data));
            }
            _ => return None,
        }
        Some(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        EphemeralMessage as RawEphemeralMessage, Message as RawMessage, Peer as RawPeer,
    };

    #[test]
    fn bot_command_roundtrip() {
        let raw = RawBotCommand::BotCommand {
            ephemeral: true,
            command: "start".to_owned(),
            description: "Start".to_owned(),
        };
        let parsed = BotCommand::from_raw(&raw);
        assert_eq!(parsed.is_ephemeral, Some(true));
        assert_eq!(parsed.to_raw(), raw);
        let plain = BotCommand::new("help", "Help");
        assert_eq!(plain.is_ephemeral, None);
        assert_eq!(
            BotCommand::from_raw(&plain.to_raw()).is_ephemeral,
            Some(false)
        );
    }

    #[test]
    fn scopes_roundtrip_with_kurigram_type_strings() {
        let peer = Box::new(RawInputPeer::InputPeerChat { chat_id: 42 });
        let user = Box::new(RawInputUser::InputUser {
            user_id: 7,
            access_hash: 9,
        });
        let cases = [
            (BotCommandScope::Default, "default"),
            (BotCommandScope::AllPrivateChats, "all_private_chats"),
            (BotCommandScope::AllGroupChats, "all_group_chats"),
            (
                BotCommandScope::AllChatAdministrators,
                "all_chat_administrators",
            ),
            (BotCommandScope::Chat { peer: peer.clone() }, "chat"),
            (
                BotCommandScope::ChatAdministrators { peer: peer.clone() },
                "chat_administrators",
            ),
            (
                BotCommandScope::ChatMember {
                    peer: peer.clone(),
                    user: user.clone(),
                },
                "chat_member",
            ),
        ];
        for (scope, type_str) in cases {
            assert_eq!(scope.type_str(), type_str);
            assert_eq!(BotCommandScope::from_raw(&scope.to_raw()), scope);
        }
    }

    #[test]
    fn menu_buttons_roundtrip_with_kurigram_type_strings() {
        let cases = [
            (MenuButton::Default, "default"),
            (MenuButton::Commands, "commands"),
            (
                MenuButton::WebApp {
                    text: "Open".to_owned(),
                    web_app: WebAppInfo {
                        url: "https://example.com".to_owned(),
                    },
                },
                "web_app",
            ),
        ];
        for (button, type_str) in cases {
            assert_eq!(button.type_str(), type_str);
            assert_eq!(MenuButton::from_raw(&button.to_raw()), button);
        }
    }

    #[test]
    fn callback_query_plain_and_inline_parse() {
        let plain = RawUpdate::UpdateBotCallbackQuery {
            query_id: 123,
            user_id: 7,
            peer: Box::new(RawPeer::PeerUser { user_id: 7 }),
            msg_id: 55,
            chat_instance: 999,
            data: Some(vec![0xff, 0xfe]),
            game_short_name: None,
        };
        let parsed = CallbackQuery::from_raw(&plain, &[]).expect("plain query");
        assert_eq!(parsed.id, "123");
        assert_eq!(parsed.from_user_id, 7);
        assert_eq!(parsed.from_user, None);
        assert_eq!(parsed.chat_instance.as_deref(), Some("999"));
        assert_eq!(parsed.data, Some(CallbackData::Bytes(vec![0xff, 0xfe])));
        assert_eq!(parsed.message, None);
        assert_eq!(parsed.raw.as_deref(), Some(&plain));

        let inline = RawUpdate::UpdateInlineBotCallbackQuery {
            query_id: 124,
            user_id: 7,
            msg_id: Box::new(RawInlineMessageId::InputBotInlineMessageID {
                dc_id: 2,
                id: 3,
                access_hash: 4,
            }),
            chat_instance: 1000,
            data: Some(b"payload".to_vec()),
            game_short_name: Some("game".to_owned()),
        };
        let parsed = CallbackQuery::from_raw(&inline, &[]).expect("inline query");
        assert_eq!(parsed.data, Some(CallbackData::Text("payload".to_owned())));
        assert_eq!(parsed.game_short_name.as_deref(), Some("game"));
        // struct.pack("<iqq", 2, 3, 4) urlsafe-b64 without padding.
        assert_eq!(
            parsed.inline_message_id.as_deref(),
            Some("AgAAAAMAAAAAAAAABAAAAAAAAAA")
        );
    }

    #[test]
    fn callback_query_business_and_ephemeral_carry_message() {
        let business = RawUpdate::UpdateBusinessBotCallbackQuery {
            query_id: 125,
            user_id: 7,
            connection_id: "conn".to_owned(),
            message: Box::new(RawMessage::MessageEmpty {
                id: 10,
                peer_id: None,
            }),
            reply_to_message: None,
            chat_instance: 1001,
            data: Some(Vec::new()),
        };
        let parsed = CallbackQuery::from_raw(&business, &[]).expect("business query");
        assert_eq!(parsed.message.as_ref().map(|m| m.id), Some(10));
        assert_eq!(parsed.data, Some(CallbackData::Bytes(Vec::new())));

        let ephemeral = RawUpdate::UpdateEphemeralBotCallbackQuery {
            query_id: 126,
            user_id: 7,
            peer: None,
            msg_id: 11,
            data: b"eph".to_vec(),
            chat_instance: None,
            message: Box::new(RawEphemeralMessage::EphemeralMessage {
                out: false,
                welcome_template: false,
                invert_media: false,
                noforwards: false,
                id: 11,
                from_id: Box::new(RawPeer::PeerUser { user_id: 7 }),
                peer_id: None,
                receiver_id: 8,
                top_msg_id: None,
                date: 1_700_000_000,
                message: "hi".to_owned(),
                entities: None,
                media: None,
                reply_markup: None,
                reply_to: None,
                rich_message: None,
                chat_instance: None,
                anchor_msg_id: None,
            }),
        };
        let parsed = CallbackQuery::from_raw(&ephemeral, &[]).expect("ephemeral query");
        assert_eq!(parsed.chat_instance, None);
        assert_eq!(
            parsed.message.as_ref().and_then(|m| m.ephemeral_message_id),
            Some(11)
        );
        assert_eq!(parsed.data, Some(CallbackData::Text("eph".to_owned())));

        let other = RawUpdate::UpdateUserTyping {
            user_id: 7,
            top_msg_id: None,
            action: Box::new(
                mgngram_tl::generated::types::SendMessageAction::SendMessageTypingAction,
            ),
        };
        assert_eq!(CallbackQuery::from_raw(&other, &[]), None);
    }
}
