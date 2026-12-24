//! Input payment types, Kurigram's `InputCredentials` and
//! `InputInvoice` families plus `InputInvoiceMessageContent` at
//! `778ab4d`, declared later by the payments slice (batch 11).
//!
//! These are write-side types in Kurigram: `write(client)` builds
//! the raw constructor, resolving peers through the client and, for
//! saved credentials, exchanging the two-step-verification password
//! for a temporary password through the client. That client work
//! lands with the methods phase: here the fields stay explicit, the
//! whole raw constructor is preserved when one was received, and
//! `to_raw` returns `None` rather than inventing a peer, an access
//! hash, or a temporary password. Raw `InputInvoice` constructors
//! Kurigram's base class does not name are preserved whole in
//! [`InputInvoice::Other`] instead of being dropped or renamed.
//! Passwords and provider tokens are redacted from `Debug`.

use std::fmt;

use crate::types::{ChatReference, LabeledPrice, ReplyMarkup};
use mgngram_tl::generated::types::{
    DataJSON as RawDataJSON, DocumentAttribute as RawDocumentAttribute,
    InputBotInlineMessage as RawInputBotInlineMessage, InputInvoice as RawInputInvoice,
    InputPaymentCredentials as RawInputPaymentCredentials, InputPeer as RawInputPeer,
    InputWebDocument as RawInputWebDocument, Invoice as RawInvoice,
};

fn data_json(data: &str) -> RawDataJSON {
    RawDataJSON::DataJSON {
        data: data.to_owned(),
    }
}

fn data_of(raw: &RawDataJSON) -> String {
    let RawDataJSON::DataJSON { data } = raw;
    data.clone()
}

/// New credentials entered on a payment provider website,
/// Kurigram's `InputCredentialsNew`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputCredentialsNew {
    /// JSON-encoded data with the credential identifier from the
    /// payment provider.
    pub data: String,
    /// True if the credential identifier can be saved on the
    /// server side. Kurigram defaults this to `False`.
    pub allow_save: bool,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputPaymentCredentials>>,
}

impl InputCredentialsNew {
    #[must_use]
    pub fn new(data: String, allow_save: bool) -> Self {
        Self {
            data,
            allow_save,
            raw: None,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawInputPaymentCredentials {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputPaymentCredentials::InputPaymentCredentials {
            save: self.allow_save,
            data: Box::new(data_json(&self.data)),
        }
    }
}

/// New credentials entered using Apple Pay, Kurigram's
/// `InputCredentialsApplePay`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputCredentialsApplePay {
    /// JSON-encoded data with the credential identifier.
    pub data: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputPaymentCredentials>>,
}

impl InputCredentialsApplePay {
    #[must_use]
    pub fn new(data: String) -> Self {
        Self { data, raw: None }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawInputPaymentCredentials {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputPaymentCredentials::InputPaymentCredentialsApplePay {
            payment_data: Box::new(data_json(&self.data)),
        }
    }
}

/// New credentials entered using Google Pay, Kurigram's
/// `InputCredentialsGooglePay`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputCredentialsGooglePay {
    /// JSON-encoded data with the credential identifier.
    pub data: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputPaymentCredentials>>,
}

impl InputCredentialsGooglePay {
    #[must_use]
    pub fn new(data: String) -> Self {
        Self { data, raw: None }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawInputPaymentCredentials {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputPaymentCredentials::InputPaymentCredentialsGooglePay {
            payment_token: Box::new(data_json(&self.data)),
        }
    }
}

/// Previously saved payment credentials chosen by the user,
/// Kurigram's `InputCredentialsSaved`.
///
/// Kurigram's `write(client)` exchanges `password` for a temporary
/// password through the client (`account.getTmpPassword`, period
/// 60) before building the raw constructor. That exchange is
/// client work for the methods phase, so [`Self::to_raw`] returns
/// the preserved raw constructor or `None`; no temporary password
/// is invented here.
#[derive(Clone, Default, PartialEq)]
pub struct InputCredentialsSaved {
    /// Identifier of the saved credentials.
    pub saved_credentials_id: String,
    /// Two-step-verification password. Redacted from `Debug`.
    pub password: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputPaymentCredentials>>,
}

impl fmt::Debug for InputCredentialsSaved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputCredentialsSaved")
            .field("saved_credentials_id", &self.saved_credentials_id)
            .field("password", &"<redacted>")
            .field("raw", &self.raw)
            .finish()
    }
}

impl InputCredentialsSaved {
    #[must_use]
    pub fn new(saved_credentials_id: String, password: String) -> Self {
        Self {
            saved_credentials_id,
            password,
            raw: None,
        }
    }

