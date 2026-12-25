//! Bot command, menu button and callback query types, Kurigram's
//! bots-and-keyboards types at `778ab4d`: [`BotCommand`],
//! [`BotCommandScope`] with its seven subclasses, [`MenuButton`]
//! with its three subclasses, and [`CallbackQuery`].
//!
//! Kurigram's scope and menu-button `write` paths resolve peers
//! through the client; here the caller supplies the resolved raw
//! peer/user, exactly as the client layer owns peer resolution, and
//! a missing resolution is a named error instead of an invented
//! access hash. A scope parsed from raw keeps the whole raw
//! constructor, so writing it back is lossless. Callback query data
//! is [`CallbackData`]: Kurigram decodes it to text when it can and
//! keeps the exact bytes when it cannot. The whole raw update is
//! preserved, and bound methods (`answer`, `edit_message_*`) plus the regex
//! `matches` field land with the methods and filters phases.

use crate::storage::get_peer_id;
use crate::types::{Chat, ChatReference, Message, User, WebAppInfo};
use mgngram_tl::generated::types::{
    BotCommand as RawBotCommand, BotCommandScope as RawBotCommandScope,
    BotMenuButton as RawBotMenuButton, Chat as RawChat,
    InputBotInlineMessageID as RawInputBotInlineMessageID, InputPeer as RawInputPeer,
    InputUser as RawInputUser, Message as RawMessage, Peer as RawPeer, Update as RawUpdate,
    User as RawUser,
};

impl From<i64> for ChatReference {
    fn from(id: i64) -> Self {
        Self::Id(id)
    }
}

impl From<&str> for ChatReference {
    fn from(username: &str) -> Self {
        Self::Username(username.to_owned())
    }
}

impl From<String> for ChatReference {
    fn from(username: String) -> Self {
        Self::Username(username)
    }
}

/// A bot command with the standard slash "/" prefix, Kurigram's
/// `BotCommand`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BotCommand {
    /// Text of the command; 1-32 characters, lowercase English
    /// letters, digits and underscores.
    pub command: String,
    /// Description of the command; 1-256 characters.
    pub description: String,
    /// True if the command sends an ephemeral message, seen only by
    /// the sender and the bot. Reading a raw command always yields
    /// `Some`, as Kurigram's `read` does.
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

    /// Kurigram's `BotCommand.write`. An unset `is_ephemeral` writes
    /// the flag absent, exactly as Kurigram passing `None` does.
    #[must_use]
    pub fn to_raw(&self) -> RawBotCommand {
        RawBotCommand::BotCommand {
            ephemeral: self.is_ephemeral.unwrap_or_default(),
            command: self.command.clone(),
            description: self.description.clone(),
        }
    }
}

/// The default scope of bot commands, Kurigram's
/// `BotCommandScopeDefault`. Default commands are used if no
/// commands with a narrower scope are specified for the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BotCommandScopeDefault;

impl BotCommandScopeDefault {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "default";

    #[must_use]
    pub fn to_raw(&self) -> RawBotCommandScope {
        RawBotCommandScope::BotCommandScopeDefault
    }
}

/// Scope covering all private chats, Kurigram's
/// `BotCommandScopeAllPrivateChats`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BotCommandScopeAllPrivateChats;

impl BotCommandScopeAllPrivateChats {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "all_private_chats";

    #[must_use]
    pub fn to_raw(&self) -> RawBotCommandScope {
        RawBotCommandScope::BotCommandScopeUsers
    }
}

/// Scope covering all group and supergroup chats, Kurigram's
/// `BotCommandScopeAllGroupChats`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BotCommandScopeAllGroupChats;

impl BotCommandScopeAllGroupChats {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "all_group_chats";

    #[must_use]
    pub fn to_raw(&self) -> RawBotCommandScope {
        RawBotCommandScope::BotCommandScopeChats
    }
}

/// Scope covering all group and supergroup chat administrators,
/// Kurigram's `BotCommandScopeAllChatAdministrators`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BotCommandScopeAllChatAdministrators;

impl BotCommandScopeAllChatAdministrators {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "all_chat_administrators";

    #[must_use]
    pub fn to_raw(&self) -> RawBotCommandScope {
        RawBotCommandScope::BotCommandScopeChatAdmins
    }
}

/// The chat reference a raw input peer names, when Kurigram's
/// `chat_id` (`int | str`) can name it: a chat, user or channel id,
/// or `"me"` for `InputPeerSelf`, which Kurigram's `resolve_peer`
/// accepts. Empty and from-message peers have no such form.
fn chat_reference_of(peer: &RawInputPeer) -> Option<ChatReference> {
    match peer {
        RawInputPeer::InputPeerSelf => Some(ChatReference::Username("me".to_owned())),
        RawInputPeer::InputPeerChat { chat_id } => Some(ChatReference::Id(-chat_id)),
        RawInputPeer::InputPeerUser { user_id, .. } => Some(ChatReference::Id(*user_id)),
        RawInputPeer::InputPeerChannel { channel_id, .. } => {
            Some(ChatReference::Id(get_peer_id(&RawPeer::PeerChannel {
                channel_id: *channel_id,
            })))
        }
        RawInputPeer::InputPeerEmpty
        | RawInputPeer::InputPeerUserFromMessage { .. }
        | RawInputPeer::InputPeerChannelFromMessage { .. } => None,
    }
}

