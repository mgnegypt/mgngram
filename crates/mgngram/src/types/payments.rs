//! Payment and Stars types, Kurigram's payment types at `778ab4d`:
//! [`LabeledPrice`], [`ShippingAddress`], [`OrderInfo`],
//! [`ShippingOption`], [`SuccessfulPayment`], [`RefundedPayment`],
//! [`PreCheckoutQuery`], [`ShippingQuery`], [`PurchasedPaidMedia`],
//! [`PaymentForm`], [`PaymentOption`], [`PaymentResult`],
//! [`SavedCredentials`] and [`StarAmount`].
//!
//! Field extraction mirrors Kurigram's `_parse`/`write`: a payload
//! Kurigram decodes to text when it can and keeps as bytes when it
//! cannot stays exact bytes here, fields a constructor does not
//! carry stay `None`, and the whole raw constructor is preserved in
//! each type's `raw` field so nothing is dropped in either
//! direction. Dates stay unix timestamps; the datetime surface
//! lands with the methods that expose it. Bound methods
//! (`answer`) land with the methods phase.

use crate::enums::PaymentFormType;
use crate::types::{Invoice, User};
use mgngram_tl::generated::types::payments::{
    PaymentForm as RawPaymentForm, PaymentResult as RawPaymentResult,
};
use mgngram_tl::generated::types::{
    LabeledPrice as RawLabeledPrice, MessageAction as RawMessageAction,
    PaymentCharge as RawPaymentCharge, PaymentFormMethod as RawPaymentFormMethod,
    PaymentRequestedInfo as RawPaymentRequestedInfo,
    PaymentSavedCredentials as RawPaymentSavedCredentials, PostAddress as RawPostAddress,
    ShippingOption as RawShippingOption, StarsAmount as RawStarsAmount, Update as RawUpdate,
    User as RawUser, WebDocument as RawWebDocument,
};

fn resolve_user(users: &[Box<RawUser>], user_id: i64) -> Option<User> {
    users
        .iter()
        .find(|user| matches!(&***user, RawUser::User { id, .. } if *id == user_id))
        .and_then(|user| User::from_raw((**user).clone()))
}

/// One portion of a price, Kurigram's `LabeledPrice`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LabeledPrice {
    pub label: String,
    /// Price in the smallest units of the currency.
    pub amount: i64,
}