    /// Raw constructor as received, or `None` before the client
    /// exchanges the password for a temporary one.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputPaymentCredentials> {
        self.raw.as_deref().cloned()
    }
}

/// Information about the payment method chosen by the user,
/// Kurigram's `InputCredentials` base.
#[derive(Debug, Clone, PartialEq)]
pub enum InputCredentials {
    ApplePay(InputCredentialsApplePay),
    GooglePay(InputCredentialsGooglePay),
    New(InputCredentialsNew),
    Saved(InputCredentialsSaved),
}

impl InputCredentials {
    /// Convert a raw constructor, preserving it whole. A saved
    /// constructor carries a temporary password, not the
    /// two-step-verification password, so `password` stays empty
    /// rather than being filled with a value it is not.
    #[must_use]
    pub fn from_raw(raw: RawInputPaymentCredentials) -> Self {
        match &raw {
            RawInputPaymentCredentials::InputPaymentCredentialsSaved { id, .. } => {
                Self::Saved(InputCredentialsSaved {
                    saved_credentials_id: id.clone(),
                    password: String::new(),
                    raw: Some(Box::new(raw)),
                })
            }
            RawInputPaymentCredentials::InputPaymentCredentials { save, data } => {
                Self::New(InputCredentialsNew {
                    data: data_of(data),
                    allow_save: *save,
                    raw: Some(Box::new(raw)),
                })
            }
            RawInputPaymentCredentials::InputPaymentCredentialsApplePay { payment_data } => {
                Self::ApplePay(InputCredentialsApplePay {
                    data: data_of(payment_data),
                    raw: Some(Box::new(raw)),
                })
            }
            RawInputPaymentCredentials::InputPaymentCredentialsGooglePay { payment_token } => {
                Self::GooglePay(InputCredentialsGooglePay {
                    data: data_of(payment_token),
                    raw: Some(Box::new(raw)),
                })
            }
        }
    }

    /// Raw constructor, or `None` while saved credentials still
    /// need the client password exchange.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputPaymentCredentials> {
        match self {
            Self::ApplePay(credentials) => Some(credentials.to_raw()),
            Self::GooglePay(credentials) => Some(credentials.to_raw()),
            Self::New(credentials) => Some(credentials.to_raw()),
            Self::Saved(credentials) => credentials.to_raw(),
        }
    }
}

/// An invoice from a message or a paid-media purchase,
/// Kurigram's `InputInvoiceMessage`.
///
/// Kurigram's `write(client)` resolves `chat_id` through the
/// client. That resolution is client work for the methods phase,
/// so [`Self::to_raw`] returns the preserved raw constructor or
/// `None`; no access hash is invented here.
#[derive(Debug, Clone, PartialEq)]
pub struct InputInvoiceMessage {
    /// Target chat, as given; `None` only when a received raw
    /// peer names no chat id (self, empty, or from-message forms).
    pub chat_id: Option<ChatReference>,
    /// Unique message identifier.
    pub message_id: i32,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputInvoice>>,
}

impl InputInvoiceMessage {
    #[must_use]
    pub fn new(chat_id: ChatReference, message_id: i32) -> Self {
        Self {
            chat_id: Some(chat_id),
            message_id,
            raw: None,
        }
    }

    /// Raw constructor as received, or `None` before the client
    /// resolves the peer.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputInvoice> {
        self.raw.as_deref().cloned()
    }
}

/// An invoice from a link, Kurigram's `InputInvoiceName`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputInvoiceName {
    /// The name of the invoice or the link itself.
    pub name: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawInputInvoice>>,
}

/// The slug Kurigram's `InputInvoiceName.write` extracts: a
/// `t.me/$slug`-style link (optional scheme, optional `www.`,
/// `t`/`telegram` on `org`/`me`/`dog`) yields its slug, and
/// anything else is the slug as given. Mirrors the anchored
/// regular expression in Kurigram exactly.
fn invoice_slug(name: &str) -> &str {
    let rest = name
        .strip_prefix("https://")
        .or_else(|| name.strip_prefix("http://"))
        .unwrap_or(name);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    for host in [
        "t.org/$",
        "t.me/$",
        "t.dog/$",
        "telegram.org/$",
        "telegram.me/$",
        "telegram.dog/$",
    ] {
        if let Some(slug) = rest.strip_prefix(host)
            && !slug.is_empty()
            && slug
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return slug;
        }
    }
    name
}