/// The user reference a raw input user names, when Kurigram's
/// `user_id` (`int | str`) can name it.
fn user_reference_of(user: &RawInputUser) -> Option<ChatReference> {
    match user {
        RawInputUser::InputUserSelf => Some(ChatReference::Username("me".to_owned())),
        RawInputUser::InputUser { user_id, .. } => Some(ChatReference::Id(*user_id)),
        RawInputUser::InputUserEmpty | RawInputUser::InputUserFromMessage { .. } => None,
    }
}

/// Scope covering a specific chat, Kurigram's `BotCommandScopeChat`.
#[derive(Debug, Clone, PartialEq)]
pub struct BotCommandScopeChat {
    /// Target chat id, or username of the target supergroup.
    pub chat_id: ChatReference,
    /// Whole raw constructor as received, when parsed from raw.
    pub raw: Option<Box<RawBotCommandScope>>,
}

impl BotCommandScopeChat {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "chat";

    #[must_use]
    pub fn new(chat_id: impl Into<ChatReference>) -> Self {
        Self {
            chat_id: chat_id.into(),
            raw: None,
        }
    }

    /// Kurigram's `write`: the client resolves `chat_id` to
    /// `resolved_peer` first. A scope parsed from raw writes its
    /// preserved constructor back unchanged.
    ///
    /// # Errors
    /// Returns an error when neither a preserved raw constructor nor
    /// a resolved peer is available; no access hash is invented.
    pub fn to_raw(
        &self,
        resolved_peer: Option<RawInputPeer>,
    ) -> Result<RawBotCommandScope, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        resolved_peer
            .map(|peer| RawBotCommandScope::BotCommandScopePeer {
                peer: Box::new(peer),
            })
            .ok_or_else(|| {
                "BotCommandScopeChat needs a client-resolved peer for chat_id".to_owned()
            })
    }
}

/// Scope covering all administrators of a specific group or
/// supergroup chat, Kurigram's `BotCommandScopeChatAdministrators`.
#[derive(Debug, Clone, PartialEq)]
pub struct BotCommandScopeChatAdministrators {
    /// Target chat id, or username of the target supergroup.
    pub chat_id: ChatReference,
    /// Whole raw constructor as received, when parsed from raw.
    pub raw: Option<Box<RawBotCommandScope>>,
}

impl BotCommandScopeChatAdministrators {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "chat_administrators";

    #[must_use]
    pub fn new(chat_id: impl Into<ChatReference>) -> Self {
        Self {
            chat_id: chat_id.into(),
            raw: None,
        }
    }

    /// Kurigram's `write`, with the client-resolved peer supplied by
    /// the caller.
    ///
    /// # Errors
    /// Returns an error when neither a preserved raw constructor nor
    /// a resolved peer is available; no access hash is invented.
    pub fn to_raw(
        &self,
        resolved_peer: Option<RawInputPeer>,
    ) -> Result<RawBotCommandScope, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        resolved_peer
            .map(|peer| RawBotCommandScope::BotCommandScopePeerAdmins {
                peer: Box::new(peer),
            })
            .ok_or_else(|| {
                "BotCommandScopeChatAdministrators needs a client-resolved peer for chat_id"
                    .to_owned()
            })
    }
}

/// Scope covering a specific member of a group or supergroup chat,
/// Kurigram's `BotCommandScopeChatMember`.
#[derive(Debug, Clone, PartialEq)]
pub struct BotCommandScopeChatMember {
    /// Target chat id, or username of the target supergroup.
    pub chat_id: ChatReference,
    /// Target user id or username.
    pub user_id: ChatReference,
    /// Whole raw constructor as received, when parsed from raw.
    pub raw: Option<Box<RawBotCommandScope>>,
}

impl BotCommandScopeChatMember {
    /// Kurigram's `type` attribute for this scope.
    pub const TYPE: &'static str = "chat_member";

    #[must_use]
    pub fn new(chat_id: impl Into<ChatReference>, user_id: impl Into<ChatReference>) -> Self {
        Self {
            chat_id: chat_id.into(),
            user_id: user_id.into(),
            raw: None,
        }
    }

    /// Kurigram's `write`, with the client-resolved peer and user
    /// supplied by the caller.
    ///
    /// # Errors
    /// Returns an error when neither a preserved raw constructor nor
    /// both resolved values are available; no access hash is
    /// invented.
    pub fn to_raw(
        &self,
        resolved_peer: Option<RawInputPeer>,
        resolved_user: Option<RawInputUser>,
    ) -> Result<RawBotCommandScope, String> {
        if let Some(raw) = &self.raw {
            return Ok((**raw).clone());
        }
        match (resolved_peer, resolved_user) {
            (Some(peer), Some(user_id)) => Ok(RawBotCommandScope::BotCommandScopePeerUser {
                peer: Box::new(peer),
                user_id: Box::new(user_id),
            }),
            _ => Err("BotCommandScopeChatMember needs client-resolved peer and user".to_owned()),
        }
    }
}

