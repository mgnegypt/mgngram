//! Input privacy rule types, Kurigram's `InputPrivacyRule` family at
//! `778ab4d`.
//!
//! Kurigram's `write(client)` resolves `chat_ids` through the client
//! before building the raw constructor. That resolution is client
//! work and lands with the methods phase: here `chat_ids` stay
//! explicit references, the whole raw constructor is preserved when
//! one was received, and [`InputPrivacyRule::to_raw`] returns `None`
//! rather than inventing a peer or access hash for an unresolved
//! reference. Chat participant ids already in marked form convert
//! to raw peer ids exactly as Kurigram's `get_raw_peer_id` does.

use crate::types::ChatReference;
use mgngram_tl::generated::types::InputPrivacyRule as RawInputPrivacyRule;

fn raw_peer_id(marked: i64) -> i64 {
    if marked <= -1_000_000_000_000 {
        -1_000_000_000_000 - marked
    } else if marked < 0 {
        -marked
    } else {
        marked
    }
}

macro_rules! unit_rule {
    ($name:ident, $raw:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        pub struct $name;

        impl $name {
            #[must_use]
            pub fn to_raw(&self) -> RawInputPrivacyRule {
                RawInputPrivacyRule::$raw
            }
        }
    };
}

unit_rule!(
    InputPrivacyRuleAllowAll,
    InputPrivacyValueAllowAll,
    "Allow everybody, Kurigram's `InputPrivacyRuleAllowAll`."
);
unit_rule!(
    InputPrivacyRuleAllowBots,
    InputPrivacyValueAllowBots,
    "Allow bots, Kurigram's `InputPrivacyRuleAllowBots`."
);
unit_rule!(
    InputPrivacyRuleAllowCloseFriends,
    InputPrivacyValueAllowCloseFriends,
    "Allow close friends, Kurigram's `InputPrivacyRuleAllowCloseFriends`."
);
unit_rule!(
    InputPrivacyRuleAllowContacts,
    InputPrivacyValueAllowContacts,
    "Allow contacts, Kurigram's `InputPrivacyRuleAllowContacts`."
);
unit_rule!(
    InputPrivacyRuleAllowPremium,
    InputPrivacyValueAllowPremium,
    "Allow premium users, Kurigram's `InputPrivacyRuleAllowPremium`."
);
unit_rule!(
    InputPrivacyRuleDisallowAll,
    InputPrivacyValueDisallowAll,
    "Disallow everybody, Kurigram's `InputPrivacyRuleDisallowAll`."
);
unit_rule!(
    InputPrivacyRuleDisallowBots,
    InputPrivacyValueDisallowBots,
    "Disallow bots, Kurigram's `InputPrivacyRuleDisallowBots`."
);
unit_rule!(
    InputPrivacyRuleDisallowContacts,
    InputPrivacyValueDisallowContacts,
    "Disallow contacts, Kurigram's `InputPrivacyRuleDisallowContacts`."
);

macro_rules! chat_rule {
    ($name:ident, $raw:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Target chats, as given; usernames resolve in the
            /// client layer, never here.
            pub chat_ids: Vec<ChatReference>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawInputPrivacyRule>>,
        }

        impl $name {
            #[must_use]
            pub fn new(chat_ids: Vec<ChatReference>) -> Self {
                Self {
                    chat_ids,
                    raw: None,
                }
            }

            /// Raw constructor, or `None` while a username is still
            /// unresolved.
            #[must_use]
            pub fn to_raw(&self) -> Option<RawInputPrivacyRule> {
                if let Some(raw) = &self.raw {
                    return Some((**raw).clone());
                }
                let mut chats = Vec::with_capacity(self.chat_ids.len());
                for chat_id in &self.chat_ids {
                    match chat_id {
                        ChatReference::Id(id) => chats.push(raw_peer_id(*id)),
                        ChatReference::Username(_) => return None,
                    }
                }
                Some(RawInputPrivacyRule::$raw { chats })
            }
        }
    };
}