impl InputInvoiceName {
    #[must_use]
    pub fn new(name: String) -> Self {
        Self { name, raw: None }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawInputInvoice {
        if let Some(raw) = &self.raw {
            return (**raw).clone();
        }
        RawInputInvoice::InputInvoiceSlug {
            slug: invoice_slug(&self.name).to_owned(),
        }
    }
}

/// An invoice to process, Kurigram's `InputInvoice` base.
#[derive(Debug, Clone, PartialEq)]
pub enum InputInvoice {
    Message(InputInvoiceMessage),
    Name(InputInvoiceName),
    /// A raw constructor Kurigram's base class does not name
    /// (premium gift code, Stars, star gift, and the rest),
    /// preserved whole instead of dropped or renamed.
    Other(Box<RawInputInvoice>),
}

impl InputInvoice {
    /// Convert a raw constructor, preserving it whole. Peer ids
    /// surface in marked form, matching how Kurigram presents
    /// chat ids.
    #[must_use]
    pub fn from_raw(raw: RawInputInvoice) -> Self {
        match &raw {
            RawInputInvoice::InputInvoiceMessage { peer, msg_id } => {
                let chat_id = match &**peer {
                    RawInputPeer::InputPeerUser { user_id, .. } => {
                        Some(ChatReference::Id(*user_id))
                    }
                    RawInputPeer::InputPeerChat { chat_id } => Some(ChatReference::Id(-*chat_id)),
                    RawInputPeer::InputPeerChannel { channel_id, .. } => {
                        Some(ChatReference::Id(-1_000_000_000_000 - *channel_id))
                    }
                    _ => None,
                };
                Self::Message(InputInvoiceMessage {
                    chat_id,
                    message_id: *msg_id,
                    raw: Some(Box::new(raw)),
                })
            }
            RawInputInvoice::InputInvoiceSlug { slug } => Self::Name(InputInvoiceName {
                name: slug.clone(),
                raw: Some(Box::new(raw)),
            }),
            _ => Self::Other(Box::new(raw)),
        }
    }

    /// Raw constructor, or `None` while a message invoice still
    /// needs the client to resolve its peer.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputInvoice> {
        match self {
            Self::Message(invoice) => invoice.to_raw(),
            Self::Name(invoice) => Some(invoice.to_raw()),
            Self::Other(raw) => Some((**raw).clone()),
        }
    }
}

/// Content of an invoice message sent as an inline query result,
/// Kurigram's `InputInvoiceMessageContent`.
///
/// Kurigram's `write(client, reply_markup)` reads `test_mode`
/// from the client and takes the reply markup as an argument;
/// both are explicit parameters of [`Self::to_raw`] here.
#[derive(Clone, Default, PartialEq)]
pub struct InputInvoiceMessageContent {
    /// Product name, 1-32 characters.
    pub title: String,
    /// Product description, 1-255 characters.
    pub description: String,
    /// Bot-defined invoice payload, 1-128 bytes, exact bytes.
    /// Kurigram also accepts text and encodes it as UTF-8.
    pub payload: Vec<u8>,
    /// Three-letter ISO 4217 currency code, or `XTR` for
    /// Telegram Stars.
    pub currency: String,
    /// Price breakdown; exactly one item for Telegram Stars.
    pub prices: Vec<LabeledPrice>,
    /// Payment provider token from `@BotFather`; empty or absent
    /// for Telegram Stars. Redacted from `Debug`.
    pub provider_token: Option<String>,
    /// Maximum accepted tip amount in the smallest currency
    /// units.
    pub max_tip_amount: Option<i64>,
    /// Suggested tip amounts in the smallest currency units.
    pub suggested_tip_amounts: Option<Vec<i64>>,
    /// JSON-serialized data shared with the payment provider.
    pub provider_data: Option<String>,
    /// URL of the product photo.
    pub photo_url: Option<String>,
    /// Photo size in bytes.
    pub photo_size: Option<i32>,
    /// Photo width.
    pub photo_width: Option<i32>,
    /// Photo height.
    pub photo_height: Option<i32>,
    /// Require the user's full name to complete the order.
    pub need_name: Option<bool>,
    /// Require the user's phone number to complete the order.
    pub need_phone_number: Option<bool>,
    /// Require the user's email address to complete the order.
    pub need_email: Option<bool>,
    /// Require the user's shipping address to complete the
    /// order.
    pub need_shipping_address: Option<bool>,
    /// Send the user's phone number to the provider.
    pub send_phone_number_to_provider: Option<bool>,
    /// Send the user's email address to the provider.
    pub send_email_to_provider: Option<bool>,
    /// The final price depends on the shipping method.
    pub is_flexible: Option<bool>,
}