/// The scope to which bot commands are applied, Kurigram's
/// `BotCommandScope` base class with its seven subclasses. The
/// first matching list wins, narrowest scope first, with the
/// language-specific list before the plain one at each level:
/// chat, then all private chats, then default in private chats;
/// chat member, chat administrators, chat, all chat
/// administrators, all group chats, then default in groups.
#[derive(Debug, Clone, PartialEq)]
pub enum BotCommandScope {
    Default(BotCommandScopeDefault),
    AllPrivateChats(BotCommandScopeAllPrivateChats),
    AllGroupChats(BotCommandScopeAllGroupChats),
    AllChatAdministrators(BotCommandScopeAllChatAdministrators),
    Chat(BotCommandScopeChat),
    ChatAdministrators(BotCommandScopeChatAdministrators),
    ChatMember(BotCommandScopeChatMember),
}

impl BotCommandScope {
    /// Kurigram's `type` attribute of the concrete scope.
    #[must_use]
    pub fn scope_type(&self) -> &'static str {
        match self {
            Self::Default(_) => BotCommandScopeDefault::TYPE,
            Self::AllPrivateChats(_) => BotCommandScopeAllPrivateChats::TYPE,
            Self::AllGroupChats(_) => BotCommandScopeAllGroupChats::TYPE,
            Self::AllChatAdministrators(_) => BotCommandScopeAllChatAdministrators::TYPE,
            Self::Chat(_) => BotCommandScopeChat::TYPE,
            Self::ChatAdministrators(_) => BotCommandScopeChatAdministrators::TYPE,
            Self::ChatMember(_) => BotCommandScopeChatMember::TYPE,
        }
    }

    /// Parse a raw scope. Peer forms Kurigram's `chat_id`/`user_id`
    /// cannot name (empty, from-message) yield `None`; every other
    /// form keeps the whole raw constructor for a lossless write.
    #[must_use]
    pub fn from_raw(raw: &RawBotCommandScope) -> Option<Self> {
        Some(match raw {
            RawBotCommandScope::BotCommandScopeDefault => Self::Default(BotCommandScopeDefault),
            RawBotCommandScope::BotCommandScopeUsers => {
                Self::AllPrivateChats(BotCommandScopeAllPrivateChats)
            }
            RawBotCommandScope::BotCommandScopeChats => {
                Self::AllGroupChats(BotCommandScopeAllGroupChats)
            }
            RawBotCommandScope::BotCommandScopeChatAdmins => {
                Self::AllChatAdministrators(BotCommandScopeAllChatAdministrators)
            }
            RawBotCommandScope::BotCommandScopePeer { peer } => Self::Chat(BotCommandScopeChat {
                chat_id: chat_reference_of(peer)?,
                raw: Some(Box::new(raw.clone())),
            }),
            RawBotCommandScope::BotCommandScopePeerAdmins { peer } => {
                Self::ChatAdministrators(BotCommandScopeChatAdministrators {
                    chat_id: chat_reference_of(peer)?,
                    raw: Some(Box::new(raw.clone())),
                })
            }
            RawBotCommandScope::BotCommandScopePeerUser { peer, user_id } => {
                Self::ChatMember(BotCommandScopeChatMember {
                    chat_id: chat_reference_of(peer)?,
                    user_id: user_reference_of(user_id)?,
                    raw: Some(Box::new(raw.clone())),
                })
            }
        })
    }

    /// Kurigram's `write`, with client-resolved peer/user supplied
    /// by the caller for the scopes that need them.
    ///
    /// # Errors
    /// Returns an error when a peer scope has neither a preserved
    /// raw constructor nor the resolved values it needs.
    pub fn to_raw(
        &self,
        resolved_peer: Option<RawInputPeer>,
        resolved_user: Option<RawInputUser>,
    ) -> Result<RawBotCommandScope, String> {
        match self {
            Self::Default(scope) => Ok(scope.to_raw()),
            Self::AllPrivateChats(scope) => Ok(scope.to_raw()),
            Self::AllGroupChats(scope) => Ok(scope.to_raw()),
            Self::AllChatAdministrators(scope) => Ok(scope.to_raw()),
            Self::Chat(scope) => scope.to_raw(resolved_peer),
            Self::ChatAdministrators(scope) => scope.to_raw(resolved_peer),
            Self::ChatMember(scope) => scope.to_raw(resolved_peer, resolved_user),
        }
    }
}

/// A menu button which opens the bot's list of commands,
/// Kurigram's `MenuButtonCommands`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuButtonCommands;

impl MenuButtonCommands {
    /// Kurigram's `type` attribute for this button.
    pub const TYPE: &'static str = "commands";

    #[must_use]
    pub fn to_raw(&self) -> RawBotMenuButton {
        RawBotMenuButton::BotMenuButtonCommands
    }
}

/// No specific menu button was set, Kurigram's `MenuButtonDefault`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuButtonDefault;

impl MenuButtonDefault {
    /// Kurigram's `type` attribute for this button.
    pub const TYPE: &'static str = "default";

    #[must_use]
    pub fn to_raw(&self) -> RawBotMenuButton {
        RawBotMenuButton::BotMenuButtonDefault
    }
}