chat_rule!(
    InputPrivacyRuleAllowChats,
    InputPrivacyValueAllowChatParticipants,
    "Allow participants of certain chats, Kurigram's `InputPrivacyRuleAllowChats`."
);
chat_rule!(
    InputPrivacyRuleDisallowChats,
    InputPrivacyValueDisallowChatParticipants,
    "Disallow participants of certain chats, Kurigram's `InputPrivacyRuleDisallowChats`."
);

macro_rules! user_rule {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct $name {
            /// Target users, as given; resolution to `InputUser`
            /// (with access hashes) is client work.
            pub chat_ids: Vec<ChatReference>,
            /// Whole raw constructor as received.
            pub raw: Option<Box<RawInputPrivacyRule>>,
        }

        impl $name {
            #[must_use]
            pub fn new(chat_ids: Vec<ChatReference>) -> Self {
                Self {
                    chat_ids,
                    raw: None,
                }
            }

            /// Raw constructor as received, or `None` before the
            /// client resolves the users; no access hash is invented.
            #[must_use]
            pub fn to_raw(&self) -> Option<RawInputPrivacyRule> {
                self.raw.as_deref().cloned()
            }
        }
    };
}

user_rule!(
    InputPrivacyRuleAllowUsers,
    "Allow certain users, Kurigram's `InputPrivacyRuleAllowUsers`."
);
user_rule!(
    InputPrivacyRuleDisallowUsers,
    "Disallow certain users, Kurigram's `InputPrivacyRuleDisallowUsers`."
);

/// One input privacy rule, Kurigram's `InputPrivacyRule` base.
#[derive(Debug, Clone, PartialEq)]
pub enum InputPrivacyRule {
    AllowAll(InputPrivacyRuleAllowAll),
    AllowBots(InputPrivacyRuleAllowBots),
    AllowChats(InputPrivacyRuleAllowChats),
    AllowCloseFriends(InputPrivacyRuleAllowCloseFriends),
    AllowContacts(InputPrivacyRuleAllowContacts),
    AllowPremium(InputPrivacyRuleAllowPremium),
    AllowUsers(InputPrivacyRuleAllowUsers),
    DisallowAll(InputPrivacyRuleDisallowAll),
    DisallowBots(InputPrivacyRuleDisallowBots),
    DisallowChats(InputPrivacyRuleDisallowChats),
    DisallowContacts(InputPrivacyRuleDisallowContacts),
    DisallowUsers(InputPrivacyRuleDisallowUsers),
}