impl LabeledPrice {
    #[must_use]
    pub fn from_raw(raw: &RawLabeledPrice) -> Self {
        let RawLabeledPrice::LabeledPrice { label, amount } = raw;
        Self {
            label: label.clone(),
            amount: *amount,
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawLabeledPrice {
        RawLabeledPrice::LabeledPrice {
            label: self.label.clone(),
            amount: self.amount,
        }
    }
}

/// A shipping address, Kurigram's `ShippingAddress`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShippingAddress {
    pub country_code: String,
    pub state: String,
    pub city: String,
    pub street_line1: String,
    pub street_line2: String,
    pub post_code: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPostAddress>>,
}

impl ShippingAddress {
    #[must_use]
    pub fn from_raw(raw: &RawPostAddress) -> Self {
        let RawPostAddress::PostAddress {
            street_line1,
            street_line2,
            city,
            state,
            country_iso2,
            post_code,
        } = raw;
        Self {
            country_code: country_iso2.clone(),
            state: state.clone(),
            city: city.clone(),
            street_line1: street_line1.clone(),
            street_line2: street_line2.clone(),
            post_code: post_code.clone(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPostAddress {
        RawPostAddress::PostAddress {
            street_line1: self.street_line1.clone(),
            street_line2: self.street_line2.clone(),
            city: self.city.clone(),
            state: self.state.clone(),
            country_iso2: self.country_code.clone(),
            post_code: self.post_code.clone(),
        }
    }
}

/// Order information, Kurigram's `OrderInfo`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrderInfo {
    pub name: Option<String>,
    pub phone_number: Option<String>,
    pub email: Option<String>,
    pub shipping_address: Option<ShippingAddress>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPaymentRequestedInfo>>,
}

impl OrderInfo {
    #[must_use]
    pub fn from_raw(raw: &RawPaymentRequestedInfo) -> Self {
        let RawPaymentRequestedInfo::PaymentRequestedInfo {
            name,
            phone,
            email,
            shipping_address,
        } = raw;
        Self {
            name: name.clone(),
            phone_number: phone.clone(),
            email: email.clone(),
            shipping_address: shipping_address.as_deref().map(ShippingAddress::from_raw),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPaymentRequestedInfo {
        RawPaymentRequestedInfo::PaymentRequestedInfo {
            name: self.name.clone(),
            phone: self.phone_number.clone(),
            email: self.email.clone(),
            shipping_address: self
                .shipping_address
                .as_ref()
                .map(|address| Box::new(address.to_raw())),
        }
    }
}

/// One shipping option, Kurigram's `ShippingOption`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShippingOption {
    pub id: String,
    pub title: String,
    pub prices: Vec<LabeledPrice>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawShippingOption>>,
}

impl ShippingOption {
    #[must_use]
    pub fn from_raw(raw: &RawShippingOption) -> Self {
        let RawShippingOption::ShippingOption { id, title, prices } = raw;
        Self {
            id: id.clone(),
            title: title.clone(),
            prices: prices
                .iter()
                .map(|price| LabeledPrice::from_raw(price))
                .collect(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawShippingOption {
        RawShippingOption::ShippingOption {
            id: self.id.clone(),
            title: self.title.clone(),
            prices: self
                .prices
                .iter()
                .map(|price| Box::new(price.to_raw()))
                .collect(),
        }
    }
}

/// Saved payment credentials, Kurigram's `SavedCredentials`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavedCredentials {
    pub id: String,
    pub title: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPaymentSavedCredentials>>,
}

impl SavedCredentials {
    #[must_use]
    pub fn from_raw(raw: &RawPaymentSavedCredentials) -> Self {
        let RawPaymentSavedCredentials::PaymentSavedCredentialsCard { id, title } = raw;
        Self {
            id: id.clone(),
            title: title.clone(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPaymentSavedCredentials {
        RawPaymentSavedCredentials::PaymentSavedCredentialsCard {
            id: self.id.clone(),
            title: self.title.clone(),
        }
    }
}

/// An additional payment option, Kurigram's `PaymentOption`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaymentOption {
    pub title: String,
    pub url: String,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawPaymentFormMethod>>,
}

impl PaymentOption {
    #[must_use]
    pub fn from_raw(raw: &RawPaymentFormMethod) -> Self {
        let RawPaymentFormMethod::PaymentFormMethod { url, title } = raw;
        Self {
            title: title.clone(),
            url: url.clone(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawPaymentFormMethod {
        RawPaymentFormMethod::PaymentFormMethod {
            url: self.url.clone(),
            title: self.title.clone(),
        }
    }
}

/// A Stars amount, Kurigram's `StarAmount`. The TON constructor is
/// not a star amount: Kurigram's `_parse` returns `None` for it,
/// and so does [`StarAmount::from_raw`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StarAmount {
    pub star_count: Option<i64>,
    pub nanostar_count: Option<i32>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawStarsAmount>>,
}

impl StarAmount {
    #[must_use]
    pub fn from_raw(raw: &RawStarsAmount) -> Option<Self> {
        let RawStarsAmount::StarsAmount { amount, nanos } = raw else {
            return None;
        };
        Some(Self {
            star_count: Some(*amount),
            nanostar_count: Some(*nanos),
            raw: Some(Box::new(raw.clone())),
        })
    }

    /// Rebuild the raw constructor; `None` when no star count is
    /// set, instead of inventing an amount.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawStarsAmount> {
        self.star_count.map(|amount| RawStarsAmount::StarsAmount {
            amount,
            nanos: self.nanostar_count.unwrap_or_default(),
        })
    }
}

fn charge_ids(charge: &RawPaymentCharge) -> (Option<String>, Option<String>) {
    let RawPaymentCharge::PaymentCharge {
        id,
        provider_charge_id,
    } = charge;
    (Some(id.clone()), Some(provider_charge_id.clone()))
}

/// A successful payment, Kurigram's `SuccessfulPayment`. Fields
/// only the `PaymentSentMe` constructor carries stay `None` for
/// `PaymentSent`, exactly as Kurigram leaves them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SuccessfulPayment {
    pub currency: String,
    pub total_amount: i64,
    /// Exact payload bytes; Kurigram decodes to text when it can.
    pub invoice_payload: Option<Vec<u8>>,
    pub telegram_payment_charge_id: Option<String>,
    pub provider_payment_charge_id: Option<String>,
    pub shipping_option_id: Option<String>,
    pub order_info: Option<OrderInfo>,
    pub is_recurring: Option<bool>,
    pub is_first_recurring: Option<bool>,
    pub invoice_slug: Option<String>,
    /// Unix time the subscription expires; `None` when absent.
    pub subscription_expiration_date: Option<i32>,
    /// Whole raw service action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl SuccessfulPayment {
    #[must_use]
    pub fn from_raw(raw: &RawMessageAction) -> Option<Self> {
        match raw {
            RawMessageAction::MessageActionPaymentSentMe {
                recurring_init,
                recurring_used,
                currency,
                total_amount,
                payload,
                info,
                shipping_option_id,
                charge,
                subscription_until_date,
            } => {
                let (telegram_id, provider_id) = charge_ids(charge);
                Some(Self {
                    currency: currency.clone(),
                    total_amount: *total_amount,
                    invoice_payload: Some(payload.clone()),
                    telegram_payment_charge_id: telegram_id,
                    provider_payment_charge_id: provider_id,
                    shipping_option_id: shipping_option_id.clone(),
                    order_info: info.as_deref().map(OrderInfo::from_raw),
                    is_recurring: Some(*recurring_used),
                    is_first_recurring: Some(*recurring_init),
                    invoice_slug: None,
                    subscription_expiration_date: *subscription_until_date,
                    raw: Some(Box::new(raw.clone())),
                })
            }
            RawMessageAction::MessageActionPaymentSent {
                recurring_init,
                recurring_used,
                currency,
                total_amount,
                invoice_slug,
                subscription_until_date,
            } => Some(Self {
                currency: currency.clone(),
                total_amount: *total_amount,
                is_recurring: Some(*recurring_used),
                is_first_recurring: Some(*recurring_init),
                invoice_slug: invoice_slug.clone(),
                subscription_expiration_date: *subscription_until_date,
                raw: Some(Box::new(raw.clone())),
                ..Self::default()
            }),
            _ => None,
        }
    }
}

/// A refunded payment, Kurigram's `RefundedPayment`. The refunded
/// peer Kurigram does not expose stays in `raw`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RefundedPayment {
    pub currency: String,
    pub total_amount: i64,
    /// Exact payload bytes; Kurigram decodes to text when it can.
    pub invoice_payload: Option<Vec<u8>>,
    pub telegram_payment_charge_id: Option<String>,
    pub provider_payment_charge_id: Option<String>,
    /// Whole raw service action as received.
    pub raw: Option<Box<RawMessageAction>>,
}

impl RefundedPayment {
    #[must_use]
    pub fn from_raw(raw: &RawMessageAction) -> Option<Self> {
        let RawMessageAction::MessageActionPaymentRefunded {
            currency,
            total_amount,
            payload,
            charge,
            ..
        } = raw
        else {
            return None;
        };
        let (telegram_id, provider_id) = charge_ids(charge);
        Some(Self {
            currency: currency.clone(),
            total_amount: *total_amount,
            invoice_payload: payload.clone(),
            telegram_payment_charge_id: telegram_id,
            provider_payment_charge_id: provider_id,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A pre-checkout query, Kurigram's `PreCheckoutQuery`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreCheckoutQuery {
    /// Query identifier as text, as Kurigram exposes it.
    pub id: String,
    pub from_user: Option<User>,
    pub from_user_id: i64,
    pub currency: String,
    pub total_amount: i64,
    /// Exact payload bytes; Kurigram decodes to text when it can.
    pub invoice_payload: Vec<u8>,
    pub shipping_option_id: Option<String>,
    pub order_info: Option<OrderInfo>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl PreCheckoutQuery {
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let RawUpdate::UpdateBotPrecheckoutQuery {
            query_id,
            user_id,
            payload,
            info,
            shipping_option_id,
            currency,
            total_amount,
        } = raw
        else {
            return None;
        };
        Some(Self {
            id: query_id.to_string(),
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            currency: currency.clone(),
            total_amount: *total_amount,
            invoice_payload: payload.clone(),
            shipping_option_id: shipping_option_id.clone(),
            order_info: info.as_deref().map(OrderInfo::from_raw),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A shipping query, Kurigram's `ShippingQuery`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShippingQuery {
    /// Query identifier as text, as Kurigram exposes it.
    pub id: String,
    pub from_user: Option<User>,
    pub from_user_id: i64,
    /// Exact payload bytes; Kurigram decodes to text when it can.
    pub invoice_payload: Vec<u8>,
    pub shipping_address: Option<ShippingAddress>,
    /// Whole raw update as received.
    pub raw: Option<Box<RawUpdate>>,
}

impl ShippingQuery {
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let RawUpdate::UpdateBotShippingQuery {
            query_id,
            user_id,
            payload,
            shipping_address,
        } = raw
        else {
            return None;
        };
        Some(Self {
            id: query_id.to_string(),
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            invoice_payload: payload.clone(),
            shipping_address: Some(ShippingAddress::from_raw(shipping_address)),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// Purchased paid media, Kurigram's `PurchasedPaidMedia`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PurchasedPaidMedia {
    pub from_user: Option<User>,
    pub from_user_id: i64,
    pub payload: String,
    /// Whole raw update as received, including its `qts`.
    pub raw: Option<Box<RawUpdate>>,
}

impl PurchasedPaidMedia {
    #[must_use]
    pub fn from_raw(raw: &RawUpdate, users: &[Box<RawUser>]) -> Option<Self> {
        let RawUpdate::UpdateBotPurchasedPaidMedia {
            user_id, payload, ..
        } = raw
        else {
            return None;
        };
        Some(Self {
            from_user: resolve_user(users, *user_id),
            from_user_id: *user_id,
            payload: payload.clone(),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A payment form, Kurigram's `PaymentForm`. The photo web
/// document and the saved order info Kurigram does not expose stay
/// in `raw`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaymentForm {
    pub id: i64,
    pub form_type: Option<PaymentFormType>,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Photo web document as received.
    pub photo: Option<Box<RawWebDocument>>,
    pub seller_bot_user_id: Option<i64>,
    pub seller_bot: Option<User>,
    pub payment_provider_user_id: Option<i64>,
    pub payment_provider: Option<User>,
    pub additional_payment_options: Option<Vec<PaymentOption>>,
    pub saved_credentials: Option<Vec<SavedCredentials>>,
    pub invoice: Option<Invoice>,
    pub url: Option<String>,
    pub can_save_credentials: Option<bool>,
    pub need_password: Option<bool>,
    pub native_provider: Option<String>,
    /// Whole raw form as received.
    pub raw: Option<Box<RawPaymentForm>>,
}

impl PaymentForm {
    #[must_use]
    pub fn from_raw(raw: &RawPaymentForm) -> Self {
        match raw {
            RawPaymentForm::PaymentForm {
                can_save_credentials,
                password_missing,
                form_id,
                bot_id,
                title,
                description,
                photo,
                invoice,
                provider_id,
                url,
                native_provider,
                additional_methods,
                saved_credentials,
                users,
                ..
            } => Self {
                id: *form_id,
                form_type: Some(PaymentFormType::Regular),
                title: Some(title.clone()),
                description: Some(description.clone()),
                photo: photo.clone(),
                seller_bot_user_id: Some(*bot_id),
                seller_bot: resolve_user(users, *bot_id),
                payment_provider_user_id: Some(*provider_id),
                payment_provider: resolve_user(users, *provider_id),
                additional_payment_options: additional_methods.as_ref().and_then(|methods| {
                    let options: Vec<_> =
                        methods.iter().map(|m| PaymentOption::from_raw(m)).collect();
                    (!options.is_empty()).then_some(options)
                }),
                saved_credentials: saved_credentials.as_ref().and_then(|credentials| {
                    let saved: Vec<_> = credentials
                        .iter()
                        .map(|c| SavedCredentials::from_raw(c))
                        .collect();
                    (!saved.is_empty()).then_some(saved)
                }),
                invoice: Some(Invoice::from_raw_invoice(invoice)),
                url: Some(url.clone()),
                can_save_credentials: Some(*can_save_credentials),
                need_password: Some(*password_missing),
                native_provider: native_provider.clone(),
                raw: Some(Box::new(raw.clone())),
            },
            RawPaymentForm::PaymentFormStars {
                form_id,
                bot_id,
                title,
                description,
                photo,
                invoice,
                users,
            } => Self {
                id: *form_id,
                form_type: Some(PaymentFormType::Stars),
                title: Some(title.clone()),
                description: Some(description.clone()),
                photo: photo.clone(),
                seller_bot_user_id: Some(*bot_id),
                seller_bot: resolve_user(users, *bot_id),
                invoice: Some(Invoice::from_raw_invoice(invoice)),
                raw: Some(Box::new(raw.clone())),
                ..Self::default()
            },
            RawPaymentForm::PaymentFormStarGift { form_id, invoice } => Self {
                id: *form_id,
                // Kurigram maps the star-gift form to STAR_SUBSCRIPTION.
                form_type: Some(PaymentFormType::StarSubscription),
                invoice: Some(Invoice::from_raw_invoice(invoice)),
                raw: Some(Box::new(raw.clone())),
                ..Self::default()
            },
        }
    }
}

/// A payment result, Kurigram's `PaymentResult`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaymentResult {
    pub success: bool,
    pub verification_url: Option<String>,
    /// Whole raw result as received, including its updates.
    pub raw: Option<Box<RawPaymentResult>>,
}

impl PaymentResult {
    #[must_use]
    pub fn from_raw(raw: &RawPaymentResult) -> Self {
        match raw {
            RawPaymentResult::PaymentVerificationNeeded { url } => Self {
                success: false,
                verification_url: Some(url.clone()),
                raw: Some(Box::new(raw.clone())),
            },
            RawPaymentResult::PaymentResult { .. } => Self {
                success: true,
                verification_url: None,
                raw: Some(Box::new(raw.clone())),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::Invoice as RawInvoice;
    use mgngram_tl::generated::types::PaymentCharge as RawCharge;

    #[test]
    fn labeled_price_and_shipping_option_roundtrip() {
        let raw = RawShippingOption::ShippingOption {
            id: "fast".to_owned(),
            title: "Fast".to_owned(),
            prices: vec![Box::new(RawLabeledPrice::LabeledPrice {
                label: "Item".to_owned(),
                amount: 145,
            })],
        };
        let option = ShippingOption::from_raw(&raw);
        assert_eq!(option.prices[0].amount, 145);
        assert_eq!(option.to_raw(), raw);
    }

    #[test]
    fn order_info_roundtrip_keeps_absent_fields_absent() {
        let raw = RawPaymentRequestedInfo::PaymentRequestedInfo {
            name: Some("Mahmoud".to_owned()),
            phone: None,
            email: None,
            shipping_address: Some(Box::new(RawPostAddress::PostAddress {
                street_line1: "1 Street".to_owned(),
                street_line2: String::new(),
                city: "Cairo".to_owned(),
                state: String::new(),
                country_iso2: "EG".to_owned(),
                post_code: "11511".to_owned(),
            })),
        };
        let info = OrderInfo::from_raw(&raw);
        assert_eq!(info.phone_number, None);
        assert_eq!(
            info.shipping_address
                .as_ref()
                .map(|a| a.country_code.as_str()),
            Some("EG")
        );
        assert_eq!(info.to_raw(), raw);
    }

    #[test]
    fn successful_payment_sent_leaves_me_fields_none() {
        let raw = RawMessageAction::MessageActionPaymentSent {
            recurring_init: true,
            recurring_used: false,
            currency: "XTR".to_owned(),
            total_amount: 50,
            invoice_slug: Some("slug".to_owned()),
            subscription_until_date: Some(1_800_000_000),
        };
        let payment = SuccessfulPayment::from_raw(&raw).expect("payment parses");
        assert_eq!(payment.invoice_payload, None);
        assert_eq!(payment.telegram_payment_charge_id, None);
        assert_eq!(payment.is_first_recurring, Some(true));
        assert_eq!(payment.raw.as_deref(), Some(&raw));
    }

    #[test]
    fn successful_payment_sent_me_and_refund_parse_charge() {
        let charge = Box::new(RawCharge::PaymentCharge {
            id: "tg".to_owned(),
            provider_charge_id: "prov".to_owned(),
        });
        let raw = RawMessageAction::MessageActionPaymentSentMe {
            recurring_init: false,
            recurring_used: false,
            currency: "USD".to_owned(),
            total_amount: 145,
            payload: vec![0xff, 0x00],
            info: None,
            shipping_option_id: None,
            charge: charge.clone(),
            subscription_until_date: None,
        };
        let payment = SuccessfulPayment::from_raw(&raw).expect("payment parses");
        assert_eq!(payment.invoice_payload, Some(vec![0xff, 0x00]));
        assert_eq!(payment.telegram_payment_charge_id.as_deref(), Some("tg"));

        let refund_raw = RawMessageAction::MessageActionPaymentRefunded {
            peer: Box::new(mgngram_tl::generated::types::Peer::PeerUser { user_id: 7 }),
            currency: "USD".to_owned(),
            total_amount: 145,
            payload: None,
            charge,
        };
        let refund = RefundedPayment::from_raw(&refund_raw).expect("refund parses");
        assert_eq!(refund.invoice_payload, None);
        assert_eq!(refund.provider_payment_charge_id.as_deref(), Some("prov"));
    }

    #[test]
    fn queries_parse_ids_and_payloads() {
        let pre = RawUpdate::UpdateBotPrecheckoutQuery {
            query_id: 42,
            user_id: 7,
            payload: b"payload".to_vec(),
            info: None,
            shipping_option_id: Some("fast".to_owned()),
            currency: "USD".to_owned(),
            total_amount: 145,
        };
        let query = PreCheckoutQuery::from_raw(&pre, &[]).expect("query parses");
        assert_eq!(query.id, "42");
        assert_eq!(query.from_user, None);
        assert_eq!(query.from_user_id, 7);

        let purchased = RawUpdate::UpdateBotPurchasedPaidMedia {
            user_id: 7,
            payload: "media".to_owned(),
            qts: 3,
        };
        let media = PurchasedPaidMedia::from_raw(&purchased, &[]).expect("media parses");
        assert_eq!(media.payload, "media");
        assert_eq!(media.raw.as_deref(), Some(&purchased));
    }

    #[test]
    fn star_amount_ton_is_none_like_kurigram() {
        let ton = RawStarsAmount::StarsTonAmount { amount: 5 };
        assert_eq!(StarAmount::from_raw(&ton), None);
        let stars = RawStarsAmount::StarsAmount {
            amount: 5,
            nanos: 250,
        };
        let parsed = StarAmount::from_raw(&stars).expect("stars parse");
        assert_eq!(parsed.to_raw(), Some(stars));
    }

    #[test]
    fn payment_form_stars_and_result_parse() {
        let form = RawPaymentForm::PaymentFormStars {
            form_id: 9,
            bot_id: 7,
            title: "Title".to_owned(),
            description: "Desc".to_owned(),
            photo: None,
            invoice: Box::new(RawInvoice::Invoice {
                test: false,
                name_requested: false,
                phone_requested: false,
                email_requested: false,
                shipping_address_requested: false,
                flexible: false,
                phone_to_provider: false,
                email_to_provider: false,
                recurring: false,
                currency: "XTR".to_owned(),
                prices: vec![Box::new(RawLabeledPrice::LabeledPrice {
                    label: "Item".to_owned(),
                    amount: 50,
                })],
                max_tip_amount: None,
                suggested_tip_amounts: None,
                terms_url: None,
                subscription_period: None,
            }),
            users: Vec::new(),
        };
        let parsed = PaymentForm::from_raw(&form);
        assert_eq!(parsed.form_type, Some(PaymentFormType::Stars));
        assert_eq!(
            parsed
                .invoice
                .as_ref()
                .and_then(|i| i.prices.as_ref())
                .map(Vec::len),
            Some(1)
        );

        let result = RawPaymentResult::PaymentVerificationNeeded {
            url: "https://example.com".to_owned(),
        };
        let parsed = PaymentResult::from_raw(&result);
        assert!(!parsed.success);
        assert_eq!(
            parsed.verification_url.as_deref(),
            Some("https://example.com")
        );
    }
}