/// A menu button which launches a Web App, Kurigram's
/// `MenuButtonWebApp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuButtonWebApp {
    /// Text on the button.
    pub text: String,
    /// Description of the Web App launched on press.
    pub web_app: WebAppInfo,
}

impl MenuButtonWebApp {
    /// Kurigram's `type` attribute for this button.
    pub const TYPE: &'static str = "web_app";

    #[must_use]
    pub fn new(text: impl Into<String>, web_app: WebAppInfo) -> Self {
        Self {
            text: text.into(),
            web_app,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawBotMenuButton {
        RawBotMenuButton::BotMenuButton {
            text: self.text.clone(),
            url: self.web_app.url.clone(),
        }
    }
}

/// The bot's menu button in a private chat, Kurigram's `MenuButton`
/// base class with its three subclasses. A button other than
/// `MenuButtonDefault` set for a private chat applies in that chat;
/// otherwise the default button applies, which by default opens
/// the list of bot commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuButton {
    Commands(MenuButtonCommands),
    WebApp(MenuButtonWebApp),
    Default(MenuButtonDefault),
}

impl MenuButton {
    /// Kurigram's `type` attribute of the concrete button.
    #[must_use]
    pub fn button_type(&self) -> &'static str {
        match self {
            Self::Commands(_) => MenuButtonCommands::TYPE,
            Self::WebApp(_) => MenuButtonWebApp::TYPE,
            Self::Default(_) => MenuButtonDefault::TYPE,
        }
    }

    /// Parse a raw menu button, as Kurigram's
    /// `get_chat_menu_button` does.
    #[must_use]
    pub fn from_raw(raw: &RawBotMenuButton) -> Self {
        match raw {
            RawBotMenuButton::BotMenuButtonCommands => Self::Commands(MenuButtonCommands),
            RawBotMenuButton::BotMenuButtonDefault => Self::Default(MenuButtonDefault),
            RawBotMenuButton::BotMenuButton { text, url } => Self::WebApp(MenuButtonWebApp {
                text: text.clone(),
                web_app: WebAppInfo { url: url.clone() },
            }),
        }
    }

    /// Kurigram's `write`.
    #[must_use]
    pub fn to_raw(&self) -> RawBotMenuButton {
        match self {
            Self::Commands(button) => button.to_raw(),
            Self::WebApp(button) => button.to_raw(),
            Self::Default(button) => button.to_raw(),
        }
    }
}

pub(crate) fn resolve_user(users: &[Box<RawUser>], user_id: i64) -> Option<User> {
    users
        .iter()
        .find(|user| matches!(&***user, RawUser::User { id, .. } if *id == user_id))
        .and_then(|user| User::from_raw((**user).clone()))
}

fn raw_chat_id(raw: &RawChat) -> i64 {
    match raw {
        RawChat::ChatEmpty { id }
        | RawChat::Chat { id, .. }
        | RawChat::ChatForbidden { id, .. }
        | RawChat::Channel { id, .. }
        | RawChat::ChannelForbidden { id, .. }
        | RawChat::CommunityForbidden { id, .. }
        | RawChat::Community { id, .. } => *id,
    }
}

fn resolve_chat(peer: &RawPeer, users: &[Box<RawUser>], chats: &[Box<RawChat>]) -> Option<Chat> {
    match peer {
        RawPeer::PeerUser { user_id } => users
            .iter()
            .find(|user| matches!(&***user, RawUser::User { id, .. } if id == user_id))
            .and_then(|user| Chat::from_raw_user((**user).clone())),
        RawPeer::PeerChat { chat_id } => chats
            .iter()
            .find(|chat| raw_chat_id(chat) == *chat_id)
            .and_then(|chat| Chat::from_raw_chat((**chat).clone())),
        RawPeer::PeerChannel { channel_id } => chats
            .iter()
            .find(|chat| raw_chat_id(chat) == *channel_id)
            .and_then(|chat| Chat::from_raw_chat((**chat).clone())),
    }
}

/// Parse an embedded raw message with chat/sender resolved from the
/// update's users and chats, as Kurigram's `Message._parse` does.
fn parse_embedded_message(
    raw: &RawMessage,
    users: &[Box<RawUser>],
    chats: &[Box<RawChat>],
) -> Message {
    let (peer_id, from_id) = match raw {
        RawMessage::MessageEmpty { peer_id, .. } => (peer_id.as_deref(), None),
        RawMessage::Message {
            peer_id, from_id, ..
        }
        | RawMessage::MessageService {
            peer_id, from_id, ..
        } => (Some(&**peer_id), from_id.as_deref()),
    };
    let chat = peer_id.and_then(|peer| resolve_chat(peer, users, chats));
    let from_user = match from_id {
        Some(RawPeer::PeerUser { user_id }) => resolve_user(users, *user_id),
        _ => None,
    };
    let sender_chat = match from_id {
        Some(peer @ (RawPeer::PeerChat { .. } | RawPeer::PeerChannel { .. })) => {
            resolve_chat(peer, users, chats)
        }
        _ => None,
    };
    Message::from_raw(raw.clone(), chat, from_user, sender_chat)
}