impl InputPrivacyRule {
    /// Convert a raw constructor, preserving it whole. Chat
    /// participant raw ids surface as marked ids, matching how
    /// Kurigram presents chat ids.
    #[must_use]
    pub fn from_raw(raw: RawInputPrivacyRule) -> Self {
        use RawInputPrivacyRule as R;
        match &raw {
            R::InputPrivacyValueAllowContacts => Self::AllowContacts(InputPrivacyRuleAllowContacts),
            R::InputPrivacyValueAllowAll => Self::AllowAll(InputPrivacyRuleAllowAll),
            R::InputPrivacyValueAllowUsers { users } => {
                Self::AllowUsers(InputPrivacyRuleAllowUsers {
                    chat_ids: users
                        .iter()
                        .filter_map(|user| match &**user {
                            mgngram_tl::generated::types::InputUser::InputUser {
                                user_id, ..
                            } => Some(ChatReference::Id(*user_id)),
                            _ => None,
                        })
                        .collect(),
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputPrivacyValueDisallowContacts => {
                Self::DisallowContacts(InputPrivacyRuleDisallowContacts)
            }
            R::InputPrivacyValueDisallowAll => Self::DisallowAll(InputPrivacyRuleDisallowAll),
            R::InputPrivacyValueDisallowUsers { users } => {
                Self::DisallowUsers(InputPrivacyRuleDisallowUsers {
                    chat_ids: users
                        .iter()
                        .filter_map(|user| match &**user {
                            mgngram_tl::generated::types::InputUser::InputUser {
                                user_id, ..
                            } => Some(ChatReference::Id(*user_id)),
                            _ => None,
                        })
                        .collect(),
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputPrivacyValueAllowChatParticipants { chats } => {
                Self::AllowChats(InputPrivacyRuleAllowChats {
                    chat_ids: chats.iter().map(|id| ChatReference::Id(*id)).collect(),
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputPrivacyValueDisallowChatParticipants { chats } => {
                Self::DisallowChats(InputPrivacyRuleDisallowChats {
                    chat_ids: chats.iter().map(|id| ChatReference::Id(*id)).collect(),
                    raw: Some(Box::new(raw)),
                })
            }
            R::InputPrivacyValueAllowCloseFriends => {
                Self::AllowCloseFriends(InputPrivacyRuleAllowCloseFriends)
            }
            R::InputPrivacyValueAllowPremium => Self::AllowPremium(InputPrivacyRuleAllowPremium),
            R::InputPrivacyValueAllowBots => Self::AllowBots(InputPrivacyRuleAllowBots),
            R::InputPrivacyValueDisallowBots => Self::DisallowBots(InputPrivacyRuleDisallowBots),
        }
    }

    /// Raw constructor, or `None` while references are unresolved.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputPrivacyRule> {
        match self {
            Self::AllowAll(rule) => Some(rule.to_raw()),
            Self::AllowBots(rule) => Some(rule.to_raw()),
            Self::AllowChats(rule) => rule.to_raw(),
            Self::AllowCloseFriends(rule) => Some(rule.to_raw()),
            Self::AllowContacts(rule) => Some(rule.to_raw()),
            Self::AllowPremium(rule) => Some(rule.to_raw()),
            Self::AllowUsers(rule) => rule.to_raw(),
            Self::DisallowAll(rule) => Some(rule.to_raw()),
            Self::DisallowBots(rule) => Some(rule.to_raw()),
            Self::DisallowChats(rule) => rule.to_raw(),
            Self::DisallowContacts(rule) => Some(rule.to_raw()),
            Self::DisallowUsers(rule) => rule.to_raw(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::InputUser;

    #[test]
    fn every_constructor_roundtrips_whole() {
        let raws = vec![
            RawInputPrivacyRule::InputPrivacyValueAllowContacts,
            RawInputPrivacyRule::InputPrivacyValueAllowAll,
            RawInputPrivacyRule::InputPrivacyValueAllowUsers {
                users: vec![Box::new(InputUser::InputUser {
                    user_id: 42,
                    access_hash: 7,
                })],
            },
            RawInputPrivacyRule::InputPrivacyValueDisallowContacts,
            RawInputPrivacyRule::InputPrivacyValueDisallowAll,
            RawInputPrivacyRule::InputPrivacyValueDisallowUsers {
                users: vec![Box::new(InputUser::InputUser {
                    user_id: 43,
                    access_hash: 8,
                })],
            },
            RawInputPrivacyRule::InputPrivacyValueAllowChatParticipants {
                chats: vec![1001, 1002],
            },
            RawInputPrivacyRule::InputPrivacyValueDisallowChatParticipants { chats: vec![1003] },
            RawInputPrivacyRule::InputPrivacyValueAllowCloseFriends,
            RawInputPrivacyRule::InputPrivacyValueAllowPremium,
            RawInputPrivacyRule::InputPrivacyValueAllowBots,
            RawInputPrivacyRule::InputPrivacyValueDisallowBots,
        ];
        for raw in raws {
            assert_eq!(InputPrivacyRule::from_raw(raw.clone()).to_raw(), Some(raw));
        }
    }

    #[test]
    fn unresolved_references_invent_nothing() {
        let chats = InputPrivacyRuleAllowChats::new(vec![
            ChatReference::Id(-1_000_000_001_001),
            ChatReference::Username("somechat".to_owned()),
        ]);
        assert_eq!(chats.to_raw(), None);
        let resolved = InputPrivacyRuleAllowChats::new(vec![
            ChatReference::Id(-1_000_000_001_001),
            ChatReference::Id(-55),
        ]);
        assert_eq!(
            resolved.to_raw(),
            Some(
                RawInputPrivacyRule::InputPrivacyValueAllowChatParticipants {
                    chats: vec![1001, 55],
                }
            )
        );
        let users = InputPrivacyRuleAllowUsers::new(vec![ChatReference::Id(42)]);
        assert_eq!(users.to_raw(), None);
    }
}