impl fmt::Debug for InputInvoiceMessageContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputInvoiceMessageContent")
            .field("title", &self.title)
            .field("description", &self.description)
            .field("payload", &self.payload)
            .field("currency", &self.currency)
            .field("prices", &self.prices)
            .field(
                "provider_token",
                &self.provider_token.as_ref().map(|_| "<redacted>"),
            )
            .field("max_tip_amount", &self.max_tip_amount)
            .field("suggested_tip_amounts", &self.suggested_tip_amounts)
            .field("provider_data", &self.provider_data)
            .field("photo_url", &self.photo_url)
            .field("photo_size", &self.photo_size)
            .field("photo_width", &self.photo_width)
            .field("photo_height", &self.photo_height)
            .field("need_name", &self.need_name)
            .field("need_phone_number", &self.need_phone_number)
            .field("need_email", &self.need_email)
            .field("need_shipping_address", &self.need_shipping_address)
            .field(
                "send_phone_number_to_provider",
                &self.send_phone_number_to_provider,
            )
            .field("send_email_to_provider", &self.send_email_to_provider)
            .field("is_flexible", &self.is_flexible)
            .finish()
    }
}

impl InputInvoiceMessageContent {
    /// Build the raw inline invoice message exactly as
    /// Kurigram's `write` does: the photo becomes an
    /// `InputWebDocument` with `image/jpg` mime type, an absent
    /// or empty provider token becomes the empty string, absent
    /// or empty provider data becomes `"{}"`, and suggested tips
    /// without a maximum set the maximum to 0 (Kurigram's
    /// `get_max_tip_amount`, because both fields share one TL
    /// flag bit).
    ///
    /// # Errors
    /// Returns an error when `photo_url` is set without the
    /// photo size and dimensions the raw constructor requires
    /// (Kurigram passes `None` into those integer fields), or
    /// when the reply markup fails to write.
    pub fn to_raw(
        &self,
        test_mode: bool,
        reply_markup: Option<&ReplyMarkup>,
    ) -> Result<RawInputBotInlineMessage, String> {
        let photo = match &self.photo_url {
            Some(url) => {
                let (Some(size), Some(width), Some(height)) =
                    (self.photo_size, self.photo_width, self.photo_height)
                else {
                    return Err(
                        "photo_url requires photo_size, photo_width and photo_height".to_owned(),
                    );
                };
                Some(Box::new(RawInputWebDocument::InputWebDocument {
                    url: url.clone(),
                    size,
                    mime_type: "image/jpg".to_owned(),
                    attributes: vec![Box::new(RawDocumentAttribute::DocumentAttributeImageSize {
                        w: width,
                        h: height,
                    })],
                }))
            }
            None => None,
        };
        let max_tip_amount = match (self.max_tip_amount, &self.suggested_tip_amounts) {
            (None, Some(suggested)) if !suggested.is_empty() => Some(0),
            (max, _) => max,
        };
        let suggested_tip_amounts = if max_tip_amount.is_some() {
            Some(self.suggested_tip_amounts.clone().unwrap_or_default())
        } else {
            None
        };
        Ok(
            RawInputBotInlineMessage::InputBotInlineMessageMediaInvoice {
                title: self.title.clone(),
                description: self.description.clone(),
                photo,
                invoice: Box::new(RawInvoice::Invoice {
                    test: test_mode,
                    name_requested: self.need_name.unwrap_or_default(),
                    phone_requested: self.need_phone_number.unwrap_or_default(),
                    email_requested: self.need_email.unwrap_or_default(),
                    shipping_address_requested: self.need_shipping_address.unwrap_or_default(),
                    flexible: self.is_flexible.unwrap_or_default(),
                    phone_to_provider: self.send_phone_number_to_provider.unwrap_or_default(),
                    email_to_provider: self.send_email_to_provider.unwrap_or_default(),
                    recurring: false,
                    currency: self.currency.clone(),
                    prices: self
                        .prices
                        .iter()
                        .map(|price| Box::new(price.to_raw()))
                        .collect(),
                    max_tip_amount,
                    suggested_tip_amounts,
                    terms_url: None,
                    subscription_period: None,
                }),
                payload: self.payload.clone(),
                provider: self.provider_token.clone().unwrap_or_default(),
                provider_data: Box::new(data_json(match &self.provider_data {
                    Some(data) if !data.is_empty() => data,
                    _ => "{}",
                })),
                reply_markup: match reply_markup {
                    Some(markup) => Some(Box::new(markup.to_raw()?)),
                    None => None,
                },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_credentials_constructor_roundtrips_whole() {
        let raws = vec![
            RawInputPaymentCredentials::InputPaymentCredentialsSaved {
                id: "saved-1".to_owned(),
                tmp_password: vec![1, 2, 3],
            },
            RawInputPaymentCredentials::InputPaymentCredentials {
                save: true,
                data: Box::new(data_json("{\"token\":\"x\"}")),
            },
            RawInputPaymentCredentials::InputPaymentCredentialsApplePay {
                payment_data: Box::new(data_json("{\"apple\":1}")),
            },
            RawInputPaymentCredentials::InputPaymentCredentialsGooglePay {
                payment_token: Box::new(data_json("{\"google\":1}")),
            },
        ];
        for raw in raws {
            assert_eq!(InputCredentials::from_raw(raw.clone()).to_raw(), Some(raw));
        }
        let saved = InputCredentialsSaved::new("saved-1".to_owned(), "hunter2".to_owned());
        assert_eq!(saved.to_raw(), None);
        assert!(!format!("{saved:?}").contains("hunter2"));
    }

    #[test]
    fn invoice_slug_matches_kurigram_regex() {
        for (name, slug) in [
            ("https://t.me/$abc-DEF_123", "abc-DEF_123"),
            ("http://www.telegram.org/$xyz", "xyz"),
            ("t.dog/$a", "a"),
            ("telegram.me/$b-2", "b-2"),
            ("plain-slug", "plain-slug"),
            // Not a full match: the name is the slug as given.
            ("https://t.me/$abc/extra", "https://t.me/$abc/extra"),
            ("https://example.com/$abc", "https://example.com/$abc"),
            ("t.me/abc", "t.me/abc"),
        ] {
            assert_eq!(invoice_slug(name), slug, "{name}");
        }
    }

    #[test]
    fn invoice_constructors_roundtrip_and_unresolved_invents_nothing() {
        let message = RawInputInvoice::InputInvoiceMessage {
            peer: Box::new(RawInputPeer::InputPeerChannel {
                channel_id: 1001,
                access_hash: 7,
            }),
            msg_id: 55,
        };
        let parsed = InputInvoice::from_raw(message.clone());
        match &parsed {
            InputInvoice::Message(invoice) => {
                assert_eq!(invoice.chat_id, Some(ChatReference::Id(-1_000_000_001_001)));
                assert_eq!(invoice.message_id, 55);
            }
            other => panic!("expected message invoice, got {other:?}"),
        }
        assert_eq!(parsed.to_raw(), Some(message));

        let other = RawInputInvoice::InputInvoiceChatInviteSubscription {
            hash: "invite-hash".to_owned(),
        };
        assert_eq!(InputInvoice::from_raw(other.clone()).to_raw(), Some(other));

        let unresolved =
            InputInvoiceMessage::new(ChatReference::Username("somechat".to_owned()), 55);
        assert_eq!(unresolved.to_raw(), None);
    }

    #[test]
    fn invoice_content_writes_like_kurigram() {
        let content = InputInvoiceMessageContent {
            title: "Product".to_owned(),
            description: "Description".to_owned(),
            payload: b"payload-1".to_vec(),
            currency: "USD".to_owned(),
            prices: vec![LabeledPrice {
                label: "Product".to_owned(),
                amount: 145,
            }],
            suggested_tip_amounts: Some(vec![50, 100]),
            need_name: Some(true),
            ..Default::default()
        };
        let raw = content.to_raw(true, None).unwrap();
        let RawInputBotInlineMessage::InputBotInlineMessageMediaInvoice {
            photo,
            invoice,
            payload,
            provider,
            provider_data,
            reply_markup,
            ..
        } = raw
        else {
            panic!("expected media invoice, got {raw:?}");
        };
        assert_eq!(photo, None);
        assert_eq!(payload, b"payload-1".to_vec());
        assert_eq!(provider, "");
        assert_eq!(data_of(&provider_data), "{}");
        assert_eq!(reply_markup, None);
        let RawInvoice::Invoice {
            test,
            name_requested,
            max_tip_amount,
            suggested_tip_amounts,
            ..
        } = *invoice;
        assert!(test);
        assert!(name_requested);
        // Suggested tips without a maximum set it to 0, exactly
        // Kurigram's get_max_tip_amount.
        assert_eq!(max_tip_amount, Some(0));
        assert_eq!(suggested_tip_amounts, Some(vec![50, 100]));

        let photo_without_size = InputInvoiceMessageContent {
            photo_url: Some("https://example.com/p.jpg".to_owned()),
            ..content.clone()
        };
        assert!(photo_without_size.to_raw(false, None).is_err());
        assert!(
            !format!(
                "{:?}",
                InputInvoiceMessageContent {
                    provider_token: Some("provider-secret".to_owned()),
                    ..content
                }
            )
            .contains("provider-secret")
        );
    }
}