/// Kurigram's `pack_inline_message_id`: little-endian fields,
/// urlsafe base64 without padding.
pub(crate) fn pack_inline_message_id(msg_id: &RawInputBotInlineMessageID) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut packed = Vec::new();
    match msg_id {
        RawInputBotInlineMessageID::InputBotInlineMessageID {
            dc_id,
            id,
            access_hash,
        } => {
            packed.extend_from_slice(&dc_id.to_le_bytes());
            packed.extend_from_slice(&id.to_le_bytes());
            packed.extend_from_slice(&access_hash.to_le_bytes());
        }
        RawInputBotInlineMessageID::InputBotInlineMessageID64 {
            dc_id,
            owner_id,
            id,
            access_hash,
        } => {
            packed.extend_from_slice(&dc_id.to_le_bytes());
            packed.extend_from_slice(&owner_id.to_le_bytes());
            packed.extend_from_slice(&id.to_le_bytes());
            packed.extend_from_slice(&access_hash.to_le_bytes());
        }
    }
    let mut encoded = String::new();
    for chunk in packed.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        encoded.push(ALPHABET[(n >> 18) as usize & 63] as char);
        encoded.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            encoded.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            encoded.push(ALPHABET[n as usize & 63] as char);
        }
    }
    encoded
}

/// Callback button data: Kurigram decodes it to text when it can
/// and keeps the exact bytes otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackData {
    /// Data decoded as UTF-8 text, Kurigram's `str` case.
    Text(String),
    /// Data kept as exact bytes: empty data, or bytes that are not
    /// valid UTF-8. A bad client can send arbitrary data here.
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

/// An incoming callback query from a callback button in an inline
/// keyboard, Kurigram's `CallbackQuery`. If the button was attached
/// to a message sent by the bot, `message` is present; if it was
/// attached to a message sent via the bot in inline mode,
/// `inline_message_id` is present instead. Exactly one of `data`
/// or `game_short_name` is present.
#[derive(Debug, Clone, PartialEq)]
pub struct CallbackQuery {
    /// Unique identifier for this query, as text as Kurigram
    /// exposes it.
    pub id: String,
    /// Sender, resolved from the update's users when present.
    pub from_user: Option<User>,
    /// Sender id, present before resolution.
    pub from_user_id: i64,
    /// Global identifier of the chat the button message was sent
    /// to, as text; absent only on ephemeral queries that do not
    /// carry it.
    pub chat_instance: Option<String>,
    /// Message with the callback button. For a plain bot callback
    /// query the client supplies it from its message cache or
    /// `get_messages` (including the channel-private fallback
    /// message carrying only id and chat), exactly as Kurigram's
    /// `_parse` does; business and ephemeral queries embed the
    /// message and it is parsed here. Content and date may be
    /// unavailable if the message is too old.
    pub message: Option<Message>,
    /// High-level id of the chat the button message belongs to, for
    /// a plain bot callback query, before the message is fetched.
    pub message_chat_id: Option<i64>,
    /// Id of the button message, for a plain bot callback query.
    pub message_id: Option<i32>,
    /// Identifier of the message sent via the bot in inline mode,
    /// packed as Kurigram packs it.
    pub inline_message_id: Option<String>,
    /// Data associated with the callback button: text when it
    /// decodes as UTF-8, exact bytes otherwise (empty data stays
    /// empty bytes). A bad client can send arbitrary data here.
    pub data: Option<CallbackData>,
    /// Short name of a Game to be returned.
    pub game_short_name: Option<String>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl CallbackQuery {
    /// The chat `message` was sent in, Kurigram's `chat` property.
    /// `None` for a button attached to an inline message.
    #[must_use]
    pub fn chat(&self) -> Option<&Chat> {
        self.message
            .as_ref()
            .and_then(|message| message.chat.as_ref())
    }

    /// Parse one of the four callback query updates, Kurigram's
    /// `CallbackQuery._parse`. `message` is the client-fetched
    /// button message for a plain bot callback query and is ignored
    /// for the other three, which embed or reference their message
    /// themselves. Any other update yields `None`.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per callback update constructor.
    pub fn from_raw(
        raw: &RawUpdate,
        users: &[Box<RawUser>],
        chats: &[Box<RawChat>],
        message: Option<Message>,
    ) -> Option<Self> {
        let mut query = Self {
            id: String::new(),
            from_user: None,
            from_user_id: 0,
            chat_instance: None,
            message: None,
            message_chat_id: None,
            message_id: None,
            inline_message_id: None,
            data: None,
            game_short_name: None,
            raw: Some(Box::new(raw.clone())),
        };
        match raw {
            RawUpdate::UpdateBotCallbackQuery {
                query_id,
                user_id,
                peer,
                msg_id,
                chat_instance,
                data,
                game_short_name,
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.chat_instance = Some(chat_instance.to_string());
                query.message = message;
                query.message_chat_id = Some(get_peer_id(peer));
                query.message_id = Some(*msg_id);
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
                query.chat_instance = Some(chat_instance.to_string());
                query.inline_message_id = Some(pack_inline_message_id(msg_id));
                query.data = parse_data(data.as_ref());
                query.game_short_name.clone_from(game_short_name);
            }
            RawUpdate::UpdateBusinessBotCallbackQuery {
                query_id,
                user_id,
                message: embedded,
                chat_instance,
                data,
                ..
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.chat_instance = Some(chat_instance.to_string());
                query.message = Some(parse_embedded_message(embedded, users, chats));
                query.data = parse_data(data.as_ref());
            }
            RawUpdate::UpdateEphemeralBotCallbackQuery {
                query_id,
                user_id,
                data,
                chat_instance,
                message: embedded,
                ..
            } => {
                query.id = query_id.to_string();
                query.from_user_id = *user_id;
                query.chat_instance = chat_instance.map(|instance| instance.to_string());
                let raw_ephemeral = (**embedded).clone();
                let (chat, from_user, sender_chat, receiver_user) = match &raw_ephemeral {
                    mgngram_tl::generated::types::EphemeralMessage::EphemeralMessage {
                        from_id,
                        peer_id,
                        receiver_id,
                        ..
                    } => (
                        peer_id
                            .as_deref()
                            .and_then(|peer| resolve_chat(peer, users, chats)),
                        match &**from_id {
                            RawPeer::PeerUser { user_id } => resolve_user(users, *user_id),
                            _ => None,
                        },
                        match &**from_id {
                            peer @ (RawPeer::PeerChat { .. } | RawPeer::PeerChannel { .. }) => {
                                resolve_chat(peer, users, chats)
                            }
                            _ => None,
                        },
                        resolve_user(users, *receiver_id),
                    ),
                };
                query.message = Some(Message::from_ephemeral_raw(
                    raw_ephemeral,
                    chat,
                    from_user,
                    sender_chat,
                    receiver_user,
                ));
                query.data = parse_data(Some(data));
            }
            _ => return None,
        }
        query.from_user = resolve_user(users, query.from_user_id);
        Some(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_user(id: i64) -> Box<RawUser> {
        Box::new(RawUser::User {
            self_: false,
            contact: false,
            mutual_contact: false,
            deleted: false,
            bot: false,
            bot_chat_history: false,
            bot_nochats: false,
            verified: false,
            restricted: false,
            min: false,
            bot_inline_geo: false,
            support: false,
            scam: false,
            apply_min_photo: false,
            fake: false,
            bot_attach_menu: false,
            premium: false,
            attach_menu_enabled: false,
            bot_can_edit: false,
            close_friend: false,
            stories_hidden: false,
            stories_unavailable: false,
            contact_require_premium: false,
            bot_business: false,
            bot_has_main_app: false,
            bot_forum_view: false,
            bot_forum_can_manage_topics: false,
            bot_can_manage_bots: false,
            bot_guestchat: false,
            bot_guard: false,
            bot_forum_sidebar: false,
            id,
            access_hash: Some(42),
            first_name: Some("Mahmoud".to_owned()),
            last_name: None,
            username: None,
            phone: None,
            photo: None,
            status: None,
            bot_info_version: None,
            restriction_reason: None,
            bot_inline_placeholder: None,
            lang_code: None,
            emoji_status: None,
            usernames: None,
            stories_max_id: None,
            color: None,
            profile_color: None,
            bot_active_users: None,
            bot_verification_icon: None,
            send_paid_messages_stars: None,
            linked_community_id: None,
        })
    }

    #[test]
    fn bot_command_roundtrip_keeps_ephemeral_flag() {
        let raw = RawBotCommand::BotCommand {
            ephemeral: true,
            command: "start".to_owned(),
            description: "Start the bot".to_owned(),
        };
        let command = BotCommand::from_raw(&raw);
        assert_eq!(command.is_ephemeral, Some(true));
        assert_eq!(command.to_raw(), raw);

        let plain = BotCommand::new("help", "Show help");
        assert_eq!(plain.is_ephemeral, None);
        assert_eq!(
            plain.to_raw(),
            RawBotCommand::BotCommand {
                ephemeral: false,
                command: "help".to_owned(),
                description: "Show help".to_owned(),
            }
        );
    }

    #[test]
    fn unit_scopes_write_their_constructors_and_types() {
        let cases = [
            (
                BotCommandScope::Default(BotCommandScopeDefault),
                "default",
                RawBotCommandScope::BotCommandScopeDefault,
            ),
            (
                BotCommandScope::AllPrivateChats(BotCommandScopeAllPrivateChats),
                "all_private_chats",
                RawBotCommandScope::BotCommandScopeUsers,
            ),
            (
                BotCommandScope::AllGroupChats(BotCommandScopeAllGroupChats),
                "all_group_chats",
                RawBotCommandScope::BotCommandScopeChats,
            ),
            (
                BotCommandScope::AllChatAdministrators(BotCommandScopeAllChatAdministrators),
                "all_chat_administrators",
                RawBotCommandScope::BotCommandScopeChatAdmins,
            ),
        ];
        for (scope, scope_type, raw) in cases {
            assert_eq!(scope.scope_type(), scope_type);
            assert_eq!(scope.to_raw(None, None).unwrap(), raw);
            assert_eq!(BotCommandScope::from_raw(&raw), Some(scope));
        }
    }

    #[test]
    fn peer_scopes_need_resolved_peer_and_keep_raw() {
        let chat = BotCommandScope::Chat(BotCommandScopeChat::new(-100_123_i64));
        assert_eq!(chat.scope_type(), "chat");
        assert!(chat.to_raw(None, None).is_err());
        let peer = RawInputPeer::InputPeerChannel {
            channel_id: 123,
            access_hash: 7,
        };
        let raw = chat.to_raw(Some(peer.clone()), None).unwrap();
        assert_eq!(
            raw,
            RawBotCommandScope::BotCommandScopePeer {
                peer: Box::new(peer)
            }
        );
        // Parsed back, the id is the high-level channel id and the
        // preserved raw writes back without any resolution.
        let parsed = BotCommandScope::from_raw(&raw).expect("scope parses");
        match &parsed {
            BotCommandScope::Chat(scope) => {
                assert_eq!(scope.chat_id, ChatReference::Id(-1_000_000_000_123));
            }
            other => panic!("expected chat scope, got {other:?}"),
        }
        assert_eq!(parsed.to_raw(None, None).unwrap(), raw);

        let admins = BotCommandScope::ChatAdministrators(BotCommandScopeChatAdministrators::new(
            "@supergroup",
        ));
        assert_eq!(admins.scope_type(), "chat_administrators");
        assert!(admins.to_raw(None, None).is_err());

        let member = BotCommandScope::ChatMember(BotCommandScopeChatMember::new(-55_i64, 99_i64));
        assert_eq!(member.scope_type(), "chat_member");
        assert!(
            member
                .to_raw(Some(RawInputPeer::InputPeerChat { chat_id: 55 }), None)
                .is_err()
        );
        let raw = member
            .to_raw(
                Some(RawInputPeer::InputPeerChat { chat_id: 55 }),
                Some(RawInputUser::InputUser {
                    user_id: 99,
                    access_hash: 3,
                }),
            )
            .unwrap();
        let parsed = BotCommandScope::from_raw(&raw).expect("scope parses");
        match &parsed {
            BotCommandScope::ChatMember(scope) => {
                assert_eq!(scope.chat_id, ChatReference::Id(-55));
                assert_eq!(scope.user_id, ChatReference::Id(99));
            }
            other => panic!("expected chat member scope, got {other:?}"),
        }
        assert_eq!(parsed.to_raw(None, None).unwrap(), raw);
    }

    #[test]
    fn unnameable_peer_scope_yields_none() {
        let raw = RawBotCommandScope::BotCommandScopePeer {
            peer: Box::new(RawInputPeer::InputPeerEmpty),
        };
        assert_eq!(BotCommandScope::from_raw(&raw), None);
        let raw = RawBotCommandScope::BotCommandScopePeer {
            peer: Box::new(RawInputPeer::InputPeerSelf),
        };
        match BotCommandScope::from_raw(&raw) {
            Some(BotCommandScope::Chat(scope)) => {
                assert_eq!(scope.chat_id, ChatReference::Username("me".to_owned()));
            }
            other => panic!("expected chat scope, got {other:?}"),
        }
    }

    #[test]
    fn menu_buttons_roundtrip_with_types() {
        let cases = [
            (
                MenuButton::Commands(MenuButtonCommands),
                "commands",
                RawBotMenuButton::BotMenuButtonCommands,
            ),
            (
                MenuButton::Default(MenuButtonDefault),
                "default",
                RawBotMenuButton::BotMenuButtonDefault,
            ),
            (
                MenuButton::WebApp(MenuButtonWebApp::new(
                    "Open",
                    WebAppInfo {
                        url: "https://example.com/app".to_owned(),
                    },
                )),
                "web_app",
                RawBotMenuButton::BotMenuButton {
                    text: "Open".to_owned(),
                    url: "https://example.com/app".to_owned(),
                },
            ),
        ];
        for (button, button_type, raw) in cases {
            assert_eq!(button.button_type(), button_type);
            assert_eq!(button.to_raw(), raw);
            assert_eq!(MenuButton::from_raw(&raw), button);
        }
    }

    #[test]
    fn inline_message_id_packs_like_kurigram() {
        // Vectors computed with Kurigram's struct.pack + urlsafe
        // base64 without padding.
        assert_eq!(
            pack_inline_message_id(&RawInputBotInlineMessageID::InputBotInlineMessageID {
                dc_id: 2,
                id: 123_456_789,
                access_hash: -987_654_321,
            }),
            "AgAAABXNWwcAAAAAT5chxf____8"
        );
        assert_eq!(
            pack_inline_message_id(&RawInputBotInlineMessageID::InputBotInlineMessageID64 {
                dc_id: 4,
                owner_id: 555,
                id: 77,
                access_hash: -111,
            }),
            "BAAAACsCAAAAAAAATQAAAJH_________"
        );
    }

    #[test]
    fn bot_callback_query_parses_ids_data_and_sender() {
        let raw = RawUpdate::UpdateBotCallbackQuery {
            query_id: 777,
            user_id: 10,
            peer: Box::new(RawPeer::PeerChannel { channel_id: 123 }),
            msg_id: 5,
            chat_instance: -42,
            data: Some(b"vote:1".to_vec()),
            game_short_name: None,
        };
        let query = CallbackQuery::from_raw(&raw, &[raw_user(10)], &[], None)
            .expect("callback query parses");
        assert_eq!(query.id, "777");
        assert_eq!(query.from_user_id, 10);
        assert_eq!(query.from_user.as_ref().map(|user| user.id), Some(10));
        assert_eq!(query.chat_instance.as_deref(), Some("-42"));
        assert_eq!(query.message_chat_id, Some(-1_000_000_000_123));
        assert_eq!(query.message_id, Some(5));
        assert_eq!(query.message, None);
        assert_eq!(query.inline_message_id, None);
        assert_eq!(query.data, Some(CallbackData::Text("vote:1".to_owned())));
        assert_eq!(query.game_short_name, None);
        assert_eq!(query.chat(), None);
        assert_eq!(query.raw.as_deref(), Some(&raw));
    }

    #[test]
    fn inline_callback_query_packs_message_id_and_keeps_game() {
        let raw = RawUpdate::UpdateInlineBotCallbackQuery {
            query_id: 888,
            user_id: 10,
            msg_id: Box::new(RawInputBotInlineMessageID::InputBotInlineMessageID {
                dc_id: 2,
                id: 123_456_789,
                access_hash: -987_654_321,
            }),
            chat_instance: 9,
            data: Some(Vec::new()),
            game_short_name: Some("race".to_owned()),
        };
        let query = CallbackQuery::from_raw(&raw, &[], &[], None).expect("callback query parses");
        assert_eq!(
            query.inline_message_id.as_deref(),
            Some("AgAAABXNWwcAAAAAT5chxf____8")
        );
        // Empty bytes stay empty bytes: Kurigram only attempts the
        // decode for non-empty data and leaves b"" as is.
        assert_eq!(query.data, Some(CallbackData::Bytes(Vec::new())));
        assert_eq!(query.game_short_name.as_deref(), Some("race"));
        assert_eq!(query.from_user, None);
        assert_eq!(query.from_user_id, 10);
    }

    #[test]
    fn business_callback_query_parses_embedded_message() {
        let raw = RawUpdate::UpdateBusinessBotCallbackQuery {
            query_id: 999,
            user_id: 10,
            connection_id: "conn".to_owned(),
            message: Box::new(RawMessage::MessageEmpty {
                id: 3,
                peer_id: Some(Box::new(RawPeer::PeerUser { user_id: 10 })),
            }),
            reply_to_message: None,
            chat_instance: 5,
            data: Some(vec![0xff, 0xfe]),
        };
        let query = CallbackQuery::from_raw(&raw, &[raw_user(10)], &[], None)
            .expect("callback query parses");
        assert_eq!(query.id, "999");
        // Non-UTF8 data stays exact bytes, as Kurigram keeps bytes
        // when decoding fails.
        assert_eq!(query.data, Some(CallbackData::Bytes(vec![0xff, 0xfe])));
        assert_eq!(query.game_short_name, None);
        let message = query.message.as_ref().expect("message embedded");
        assert_eq!(message.id, 3);
        assert_eq!(query.chat().map(|chat| chat.id), Some(10));
        assert_eq!(query.raw.as_deref(), Some(&raw));
    }

    #[test]
    fn ephemeral_callback_query_parses_embedded_message() {
        use mgngram_tl::generated::types::EphemeralMessage as RawEphemeralMessage;
        let raw = RawUpdate::UpdateEphemeralBotCallbackQuery {
            query_id: 111,
            user_id: 10,
            peer: Some(Box::new(RawPeer::PeerChat { chat_id: 55 })),
            msg_id: 31,
            data: b"tap".to_vec(),
            chat_instance: None,
            message: Box::new(RawEphemeralMessage::EphemeralMessage {
                out: true,
                welcome_template: false,
                invert_media: false,
                noforwards: false,
                id: 31,
                from_id: Box::new(RawPeer::PeerUser { user_id: 7 }),
                peer_id: Some(Box::new(RawPeer::PeerChat { chat_id: 55 })),
                receiver_id: 10,
                top_msg_id: None,
                date: 1_700_000_000,
                message: "secret".to_owned(),
                entities: None,
                media: None,
                reply_markup: None,
                reply_to: None,
                rich_message: None,
                chat_instance: None,
                anchor_msg_id: None,
            }),
        };
        let query = CallbackQuery::from_raw(&raw, &[raw_user(10)], &[], None)
            .expect("callback query parses");
        assert_eq!(query.chat_instance, None);
        assert_eq!(query.data, Some(CallbackData::Text("tap".to_owned())));
        let message = query.message.as_ref().expect("message embedded");
        assert_eq!(message.id, 0);
        assert_eq!(message.ephemeral_message_id, Some(31));
        assert_eq!(message.receiver_user_id, Some(10));
        assert_eq!(message.receiver_user.as_ref().map(|user| user.id), Some(10));
    }

    #[test]
    fn non_callback_update_yields_none() {
        let raw = RawUpdate::UpdateBotPurchasedPaidMedia {
            user_id: 10,
            payload: "p".to_owned(),
            qts: 1,
        };
        assert_eq!(CallbackQuery::from_raw(&raw, &[], &[], None), None);
    }
}
