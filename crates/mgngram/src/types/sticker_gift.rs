//! Stickers and gifts types, Kurigram's stickers/gifts family
//! (batch 20): `StickerSet`, `InputSticker`, the `Gift` family with
//! its attributes, auctions, resale and upgrade helpers, gift codes,
//! gifted premium/stars/grams actions, craft results, and
//! `AcceptedGiftTypes`.
//!
//! Kurigram resolves `Chat`/`User` objects from the users/chats maps
//! and fetches a random premium-gift sticker inside several parsers.
//! Those are client-layer work: peers stay explicit `*_id` fields
//! here and `sticker` stays absent where Kurigram would fetch one,
//! never invented. Dates are Unix timestamps; a zero or absent
//! timestamp stays absent, matching Kurigram's
//! `timestamp_to_datetime`. Whole raw constructors are preserved
//! wherever Kurigram keeps them.

use crate::enums::{
    GiftAttributeType, GiftPurchaseOfferState, GiftType, StickerFormat, StickerType,
    UpgradedGiftOrigin,
};
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::content::FormattedText;
use crate::types::media::{MaskPosition, Sticker, Thumbnail};
use mgngram_tl::generated::types::messages::StickerSet as RawMessagesStickerSet;
use mgngram_tl::generated::types::payments::{
    CheckedGiftCode as RawCheckedGiftCode, StarGiftUpgradeAttributes as RawUpgradeAttributes,
    StarGiftUpgradePreview as RawUpgradePreview,
    UniqueStarGiftValueInfo as RawUniqueStarGiftValueInfo,
};
use mgngram_tl::generated::types::{
    AuctionBidLevel as RawAuctionBidLevel, DisallowedGiftsSettings as RawDisallowedGifts,
    InputStickerSetItem as RawInputStickerSetItem, MessageAction as RawMessageAction,
    SavedStarGift as RawSavedStarGift, StarGift as RawStarGift,
    StarGiftAttribute as RawStarGiftAttribute, StarGiftAttributeId as RawStarGiftAttributeId,
    StarGiftAttributeRarity as RawStarGiftAttributeRarity,
    StarGiftAuctionRound as RawStarGiftAuctionRound,
    StarGiftAuctionState as RawStarGiftAuctionState, StarGiftCollection as RawStarGiftCollection,
    StarGiftUpgradePrice as RawStarGiftUpgradePrice, StarsAmount as RawStarsAmount,
    StickerSet as RawStickerSet,
};

fn ts(value: Option<i32>) -> Option<i32> {
    value.filter(|v| *v != 0)
}

fn month_count(days: i32) -> i32 {
    // Kurigram `get_premium_duration_month_count`.
    (days / 30).max(1)
}

/// Kurigram's `AcceptedGiftTypes`, the inverse of the raw
/// `DisallowedGiftsSettings`. An absent flag writes as disallowed,
/// exactly Kurigram's `write` (`not None` is true).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AcceptedGiftTypes {
    pub unlimited_gifts: Option<bool>,
    pub limited_gifts: Option<bool>,
    pub upgraded_gifts: Option<bool>,
    pub gifts_from_channels: Option<bool>,
    pub premium_subscription: Option<bool>,
}

impl AcceptedGiftTypes {
    #[must_use]
    pub fn from_raw(raw: &RawDisallowedGifts) -> Self {
        let RawDisallowedGifts::DisallowedGiftsSettings {
            disallow_unlimited_stargifts,
            disallow_limited_stargifts,
            disallow_unique_stargifts,
            disallow_premium_gifts,
            disallow_stargifts_from_channels,
        } = raw;
        Self {
            unlimited_gifts: Some(!disallow_unlimited_stargifts),
            limited_gifts: Some(!disallow_limited_stargifts),
            upgraded_gifts: Some(!disallow_unique_stargifts),
            gifts_from_channels: Some(!disallow_stargifts_from_channels),
            premium_subscription: Some(!disallow_premium_gifts),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawDisallowedGifts {
        RawDisallowedGifts::DisallowedGiftsSettings {
            disallow_unlimited_stargifts: !self.unlimited_gifts.unwrap_or(false),
            disallow_limited_stargifts: !self.limited_gifts.unwrap_or(false),
            disallow_unique_stargifts: !self.upgraded_gifts.unwrap_or(false),
            disallow_premium_gifts: !self.premium_subscription.unwrap_or(false),
            disallow_stargifts_from_channels: !self.gifts_from_channels.unwrap_or(false),
        }
    }
}

/// Kurigram's `AuctionBid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuctionBid {
    pub star_count: i64,
    pub bid_date: Option<i32>,
    pub position: i32,
}

impl AuctionBid {
    #[must_use]
    pub fn from_raw(raw: &RawAuctionBidLevel) -> Self {
        let RawAuctionBidLevel::AuctionBidLevel { pos, amount, date } = raw;
        Self {
            star_count: *amount,
            bid_date: ts(Some(*date)),
            position: *pos,
        }
    }
}

/// Kurigram's `AuctionRound`. `extend_time`/`top_winner_count` are
/// present only on the extendable constructor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuctionRound {
    pub number: i32,
    pub duration: i32,
    pub extend_time: Option<i32>,
    pub top_winner_count: Option<i32>,
}

impl AuctionRound {
    #[must_use]
    pub fn from_raw(raw: &RawStarGiftAuctionRound) -> Self {
        match raw {
            RawStarGiftAuctionRound::StarGiftAuctionRound { num, duration } => Self {
                number: *num,
                duration: *duration,
                extend_time: None,
                top_winner_count: None,
            },
            RawStarGiftAuctionRound::StarGiftAuctionRoundExtendable {
                num,
                duration,
                extend_top,
                extend_window,
            } => Self {
                number: *num,
                duration: *duration,
                extend_time: Some(*extend_window),
                top_winner_count: Some(*extend_top),
            },
        }
    }
}

/// Kurigram's `AuctionStateActive`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuctionStateActive {
    pub start_date: Option<i32>,
    pub end_date: Option<i32>,
    pub min_bid: i64,
    pub bid_levels: Vec<AuctionBid>,
    pub top_bidder_user_ids: Vec<i64>,
    pub auction_rounds: Vec<AuctionRound>,
    pub current_round_end_date: Option<i32>,
    pub current_round_number: i32,
    pub total_round_count: i32,
    pub left_item_count: i32,
}

/// Kurigram's `AuctionStateFinished`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuctionStateFinished {
    pub start_date: Option<i32>,
    pub end_date: Option<i32>,
    pub average_price: i64,
    pub telegram_listed_item_count: Option<i32>,
    pub fragment_listed_item_count: Option<i32>,
    pub fragment_url: Option<String>,
}

/// Kurigram's `AuctionState` family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuctionState {
    Active(AuctionStateActive),
    Finished(AuctionStateFinished),
}

impl AuctionState {
    #[must_use]
    /// `None` for the not-modified constructor, which Kurigram's
    /// parser also leaves stateless.
    pub fn from_raw(raw: &RawStarGiftAuctionState) -> Option<Self> {
        Some(match raw {
            RawStarGiftAuctionState::StarGiftAuctionState {
                start_date,
                end_date,
                min_bid_amount,
                bid_levels,
                top_bidders,
                next_round_at,
                rounds,
                total_rounds,
                current_round,
                gifts_left,
                ..
            } => Self::Active(AuctionStateActive {
                start_date: ts(Some(*start_date)),
                end_date: ts(Some(*end_date)),
                min_bid: *min_bid_amount,
                bid_levels: bid_levels.iter().map(|b| AuctionBid::from_raw(b)).collect(),
                top_bidder_user_ids: top_bidders.clone(),
                auction_rounds: rounds.iter().map(|r| AuctionRound::from_raw(r)).collect(),
                current_round_end_date: ts(Some(*next_round_at)),
                current_round_number: *current_round,
                total_round_count: *total_rounds,
                left_item_count: *gifts_left,
            }),
            RawStarGiftAuctionState::StarGiftAuctionStateFinished {
                start_date,
                end_date,
                average_price,
                listed_count,
                fragment_listed_count,
                fragment_listed_url,
                ..
            } => Self::Finished(AuctionStateFinished {
                start_date: ts(Some(*start_date)),
                end_date: ts(Some(*end_date)),
                average_price: *average_price,
                telegram_listed_item_count: *listed_count,
                fragment_listed_item_count: *fragment_listed_count,
                fragment_url: fragment_listed_url.clone(),
            }),
            RawStarGiftAuctionState::StarGiftAuctionStateNotModified => return None,
        })
    }
}

/// Kurigram's `CheckedGiftCode`. `from_chat_id`/`winner_id` stay
/// explicit until the client layer resolves them from the raw
/// users/chats lists, which are preserved whole in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckedGiftCode {
    pub date: Option<i32>,
    pub month_count: i32,
    pub day_count: i32,
    pub via_giveaway: Option<bool>,
    pub from_chat_id: Option<i64>,
    pub winner_id: Option<i64>,
    pub giveaway_message_id: Option<i32>,
    pub used_date: Option<i32>,
    pub raw: Option<Box<RawCheckedGiftCode>>,
}

impl CheckedGiftCode {
    #[must_use]
    pub fn from_raw(raw: RawCheckedGiftCode) -> Self {
        let RawCheckedGiftCode::CheckedGiftCode {
            via_giveaway,
            from_id,
            giveaway_msg_id,
            to_id,
            date,
            days,
            used_date,
            ..
        } = &raw;
        Self {
            date: ts(Some(*date)),
            month_count: month_count(*days),
            day_count: *days,
            via_giveaway: Some(*via_giveaway),
            from_chat_id: from_id.as_deref().map(get_peer_id),
            winner_id: *to_id,
            giveaway_message_id: *giveaway_msg_id,
            used_date: ts(*used_date),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawCheckedGiftCode> {
        self.raw.as_deref().cloned()
    }
}

/// Kurigram's `UpgradedGiftAttributeRarityPerMille`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeRarityPerMille {
    pub per_mille: i32,
}

/// Kurigram's `UpgradedGiftAttributeRarityUncommon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeRarityUncommon;

/// Kurigram's `UpgradedGiftAttributeRarityRare`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeRarityRare;

/// Kurigram's `UpgradedGiftAttributeRarityEpic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeRarityEpic;

/// Kurigram's `UpgradedGiftAttributeRarityLegendary`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeRarityLegendary;

/// Kurigram's `UpgradedGiftAttributeRarity` family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradedGiftAttributeRarity {
    PerMille(UpgradedGiftAttributeRarityPerMille),
    Uncommon(UpgradedGiftAttributeRarityUncommon),
    Rare(UpgradedGiftAttributeRarityRare),
    Epic(UpgradedGiftAttributeRarityEpic),
    Legendary(UpgradedGiftAttributeRarityLegendary),
}

impl UpgradedGiftAttributeRarity {
    #[must_use]
    pub fn from_raw(raw: &RawStarGiftAttributeRarity) -> Self {
        match raw {
            RawStarGiftAttributeRarity::StarGiftAttributeRarity { permille } => {
                Self::PerMille(UpgradedGiftAttributeRarityPerMille {
                    per_mille: *permille,
                })
            }
            RawStarGiftAttributeRarity::StarGiftAttributeRarityUncommon => {
                Self::Uncommon(UpgradedGiftAttributeRarityUncommon)
            }
            RawStarGiftAttributeRarity::StarGiftAttributeRarityRare => {
                Self::Rare(UpgradedGiftAttributeRarityRare)
            }
            RawStarGiftAttributeRarity::StarGiftAttributeRarityEpic => {
                Self::Epic(UpgradedGiftAttributeRarityEpic)
            }
            RawStarGiftAttributeRarity::StarGiftAttributeRarityLegendary => {
                Self::Legendary(UpgradedGiftAttributeRarityLegendary)
            }
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawStarGiftAttributeRarity {
        match self {
            Self::PerMille(v) => RawStarGiftAttributeRarity::StarGiftAttributeRarity {
                permille: v.per_mille,
            },
            Self::Uncommon(_) => RawStarGiftAttributeRarity::StarGiftAttributeRarityUncommon,
            Self::Rare(_) => RawStarGiftAttributeRarity::StarGiftAttributeRarityRare,
            Self::Epic(_) => RawStarGiftAttributeRarity::StarGiftAttributeRarityEpic,
            Self::Legendary(_) => RawStarGiftAttributeRarity::StarGiftAttributeRarityLegendary,
        }
    }
}

/// Kurigram's `UpgradedGiftAttributeIdModel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeIdModel {
    pub sticker_id: i64,
}

/// Kurigram's `UpgradedGiftAttributeIdSymbol`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeIdSymbol {
    pub sticker_id: i64,
}

/// Kurigram's `UpgradedGiftAttributeIdBackdrop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradedGiftAttributeIdBackdrop {
    pub backdrop_id: i32,
}

/// Kurigram's `UpgradedGiftAttributeId` family. Kurigram's own
/// `_parse` names non-existent `UpgradedfGiftAttributeId*` classes
/// and would raise; this parse returns the real classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradedGiftAttributeId {
    Model(UpgradedGiftAttributeIdModel),
    Symbol(UpgradedGiftAttributeIdSymbol),
    Backdrop(UpgradedGiftAttributeIdBackdrop),
}

impl UpgradedGiftAttributeId {
    #[must_use]
    pub fn from_raw(raw: &RawStarGiftAttributeId) -> Self {
        match raw {
            RawStarGiftAttributeId::StarGiftAttributeIdModel { document_id } => {
                Self::Model(UpgradedGiftAttributeIdModel {
                    sticker_id: *document_id,
                })
            }
            RawStarGiftAttributeId::StarGiftAttributeIdPattern { document_id } => {
                Self::Symbol(UpgradedGiftAttributeIdSymbol {
                    sticker_id: *document_id,
                })
            }
            RawStarGiftAttributeId::StarGiftAttributeIdBackdrop { backdrop_id } => {
                Self::Backdrop(UpgradedGiftAttributeIdBackdrop {
                    backdrop_id: *backdrop_id,
                })
            }
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> RawStarGiftAttributeId {
        match self {
            Self::Model(v) => RawStarGiftAttributeId::StarGiftAttributeIdModel {
                document_id: v.sticker_id,
            },
            Self::Symbol(v) => RawStarGiftAttributeId::StarGiftAttributeIdPattern {
                document_id: v.sticker_id,
            },
            Self::Backdrop(v) => RawStarGiftAttributeId::StarGiftAttributeIdBackdrop {
                backdrop_id: v.backdrop_id,
            },
        }
    }
}

/// Kurigram's `GiftResalePriceStar`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftResalePriceStar {
    pub star_count: i64,
}

/// Kurigram's `GiftResalePriceTon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftResalePriceTon {
    pub toncoin_cent_count: i64,
}

/// Kurigram's `GiftResalePrice` family, with its `write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiftResalePrice {
    Star(GiftResalePriceStar),
    Ton(GiftResalePriceTon),
}

impl GiftResalePrice {
    #[must_use]
    pub fn from_raw(raw: &RawStarsAmount) -> Self {
        match raw {
            RawStarsAmount::StarsAmount { amount, .. } => Self::Star(GiftResalePriceStar {
                star_count: *amount,
            }),
            RawStarsAmount::StarsTonAmount { amount } => Self::Ton(GiftResalePriceTon {
                toncoin_cent_count: *amount,
            }),
        }
    }

    /// Kurigram `write`: stars carry zero nanos.
    #[must_use]
    pub fn to_raw(&self) -> RawStarsAmount {
        match self {
            Self::Star(v) => RawStarsAmount::StarsAmount {
                amount: v.star_count,
                nanos: 0,
            },
            Self::Ton(v) => RawStarsAmount::StarsTonAmount {
                amount: v.toncoin_cent_count,
            },
        }
    }
}

/// Kurigram's `GiftPurchaseLimit`. Kurigram's `_parse` returns
/// `None` when the total is absent or not positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftPurchaseLimit {
    pub total_count: Option<i32>,
    pub remaining_count: Option<i32>,
}

impl GiftPurchaseLimit {
    #[must_use]
    pub fn parse(total: Option<i32>, remains: Option<i32>) -> Option<Self> {
        match total {
            Some(total) if total > 0 => Some(Self {
                total_count: Some(total),
                remaining_count: remains,
            }),
            _ => None,
        }
    }
}

/// Kurigram's `GiftResaleParameters`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftResaleParameters {
    pub star_count: Option<i64>,
    pub toncoin_cent_count: Option<i64>,
    pub toncoin_only: Option<bool>,
}

impl GiftResaleParameters {
    /// Kurigram `_parse`: absent or empty amounts stay absent.
    #[must_use]
    pub fn parse(amounts: Option<&[Box<RawStarsAmount>]>, ton_only: bool) -> Option<Self> {
        let amounts = amounts.filter(|a| !a.is_empty())?;
        let mut star_count = None;
        let mut toncoin_cent_count = None;
        for amount in amounts {
            match &**amount {
                RawStarsAmount::StarsAmount { amount, .. } => star_count = Some(*amount),
                RawStarsAmount::StarsTonAmount { amount } => {
                    toncoin_cent_count = Some(*amount);
                }
            }
        }
        Some(Self {
            star_count,
            toncoin_cent_count,
            toncoin_only: Some(ton_only),
        })
    }
}

/// Kurigram's `GiftAuction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftAuction {
    pub id: String,
    pub gifts_per_round: Option<i32>,
    pub start_date: Option<i32>,
}

/// Kurigram's `GiftCollection`.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftCollection {
    pub id: i32,
    pub name: String,
    pub gift_count: i32,
    pub icon: Option<Sticker>,
    pub raw: Option<Box<RawStarGiftCollection>>,
}

impl GiftCollection {
    #[must_use]
    pub fn from_raw(raw: RawStarGiftCollection) -> Self {
        let RawStarGiftCollection::StarGiftCollection {
            collection_id,
            title,
            icon,
            gifts_count,
            ..
        } = &raw;
        Self {
            id: *collection_id,
            name: title.clone(),
            gift_count: *gifts_count,
            icon: icon
                .as_deref()
                .and_then(|doc| Sticker::from_raw(doc.clone())),
            raw: Some(Box::new(raw)),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawStarGiftCollection> {
        self.raw.as_deref().cloned()
    }
}

/// Kurigram's `GiftUpgradePrice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftUpgradePrice {
    pub date: Option<i32>,
    pub star_count: i64,
}

impl GiftUpgradePrice {
    #[must_use]
    pub fn from_raw(raw: &RawStarGiftUpgradePrice) -> Self {
        let RawStarGiftUpgradePrice::StarGiftUpgradePrice {
            date,
            upgrade_stars,
        } = raw;
        Self {
            date: ts(Some(*date)),
            star_count: *upgrade_stars,
        }
    }
}

/// Kurigram's `UniqueGiftBackdropColors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UniqueGiftBackdropColors {
    pub center_color: i32,
    pub edge_color: i32,
    pub symbol_color: i32,
    pub text_color: i32,
}

/// Kurigram's `UpgradedGiftOriginalDetails`. Sender/receiver stay
/// explicit peer ids until the client layer resolves them.
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradedGiftOriginalDetails {
    pub sender_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub text: Option<FormattedText>,
    pub date: Option<i32>,
}

impl UpgradedGiftOriginalDetails {
    fn from_attribute(
        sender_id: Option<&mgngram_tl::generated::types::Peer>,
        recipient_id: &mgngram_tl::generated::types::Peer,
        date: i32,
        message: Option<&mgngram_tl::generated::types::TextWithEntities>,
    ) -> Self {
        Self {
            sender_id: sender_id.map(get_peer_id),
            receiver_id: Some(get_peer_id(recipient_id)),
            text: message.map(FormattedText::from_raw),
            date: ts(Some(date)),
        }
    }
}

/// Kurigram's `GiftAttribute`. Fields a constructor does not carry
/// stay absent; the whole raw attribute is preserved.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftAttribute {
    pub r#type: GiftAttributeType,
    pub name: Option<String>,
    pub backdrop_id: Option<i32>,
    pub rarity: Option<UpgradedGiftAttributeRarity>,
    pub sticker: Option<Sticker>,
    pub center_color: Option<i32>,
    pub edge_color: Option<i32>,
    pub pattern_color: Option<i32>,
    pub text_color: Option<i32>,
    pub raw: Option<Box<RawStarGiftAttribute>>,
}

impl GiftAttribute {
    #[must_use]
    pub fn from_raw(raw: RawStarGiftAttribute) -> Self {
        let mut this = Self {
            r#type: GiftAttributeType::Model,
            name: None,
            backdrop_id: None,
            rarity: None,
            sticker: None,
            center_color: None,
            edge_color: None,
            pattern_color: None,
            text_color: None,
            raw: None,
        };
        match &raw {
            RawStarGiftAttribute::StarGiftAttributeModel {
                name,
                document,
                rarity,
                ..
            } => {
                this.r#type = GiftAttributeType::Model;
                this.name = Some(name.clone());
                this.sticker = Sticker::from_raw((**document).clone());
                this.rarity = Some(UpgradedGiftAttributeRarity::from_raw(rarity));
            }
            RawStarGiftAttribute::StarGiftAttributePattern {
                name,
                document,
                rarity,
            } => {
                this.r#type = GiftAttributeType::Symbol;
                this.name = Some(name.clone());
                this.sticker = Sticker::from_raw((**document).clone());
                this.rarity = Some(UpgradedGiftAttributeRarity::from_raw(rarity));
            }
            RawStarGiftAttribute::StarGiftAttributeBackdrop {
                name,
                backdrop_id,
                center_color,
                edge_color,
                pattern_color,
                text_color,
                rarity,
            } => {
                this.r#type = GiftAttributeType::Backdrop;
                this.name = Some(name.clone());
                this.backdrop_id = Some(*backdrop_id);
                this.center_color = Some(*center_color);
                this.edge_color = Some(*edge_color);
                this.pattern_color = Some(*pattern_color);
                this.text_color = Some(*text_color);
                this.rarity = Some(UpgradedGiftAttributeRarity::from_raw(rarity));
            }
            RawStarGiftAttribute::StarGiftAttributeOriginalDetails { .. } => {
                this.r#type = GiftAttributeType::OriginalDetails;
            }
        }
        this.raw = Some(Box::new(raw));
        this
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawStarGiftAttribute> {
        self.raw.as_deref().cloned()
    }
}

fn split_attributes(
    attributes: &[Box<RawStarGiftAttribute>],
) -> (Vec<GiftAttribute>, Vec<GiftAttribute>, Vec<GiftAttribute>) {
    let mut models = Vec::new();
    let mut symbols = Vec::new();
    let mut backdrops = Vec::new();
    for attr in attributes {
        match &**attr {
            RawStarGiftAttribute::StarGiftAttributeModel { .. } => {
                models.push(GiftAttribute::from_raw((**attr).clone()));
            }
            RawStarGiftAttribute::StarGiftAttributePattern { .. } => {
                symbols.push(GiftAttribute::from_raw((**attr).clone()));
            }
            RawStarGiftAttribute::StarGiftAttributeBackdrop { .. } => {
                backdrops.push(GiftAttribute::from_raw((**attr).clone()));
            }
            RawStarGiftAttribute::StarGiftAttributeOriginalDetails { .. } => {}
        }
    }
    (models, symbols, backdrops)
}

/// Kurigram's `GiftUpgradePreview`.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftUpgradePreview {
    pub models: Option<Vec<GiftAttribute>>,
    pub symbols: Option<Vec<GiftAttribute>>,
    pub backdrops: Option<Vec<GiftAttribute>>,
    pub prices: Option<Vec<GiftUpgradePrice>>,
    pub next_prices: Option<Vec<GiftUpgradePrice>>,
}

impl GiftUpgradePreview {
    #[must_use]
    pub fn from_raw(raw: &RawUpgradePreview) -> Self {
        let RawUpgradePreview::StarGiftUpgradePreview {
            sample_attributes,
            prices,
            next_prices,
        } = raw;
        let (models, symbols, backdrops) = split_attributes(sample_attributes);
        Self {
            models: Some(models),
            symbols: Some(symbols),
            backdrops: Some(backdrops),
            prices: Some(
                prices
                    .iter()
                    .map(|p| GiftUpgradePrice::from_raw(p))
                    .collect(),
            ),
            next_prices: Some(
                next_prices
                    .iter()
                    .map(|p| GiftUpgradePrice::from_raw(p))
                    .collect(),
            ),
        }
    }
}

/// Kurigram's `GiftUpgradeVariants`.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftUpgradeVariants {
    pub models: Vec<GiftAttribute>,
    pub symbols: Vec<GiftAttribute>,
    pub backdrops: Vec<GiftAttribute>,
}

impl GiftUpgradeVariants {
    #[must_use]
    pub fn from_raw(raw: &RawUpgradeAttributes) -> Self {
        let RawUpgradeAttributes::StarGiftUpgradeAttributes { attributes, .. } = raw;
        let (models, symbols, backdrops) = split_attributes(attributes);
        Self {
            models,
            symbols,
            backdrops,
        }
    }
}

/// Kurigram's `UpgradedGiftValueInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradedGiftValueInfo {
    pub currency: String,
    pub value: i64,
    pub is_value_average: bool,
    pub initial_sale_date: Option<i32>,
    pub initial_sale_star_count: i64,
    pub initial_sale_price: i64,
    pub last_sale_date: Option<i32>,
    pub last_sale_price: Option<i64>,
    pub is_last_sale_on_fragment: Option<bool>,
    pub minimum_price: Option<i64>,
    pub average_sale_price: Option<i64>,
    pub telegram_listed_gift_count: Option<i32>,
    pub fragment_listed_gift_count: Option<i32>,
    pub fragment_url: Option<String>,
}

impl UpgradedGiftValueInfo {
    #[must_use]
    pub fn from_raw(raw: &RawUniqueStarGiftValueInfo) -> Self {
        let RawUniqueStarGiftValueInfo::UniqueStarGiftValueInfo {
            currency,
            value,
            value_is_average,
            initial_sale_date,
            initial_sale_stars,
            initial_sale_price,
            last_sale_date,
            last_sale_price,
            last_sale_on_fragment,
            floor_price,
            average_price,
            listed_count,
            fragment_listed_count,
            fragment_listed_url,
        } = raw;
        Self {
            currency: currency.clone(),
            value: *value,
            is_value_average: *value_is_average,
            initial_sale_date: ts(Some(*initial_sale_date)),
            initial_sale_star_count: *initial_sale_stars,
            initial_sale_price: *initial_sale_price,
            last_sale_date: ts(*last_sale_date),
            last_sale_price: *last_sale_price,
            is_last_sale_on_fragment: Some(*last_sale_on_fragment),
            minimum_price: *floor_price,
            average_sale_price: *average_price,
            telegram_listed_gift_count: *listed_count,
            fragment_listed_gift_count: *fragment_listed_count,
            fragment_url: fragment_listed_url.clone(),
        }
    }
}

/// Whole raw constructor a [`Gift`] was parsed from, Kurigram's
/// `Gift.raw` union.
#[derive(Debug, Clone, PartialEq)]
pub enum GiftRaw {
    StarGift(Box<RawStarGift>),
    SavedStarGift(Box<RawSavedStarGift>),
    MessageAction(Box<RawMessageAction>),
}

/// Kurigram's `Gift`, with every field. Peers Kurigram resolves to
/// `Chat` stay explicit `*_id` fields; absent stays absent.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram gift flags, kept explicit.
pub struct Gift {
    pub id: i64,
    pub r#type: GiftType,
    pub origin: Option<UpgradedGiftOrigin>,
    pub received_gift_id: Option<String>,
    pub regular_gift_id: Option<i64>,
    pub publisher_chat_id: Option<i64>,
    pub sticker: Option<Sticker>,
    pub text: Option<FormattedText>,
    pub date: Option<i32>,
    pub first_sale_date: Option<i32>,
    pub last_sale_date: Option<i32>,
    pub locked_until_date: Option<i32>,
    pub craft_date: Option<i32>,
    pub sender_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub host_id: Option<i64>,
    pub owner_id: Option<i64>,
    pub owner_address: Option<String>,
    pub owner_name: Option<String>,
    pub gift_address: Option<String>,
    pub title: Option<String>,
    pub name: Option<String>,
    pub model: Option<Box<GiftAttribute>>,
    pub symbol: Option<Box<GiftAttribute>>,
    pub backdrop: Option<Box<GiftAttribute>>,
    pub original_details: Option<Box<UpgradedGiftOriginalDetails>>,
    pub total_upgraded_count: Option<i32>,
    pub max_upgraded_count: Option<i32>,
    pub available_resale_count: Option<i64>,
    pub unique_gift_variant_count: Option<i32>,
    pub unique_gift_number: Option<i32>,
    pub star_count: Option<i64>,
    pub default_sell_star_count: Option<i64>,
    pub convert_star_count: Option<i64>,
    pub upgrade_star_count: Option<i64>,
    pub transfer_star_count: Option<i64>,
    pub drop_original_details_star_count: Option<i64>,
    pub minimum_resell_star_count: Option<i64>,
    pub minimum_offer_star_count: Option<i32>,
    pub prepaid_upgrade_star_count: Option<i64>,
    pub prepaid_upgrade_hash: Option<String>,
    pub auction_info: Option<GiftAuction>,
    pub resale_parameters: Option<GiftResaleParameters>,
    pub user_limits: Option<GiftPurchaseLimit>,
    pub overall_limits: Option<GiftPurchaseLimit>,
    pub value_currency: Option<String>,
    pub value_amount: Option<i64>,
    pub value_usd_amount: Option<i64>,
    pub last_resale_currency: Option<String>,
    pub last_resale_amount: Option<i64>,
    pub next_send_date: Option<i32>,
    pub next_transfer_date: Option<i32>,
    pub next_resale_date: Option<i32>,
    pub export_date: Option<i32>,
    pub collection_ids: Option<Vec<i32>>,
    pub used_theme_chat_id: Option<i64>,
    pub craft_probability_per_mille: Option<i32>,
    pub has_colors: Option<bool>,
    pub is_auction: Option<bool>,
    pub is_private: Option<bool>,
    pub is_saved: Option<bool>,
    pub is_pinned: Option<bool>,
    pub is_limited: Option<bool>,
    pub is_limited_per_user: Option<bool>,
    pub is_sold_out: Option<bool>,
    pub is_burned: Option<bool>,
    pub is_crafted: Option<bool>,
    pub is_premium: Option<bool>,
    pub is_for_birthday: Option<bool>,
    pub is_theme_available: Option<bool>,
    pub is_upgrade_separate: Option<bool>,
    pub is_name_hidden: Option<bool>,
    pub can_be_upgraded: Option<bool>,
    pub can_be_transferred: Option<bool>,
    pub can_send_purchase_offer: Option<bool>,
    pub was_converted: Option<bool>,
    pub was_upgraded: Option<bool>,
    pub was_refunded: Option<bool>,
    pub raw: Option<GiftRaw>,
}

impl Gift {
    fn empty(id: i64, r#type: GiftType) -> Self {
        Self {
            id,
            r#type,
            origin: None,
            received_gift_id: None,
            regular_gift_id: None,
            publisher_chat_id: None,
            sticker: None,
            text: None,
            date: None,
            first_sale_date: None,
            last_sale_date: None,
            locked_until_date: None,
            craft_date: None,
            sender_id: None,
            receiver_id: None,
            host_id: None,
            owner_id: None,
            owner_address: None,
            owner_name: None,
            gift_address: None,
            title: None,
            name: None,
            model: None,
            symbol: None,
            backdrop: None,
            original_details: None,
            total_upgraded_count: None,
            max_upgraded_count: None,
            available_resale_count: None,
            unique_gift_variant_count: None,
            unique_gift_number: None,
            star_count: None,
            default_sell_star_count: None,
            convert_star_count: None,
            upgrade_star_count: None,
            transfer_star_count: None,
            drop_original_details_star_count: None,
            minimum_resell_star_count: None,
            minimum_offer_star_count: None,
            prepaid_upgrade_star_count: None,
            prepaid_upgrade_hash: None,
            auction_info: None,
            resale_parameters: None,
            user_limits: None,
            overall_limits: None,
            value_currency: None,
            value_amount: None,
            value_usd_amount: None,
            last_resale_currency: None,
            last_resale_amount: None,
            next_send_date: None,
            next_transfer_date: None,
            next_resale_date: None,
            export_date: None,
            collection_ids: None,
            used_theme_chat_id: None,
            craft_probability_per_mille: None,
            has_colors: None,
            is_auction: None,
            is_private: None,
            is_saved: None,
            is_pinned: None,
            is_limited: None,
            is_limited_per_user: None,
            is_sold_out: None,
            is_burned: None,
            is_crafted: None,
            is_premium: None,
            is_for_birthday: None,
            is_theme_available: None,
            is_upgrade_separate: None,
            is_name_hidden: None,
            can_be_upgraded: None,
            can_be_transferred: None,
            can_send_purchase_offer: None,
            was_converted: None,
            was_upgraded: None,
            was_refunded: None,
            raw: None,
        }
    }

    /// Kurigram `Gift.link`.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        self.name
            .as_ref()
            .map(|name| format!("https://t.me/nft/{name}"))
    }

    /// Kurigram `_parse_regular` / `_parse_upgraded`.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over both gift constructors.
    pub fn from_star_gift(raw: RawStarGift) -> Self {
        let mut gift = match &raw {
            RawStarGift::StarGift {
                limited,
                sold_out,
                birthday,
                require_premium,
                limited_per_user,
                peer_color_available,
                auction,
                id,
                sticker,
                stars,
                availability_remains,
                availability_total,
                availability_resale,
                convert_stars,
                first_sale_date,
                last_sale_date,
                upgrade_stars,
                resell_min_stars,
                title,
                released_by,
                per_user_total,
                per_user_remains,
                locked_until_date,
                auction_slug,
                gifts_per_round,
                auction_start_date,
                upgrade_variants,
                ..
            } => {
                let mut gift = Self::empty(*id, GiftType::Regular);
                gift.sticker = Sticker::from_raw((**sticker).clone());
                gift.star_count = Some(*stars);
                gift.convert_star_count = Some(*convert_stars);
                gift.upgrade_star_count = *upgrade_stars;
                gift.title.clone_from(title);
                gift.available_resale_count = *availability_resale;
                gift.user_limits = GiftPurchaseLimit::parse(*per_user_total, *per_user_remains);
                gift.overall_limits =
                    GiftPurchaseLimit::parse(*availability_total, *availability_remains);
                gift.is_auction = Some(*auction);
                gift.is_limited = Some(*limited);
                gift.is_sold_out = Some(*sold_out);
                gift.is_for_birthday = Some(*birthday);
                gift.is_premium = Some(*require_premium);
                gift.is_limited_per_user = Some(*limited_per_user);
                gift.has_colors = Some(*peer_color_available);
                gift.first_sale_date = ts(*first_sale_date);
                gift.last_sale_date = ts(*last_sale_date);
                gift.locked_until_date = ts(*locked_until_date);
                gift.publisher_chat_id = released_by.as_deref().map(get_peer_id);
                gift.auction_info = auction_slug.as_ref().map(|slug| GiftAuction {
                    id: slug.clone(),
                    gifts_per_round: *gifts_per_round,
                    start_date: ts(*auction_start_date),
                });
                gift.unique_gift_variant_count = *upgrade_variants;
                gift.minimum_resell_star_count = *resell_min_stars;
                gift
            }
            RawStarGift::StarGiftUnique {
                require_premium,
                resale_ton_only,
                theme_available,
                burned,
                crafted,
                id,
                gift_id,
                title,
                slug,
                num,
                owner_id,
                owner_name,
                owner_address,
                attributes,
                availability_issued,
                availability_total,
                gift_address,
                resell_amount,
                released_by,
                value_amount,
                value_currency,
                value_usd_amount,
                theme_peer,
                host_id,
                offer_min_stars,
                craft_chance_permille,
                ..
            } => {
                let mut gift = Self::empty(*id, GiftType::Upgraded);
                gift.can_send_purchase_offer = Some(offer_min_stars.is_some());
                gift.gift_address.clone_from(gift_address);
                gift.host_id = host_id.as_deref().map(get_peer_id);
                gift.is_burned = Some(*burned);
                gift.is_crafted = Some(*crafted);
                gift.is_premium = Some(*require_premium);
                gift.is_theme_available = Some(*theme_available);
                gift.max_upgraded_count = Some(*availability_total);
                gift.minimum_offer_star_count = *offer_min_stars;
                gift.title = Some(title.clone());
                gift.name = Some(slug.clone());
                gift.unique_gift_number = Some(*num);
                gift.owner_id = owner_id.as_deref().map(get_peer_id);
                gift.owner_address.clone_from(owner_address);
                gift.owner_name.clone_from(owner_name);
                gift.publisher_chat_id = released_by.as_deref().map(get_peer_id);
                gift.regular_gift_id = Some(*gift_id);
                gift.resale_parameters =
                    GiftResaleParameters::parse(resell_amount.as_deref(), *resale_ton_only);
                gift.total_upgraded_count = Some(*availability_issued);
                gift.used_theme_chat_id = theme_peer.as_deref().map(get_peer_id);
                gift.craft_probability_per_mille = *craft_chance_permille;
                gift.value_amount = *value_amount;
                gift.value_currency.clone_from(value_currency);
                gift.value_usd_amount = *value_usd_amount;
                for attr in attributes {
                    match &**attr {
                        RawStarGiftAttribute::StarGiftAttributeModel { .. } => {
                            gift.model = Some(Box::new(GiftAttribute::from_raw((**attr).clone())));
                        }
                        RawStarGiftAttribute::StarGiftAttributePattern { .. } => {
                            gift.symbol = Some(Box::new(GiftAttribute::from_raw((**attr).clone())));
                        }
                        RawStarGiftAttribute::StarGiftAttributeBackdrop { .. } => {
                            gift.backdrop =
                                Some(Box::new(GiftAttribute::from_raw((**attr).clone())));
                        }
                        RawStarGiftAttribute::StarGiftAttributeOriginalDetails {
                            sender_id,
                            recipient_id,
                            date,
                            message,
                        } => {
                            gift.original_details =
                                Some(Box::new(UpgradedGiftOriginalDetails::from_attribute(
                                    sender_id.as_deref(),
                                    recipient_id,
                                    *date,
                                    message.as_deref(),
                                )));
                        }
                    }
                }
                gift
            }
        };
        gift.raw = Some(GiftRaw::StarGift(Box::new(raw)));
        gift
    }

    /// Kurigram `_parse_received`: inner gift fields overlaid with
    /// the saved-gift fields, absent overlay values keeping the
    /// inner ones exactly as Kurigram's `or` chains do.
    #[must_use]
    pub fn from_saved(raw: RawSavedStarGift) -> Self {
        let RawSavedStarGift::SavedStarGift {
            name_hidden,
            unsaved,
            refunded,
            can_upgrade,
            pinned_to_top,
            upgrade_separate,
            from_id,
            date,
            gift,
            message,
            msg_id,
            saved_id,
            convert_stars,
            upgrade_stars,
            can_export_at,
            transfer_stars,
            can_transfer_at,
            can_resell_at,
            collection_id,
            prepaid_upgrade_hash,
            drop_original_details_stars,
            gift_num,
            can_craft_at,
        } = &raw;
        let mut parsed = Self::from_star_gift((**gift).clone());
        if let Some(msg_id) = msg_id.filter(|v| *v != 0) {
            parsed.received_gift_id = Some(msg_id.to_string());
        } else if let Some(saved_id) = saved_id.filter(|v| *v != 0) {
            parsed.received_gift_id = Some(saved_id.to_string());
        }
        parsed.date = ts(Some(*date)).or(parsed.date);
        if *name_hidden {
            parsed.is_name_hidden = Some(true);
        }
        if !unsaved {
            parsed.is_saved = Some(true);
        }
        if *refunded {
            parsed.was_refunded = Some(true);
        }
        if *can_upgrade {
            parsed.can_be_upgraded = Some(true);
        }
        if *pinned_to_top {
            parsed.is_pinned = Some(true);
        }
        if *upgrade_separate {
            parsed.is_upgrade_separate = Some(true);
        }
        if let Some(from_id) = from_id {
            parsed.sender_id = Some(get_peer_id(from_id));
        }
        if let Some(message) = message {
            parsed.text = Some(FormattedText::from_raw(message));
        }
        parsed.convert_star_count = convert_stars
            .filter(|v| *v != 0)
            .or(parsed.convert_star_count);
        parsed.upgrade_star_count = upgrade_stars
            .filter(|v| *v != 0)
            .or(parsed.upgrade_star_count);
        parsed.export_date = ts(*can_export_at).or(parsed.export_date);
        parsed.transfer_star_count = transfer_stars
            .filter(|v| *v != 0)
            .or(parsed.transfer_star_count);
        parsed.next_transfer_date = ts(*can_transfer_at).or(parsed.next_transfer_date);
        parsed.next_resale_date = ts(*can_resell_at).or(parsed.next_resale_date);
        parsed.craft_date = ts(*can_craft_at).or(parsed.craft_date);
        if let Some(ids) = collection_id.as_ref().filter(|ids| !ids.is_empty()) {
            parsed.collection_ids = Some(ids.clone());
        }
        if prepaid_upgrade_hash.is_some() {
            parsed.prepaid_upgrade_hash.clone_from(prepaid_upgrade_hash);
        }
        parsed.drop_original_details_star_count = drop_original_details_stars
            .filter(|v| *v != 0)
            .or(parsed.drop_original_details_star_count);
        parsed.unique_gift_number = gift_num.filter(|v| *v != 0).or(parsed.unique_gift_number);
        parsed.raw = Some(GiftRaw::SavedStarGift(Box::new(raw)));
        parsed
    }

    /// Kurigram `_parse_action` for the two star-gift actions;
    /// other actions stay absent.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over both gift actions.
    pub fn from_action(raw: RawMessageAction) -> Option<Self> {
        let mut parsed = match &raw {
            RawMessageAction::MessageActionStarGift {
                name_hidden,
                saved,
                converted,
                upgraded,
                refunded,
                can_upgrade,
                upgrade_separate,
                gift,
                message,
                convert_stars,
                upgrade_stars,
                from_id,
                peer,
                saved_id,
                prepaid_upgrade_hash,
                gift_num,
                ..
            } => {
                let mut parsed = Self::from_star_gift((**gift).clone());
                if let Some(saved_id) = saved_id.filter(|v| *v != 0) {
                    parsed.received_gift_id = Some(saved_id.to_string());
                }
                if *name_hidden {
                    parsed.is_name_hidden = Some(true);
                    parsed.is_private = Some(true);
                }
                if *saved {
                    parsed.is_saved = Some(true);
                }
                if *converted {
                    parsed.was_converted = Some(true);
                }
                if *upgraded {
                    parsed.was_upgraded = Some(true);
                }
                if *refunded {
                    parsed.was_refunded = Some(true);
                }
                if *can_upgrade {
                    parsed.can_be_upgraded = Some(true);
                }
                if *upgrade_separate {
                    parsed.is_upgrade_separate = Some(true);
                }
                if let Some(message) = message {
                    parsed.text = Some(FormattedText::from_raw(message));
                }
                parsed.convert_star_count = convert_stars
                    .filter(|v| *v != 0)
                    .or(parsed.convert_star_count);
                parsed.upgrade_star_count = upgrade_stars
                    .filter(|v| *v != 0)
                    .or(parsed.upgrade_star_count);
                if let Some(from_id) = from_id {
                    parsed.sender_id = Some(get_peer_id(from_id));
                }
                if let Some(peer) = peer {
                    parsed.receiver_id = Some(get_peer_id(peer));
                }
                if prepaid_upgrade_hash.is_some() {
                    parsed.prepaid_upgrade_hash.clone_from(prepaid_upgrade_hash);
                }
                parsed.unique_gift_number =
                    gift_num.filter(|v| *v != 0).or(parsed.unique_gift_number);
                parsed
            }
            RawMessageAction::MessageActionStarGiftUnique {
                upgrade,
                transferred,
                saved,
                refunded,
                prepaid_upgrade,
                assigned,
                from_offer,
                craft,
                name_hidden,
                gift,
                can_export_at,
                transfer_stars,
                from_id,
                peer,
                saved_id,
                resale_amount,
                can_transfer_at,
                can_resell_at,
                drop_original_details_stars,
                can_craft_at,
                message,
            } => {
                let mut parsed = Self::from_star_gift((**gift).clone());
                parsed.origin = if *from_offer {
                    Some(UpgradedGiftOrigin::Offer)
                } else if *assigned {
                    Some(UpgradedGiftOrigin::Blockchain)
                } else if *prepaid_upgrade {
                    Some(UpgradedGiftOrigin::GiftedUpgrade)
                } else if resale_amount.is_some() {
                    Some(UpgradedGiftOrigin::Resale)
                } else if *upgrade {
                    Some(UpgradedGiftOrigin::Upgrade)
                } else if *transferred {
                    Some(UpgradedGiftOrigin::Transfer)
                } else if *craft {
                    Some(UpgradedGiftOrigin::Craft)
                } else {
                    None
                };
                if let Some(saved_id) = saved_id.filter(|v| *v != 0) {
                    parsed.received_gift_id = Some(saved_id.to_string());
                }
                match resale_amount.as_deref() {
                    Some(RawStarsAmount::StarsAmount { amount, .. }) => {
                        parsed.last_resale_currency = Some("XTR".to_owned());
                        parsed.last_resale_amount = Some(*amount);
                    }
                    Some(RawStarsAmount::StarsTonAmount { amount }) => {
                        parsed.last_resale_currency = Some("TON".to_owned());
                        parsed.last_resale_amount = Some(*amount);
                    }
                    None => {}
                }
                if *upgrade {
                    parsed.was_upgraded = Some(true);
                }
                if *saved {
                    parsed.is_saved = Some(true);
                }
                if *refunded {
                    parsed.was_refunded = Some(true);
                }
                parsed.export_date = ts(*can_export_at).or(parsed.export_date);
                parsed.transfer_star_count = transfer_stars
                    .filter(|v| *v != 0)
                    .or(parsed.transfer_star_count);
                if let Some(from_id) = from_id {
                    parsed.sender_id = Some(get_peer_id(from_id));
                }
                if let Some(peer) = peer {
                    parsed.receiver_id = Some(get_peer_id(peer));
                }
                parsed.next_transfer_date = ts(*can_transfer_at).or(parsed.next_transfer_date);
                parsed.next_resale_date = ts(*can_resell_at).or(parsed.next_resale_date);
                parsed.craft_date = ts(*can_craft_at).or(parsed.craft_date);
                parsed.drop_original_details_star_count = drop_original_details_stars
                    .filter(|v| *v != 0)
                    .or(parsed.drop_original_details_star_count);
                // Kurigram's unique branch omits these two fields
                // although the TL constructor carries them and the
                // regular branch copies them; keep them, declared.
                if *name_hidden {
                    parsed.is_name_hidden = Some(true);
                    parsed.is_private = Some(true);
                }
                if let Some(message) = message {
                    parsed.text = Some(FormattedText::from_raw(message));
                }
                parsed
            }
            _ => return None,
        };
        parsed.raw = Some(GiftRaw::MessageAction(Box::new(raw)));
        Some(parsed)
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<GiftRaw> {
        self.raw.clone()
    }
}

/// Kurigram's `GiftAuctionState`, raw preserved whole.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftAuctionState {
    pub gift: Gift,
    pub state: Option<AuctionState>,
    pub raw: Option<Box<mgngram_tl::generated::types::payments::StarGiftAuctionState>>,
}

impl GiftAuctionState {
    #[must_use]
    pub fn from_raw(raw: mgngram_tl::generated::types::payments::StarGiftAuctionState) -> Self {
        use mgngram_tl::generated::types::payments::StarGiftAuctionState as RawState;
        let RawState::StarGiftAuctionState { gift, state, .. } = &raw;
        Self {
            gift: Gift::from_star_gift((**gift).clone()),
            state: AuctionState::from_raw(state),
            raw: Some(Box::new(raw)),
        }
    }
}

/// Kurigram's `CraftGiftResultSuccess`.
#[derive(Debug, Clone, PartialEq)]
pub struct CraftGiftResultSuccess {
    pub gift: Gift,
}

/// Kurigram's `CraftGiftResultFail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CraftGiftResultFail;

/// Kurigram's `CraftGiftResult` family.
#[derive(Debug, Clone, PartialEq)]
pub enum CraftGiftResult {
    Success(Box<CraftGiftResultSuccess>),
    Fail(CraftGiftResultFail),
}

/// Kurigram's `PremiumGiftCode`. Kurigram fetches a random premium
/// sticker inside its parser; that client fetch is not done here,
/// so `sticker` stays absent and `creator_id` stays explicit.
#[derive(Debug, Clone, PartialEq)]
pub struct PremiumGiftCode {
    pub creator_id: Option<i64>,
    pub text: Option<FormattedText>,
    pub is_from_giveaway: Option<bool>,
    pub is_unclaimed: Option<bool>,
    pub currency: Option<String>,
    pub amount: Option<i64>,
    pub cryptocurrency: Option<String>,
    pub cryptocurrency_amount: Option<i64>,
    pub month_count: i32,
    pub day_count: i32,
    pub sticker: Option<Sticker>,
    pub code: String,
    pub raw: Option<Box<RawMessageAction>>,
}

impl PremiumGiftCode {
    #[must_use]
    pub fn from_action(raw: RawMessageAction) -> Option<Self> {
        let RawMessageAction::MessageActionGiftCode {
            via_giveaway,
            unclaimed,
            boost_peer,
            days,
            slug,
            currency,
            amount,
            crypto_currency,
            crypto_amount,
            message,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            creator_id: boost_peer.as_deref().map(get_peer_id),
            text: message.as_deref().map(FormattedText::from_raw),
            is_from_giveaway: Some(*via_giveaway),
            is_unclaimed: Some(*unclaimed),
            currency: currency.clone(),
            amount: *amount,
            cryptocurrency: crypto_currency.clone(),
            cryptocurrency_amount: *crypto_amount,
            month_count: month_count(*days),
            day_count: *days,
            sticker: None,
            code: slug.clone(),
            raw: Some(Box::new(raw)),
        })
    }

    /// Kurigram `PremiumGiftCode.link`.
    #[must_use]
    pub fn link(&self) -> String {
        format!("https://t.me/giftcode/{}", self.code)
    }
}

/// Kurigram's `GiftedGrams`. Gifter/receiver ids are supplied by
/// the caller exactly as Kurigram's parser receives them; the
/// random gift sticker fetch stays client work, so `sticker` is
/// absent.
#[derive(Debug, Clone, PartialEq)]
pub struct GiftedGrams {
    pub gifter_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub gram_amount: Option<i64>,
    pub transaction_id: Option<String>,
    pub sticker: Option<Sticker>,
    pub raw: Option<Box<RawMessageAction>>,
}

impl GiftedGrams {
    #[must_use]
    pub fn from_action(
        raw: RawMessageAction,
        gifter_id: Option<i64>,
        receiver_id: Option<i64>,
    ) -> Option<Self> {
        let RawMessageAction::MessageActionGiftTon {
            crypto_amount,
            transaction_id,
            ..
        } = &raw
        else {
            return None;
        };
        Some(Self {
            gifter_id,
            receiver_id,
            gram_amount: Some(*crypto_amount),
            transaction_id: transaction_id.clone(),
            sticker: None,
            raw: Some(Box::new(raw)),
        })
    }
}

/// Kurigram's `GiftedPremium`; same client-fetch limits as
/// [`GiftedGrams`].
#[derive(Debug, Clone, PartialEq)]
pub struct GiftedPremium {
    pub gifter_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub currency: Option<String>,
    pub amount: Option<i64>,
    pub cryptocurrency: Option<String>,
    pub cryptocurrency_amount: Option<i64>,
    pub month_count: Option<i32>,
    pub day_count: Option<i32>,
    pub sticker: Option<Sticker>,
    pub caption: Option<String>,
    pub caption_entities: Option<Vec<MessageEntity>>,
    pub raw: Option<Box<RawMessageAction>>,
}

impl GiftedPremium {
    #[must_use]
    pub fn from_action(
        raw: RawMessageAction,
        gifter_id: Option<i64>,
        receiver_id: Option<i64>,
    ) -> Option<Self> {
        let RawMessageAction::MessageActionGiftPremium {
            currency,
            amount,
            days,
            crypto_currency,
            crypto_amount,
            message,
        } = &raw
        else {
            return None;
        };
        let text = message.as_deref().map(FormattedText::from_raw);
        Some(Self {
            gifter_id,
            receiver_id,
            currency: Some(currency.clone()),
            amount: Some(*amount),
            cryptocurrency: crypto_currency.clone(),
            cryptocurrency_amount: *crypto_amount,
            month_count: Some(month_count(*days)),
            day_count: Some(*days),
            sticker: None,
            caption: text.as_ref().map(|t| t.text.clone()),
            caption_entities: text.and_then(|t| t.entities),
            raw: Some(Box::new(raw)),
        })
    }
}

/// Kurigram's `GiftedStars`; same client-fetch limits as
/// [`GiftedGrams`].
#[derive(Debug, Clone, PartialEq)]
pub struct GiftedStars {
    pub gifter_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub currency: Option<String>,
    pub amount: Option<i64>,
    pub cryptocurrency: Option<String>,
    pub cryptocurrency_amount: Option<i64>,
    pub star_count: Option<i64>,
    pub transaction_id: Option<String>,
    pub sticker: Option<Sticker>,
    pub raw: Option<Box<RawMessageAction>>,
}

impl GiftedStars {
    #[must_use]
    pub fn from_action(
        raw: RawMessageAction,
        gifter_id: Option<i64>,
        receiver_id: Option<i64>,
    ) -> Option<Self> {
        let RawMessageAction::MessageActionGiftStars {
            currency,
            amount,
            stars,
            crypto_currency,
            crypto_amount,
            transaction_id,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            gifter_id,
            receiver_id,
            currency: Some(currency.clone()),
            amount: Some(*amount),
            cryptocurrency: crypto_currency.clone(),
            cryptocurrency_amount: *crypto_amount,
            star_count: Some(*stars),
            transaction_id: transaction_id.clone(),
            sticker: None,
            raw: Some(Box::new(raw)),
        })
    }
}

/// Kurigram's `UpgradedGiftPurchaseOffer`.
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradedGiftPurchaseOffer {
    pub gift: Gift,
    pub state: GiftPurchaseOfferState,
    pub price: GiftResalePrice,
    pub expiration_date: Option<i32>,
    pub raw: Option<Box<RawMessageAction>>,
}

impl UpgradedGiftPurchaseOffer {
    #[must_use]
    pub fn from_action(raw: RawMessageAction) -> Option<Self> {
        let RawMessageAction::MessageActionStarGiftPurchaseOffer {
            accepted,
            declined,
            gift,
            price,
            expires_at,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            gift: Gift::from_star_gift((**gift).clone()),
            state: if *accepted {
                GiftPurchaseOfferState::Accepted
            } else if *declined {
                GiftPurchaseOfferState::Rejected
            } else {
                GiftPurchaseOfferState::Pending
            },
            price: GiftResalePrice::from_raw(price),
            expiration_date: ts(Some(*expires_at)),
            raw: Some(Box::new(raw)),
        })
    }
}

/// Kurigram's `UpgradedGiftPurchaseOfferRejected`. Kurigram has no
/// parser for it in this snapshot; the declined action carries the
/// same gift and price, and the offer message id is supplied by
/// the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct UpgradedGiftPurchaseOfferRejected {
    pub gift: Gift,
    pub price: GiftResalePrice,
    pub offer_message_id: i32,
    pub was_expired: bool,
    pub raw: Option<Box<RawMessageAction>>,
}

impl UpgradedGiftPurchaseOfferRejected {
    #[must_use]
    pub fn from_action(raw: RawMessageAction, offer_message_id: i32) -> Option<Self> {
        let RawMessageAction::MessageActionStarGiftPurchaseOfferDeclined {
            expired,
            gift,
            price,
        } = &raw
        else {
            return None;
        };
        Some(Self {
            gift: Gift::from_star_gift((**gift).clone()),
            price: GiftResalePrice::from_raw(price),
            offer_message_id,
            was_expired: *expired,
            raw: Some(Box::new(raw)),
        })
    }
}

/// Kurigram's `StickerSet`. Kurigram's messages-set parser also
/// caches the set name and may fetch a thumb document that is not
/// in `documents`; both are client work. A thumb document already
/// in `documents`, or the first document when no thumb id is set,
/// parses here exactly as Kurigram does.
#[derive(Debug, Clone, PartialEq)]
pub struct StickerSet {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub sticker_type: StickerType,
    pub stickers: Option<Vec<Sticker>>,
    pub thumbs: Option<Vec<Thumbnail>>,
    pub is_owned: Option<bool>,
    pub is_installed: Option<bool>,
    pub is_archived: Option<bool>,
    pub is_official: Option<bool>,
    pub is_allowed_as_chat_emoji_status: Option<bool>,
    pub needs_repainting: Option<bool>,
    pub raw: Option<Box<RawStickerSet>>,
    /// Whole `messages.StickerSet` wrapper when parsed from one,
    /// Kurigram's `raw` for that path; packs, keywords and the
    /// original documents roundtrip through it.
    pub raw_messages: Option<Box<RawMessagesStickerSet>>,
}

impl StickerSet {
    fn from_set(raw: &RawStickerSet) -> Self {
        let RawStickerSet::StickerSet {
            archived,
            official,
            masks,
            emojis,
            text_color,
            channel_emoji_status,
            creator,
            installed_date,
            id,
            title,
            short_name,
            ..
        } = raw;
        Self {
            id: *id,
            name: short_name.clone(),
            title: title.clone(),
            sticker_type: if *masks {
                StickerType::Mask
            } else if *emojis {
                StickerType::CustomEmoji
            } else {
                StickerType::Regular
            },
            stickers: None,
            thumbs: None,
            is_owned: Some(*creator),
            is_installed: Some(installed_date.is_some()),
            is_archived: Some(*archived),
            is_official: Some(*official),
            is_allowed_as_chat_emoji_status: Some(*channel_emoji_status),
            needs_repainting: Some(*text_color),
            raw: Some(Box::new(raw.clone())),
            raw_messages: None,
        }
    }

    /// Kurigram `_parse_set`.
    #[must_use]
    pub fn from_raw(raw: &RawStickerSet) -> Self {
        Self::from_set(raw)
    }

    /// Kurigram `_parse_messages_set` without the name cache and
    /// without fetching a thumb document absent from `documents`.
    #[must_use]
    pub fn from_messages_raw(raw: &RawMessagesStickerSet) -> Option<Self> {
        let RawMessagesStickerSet::StickerSet { set, documents, .. } = raw else {
            return None;
        };
        let mut parsed = Self::from_set(set);
        parsed.stickers = Some(
            documents
                .iter()
                .filter_map(|doc| Sticker::from_raw((**doc).clone()))
                .collect(),
        );
        let thumb_document_id = match &**set {
            RawStickerSet::StickerSet {
                thumb_document_id, ..
            } => *thumb_document_id,
        };
        let thumb = match thumb_document_id.filter(|id| *id != 0) {
            Some(id) => documents.iter().find(|doc| {
                matches!(&***doc, mgngram_tl::generated::types::Document::Document { id: doc_id, .. } if *doc_id == id)
            }),
            // Kurigram falls back to the first document.
            None => documents.first(),
        };
        parsed.thumbs = thumb.and_then(|doc| Thumbnail::parse_document(doc));
        parsed.raw_messages = Some(Box::new(raw.clone()));
        Some(parsed)
    }

    /// Whole `messages.StickerSet` wrapper, when parsed from one.
    #[must_use]
    pub fn to_messages_raw(&self) -> Option<RawMessagesStickerSet> {
        self.raw_messages.as_deref().cloned()
    }

    /// Kurigram `StickerSet.link`.
    #[must_use]
    pub fn link(&self) -> String {
        format!("https://t.me/addstickers/{}", self.name)
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawStickerSet> {
        self.raw.as_deref().cloned()
    }
}

/// Kurigram's `InputSticker`. Uploading the sticker file is client
/// work, so `to_raw` returns `None` before upload, like the
/// `InputChatPhoto` static/animation precedent. `sticker` keeps
/// the local path Kurigram accepts.
#[derive(Debug, Clone, PartialEq)]
pub struct InputSticker {
    pub sticker: String,
    pub format: StickerFormat,
    pub emoji_list: Vec<String>,
    pub mask_position: Option<MaskPosition>,
    pub keywords: Option<Vec<String>>,
}

impl InputSticker {
    /// Kurigram `write` joins the emoji list and keywords; the
    /// uploaded document itself is produced by the client layer.
    #[must_use]
    pub fn emoji_text(&self) -> String {
        self.emoji_list.concat()
    }

    #[must_use]
    pub fn keywords_text(&self) -> Option<String> {
        self.keywords
            .as_ref()
            .filter(|k| !k.is_empty())
            .map(|k| k.join(","))
    }

    /// File name and mime type Kurigram's `write` picks per format.
    #[must_use]
    pub fn file_name_and_mime(&self) -> (&'static str, &'static str) {
        match self.format {
            StickerFormat::Animated => ("sticker.tgs", "application/x-tgsticker"),
            StickerFormat::Video => ("sticker.webm", "video/webm"),
            StickerFormat::Static => ("sticker.png", "image/png"),
        }
    }

    #[must_use]
    pub fn to_raw(&self) -> Option<RawInputStickerSetItem> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        Document as RawDocument, DocumentAttribute as RawDocumentAttribute, Peer as RawPeer,
        TextWithEntities as RawTextWithEntities,
    };

    fn document() -> RawDocument {
        RawDocument::Document {
            id: 555,
            access_hash: 777,
            file_reference: vec![1, 2],
            date: 1_700_000_000,
            mime_type: "image/webp".to_owned(),
            size: 12_345,
            dc_id: 4,
            thumbs: None,
            video_thumbs: None,
            attributes: vec![Box::new(RawDocumentAttribute::DocumentAttributeSticker {
                mask: false,
                alt: "x".to_owned(),
                stickerset: Box::new(
                    mgngram_tl::generated::types::InputStickerSet::InputStickerSetEmpty,
                ),
                mask_coords: None,
            })],
        }
    }

    fn regular_gift() -> RawStarGift {
        RawStarGift::StarGift {
            limited: true,
            sold_out: false,
            birthday: false,
            require_premium: true,
            limited_per_user: true,
            peer_color_available: false,
            auction: true,
            new: false,
            id: 42,
            sticker: Box::new(document()),
            stars: 100,
            availability_remains: Some(5),
            availability_total: Some(10),
            availability_resale: Some(3),
            convert_stars: 50,
            first_sale_date: Some(1_700_000_000),
            last_sale_date: None,
            upgrade_stars: Some(25),
            resell_min_stars: Some(10),
            title: Some("Gift".to_owned()),
            released_by: Some(Box::new(RawPeer::PeerChannel { channel_id: 9 })),
            per_user_total: Some(2),
            per_user_remains: Some(1),
            locked_until_date: Some(0),
            auction_slug: Some("slug".to_owned()),
            gifts_per_round: Some(4),
            auction_start_date: Some(1_700_000_100),
            upgrade_variants: Some(7),
            background: None,
        }
    }

    #[test]
    fn accepted_gift_types_inverts_and_roundtrips() {
        let raw = RawDisallowedGifts::DisallowedGiftsSettings {
            disallow_unlimited_stargifts: false,
            disallow_limited_stargifts: true,
            disallow_unique_stargifts: false,
            disallow_premium_gifts: true,
            disallow_stargifts_from_channels: false,
        };
        let parsed = AcceptedGiftTypes::from_raw(&raw);
        assert_eq!(parsed.unlimited_gifts, Some(true));
        assert_eq!(parsed.limited_gifts, Some(false));
        assert_eq!(parsed.to_raw(), raw);
        // Absent writes as disallowed, Kurigram's `not None`.
        assert_eq!(
            AcceptedGiftTypes::default().to_raw(),
            RawDisallowedGifts::DisallowedGiftsSettings {
                disallow_unlimited_stargifts: true,
                disallow_limited_stargifts: true,
                disallow_unique_stargifts: true,
                disallow_premium_gifts: true,
                disallow_stargifts_from_channels: true,
            }
        );
    }

    #[test]
    fn auction_bid_round_and_state_parse() {
        let bid = AuctionBid::from_raw(&RawAuctionBidLevel::AuctionBidLevel {
            pos: 1,
            amount: 200,
            date: 0,
        });
        assert_eq!((bid.star_count, bid.position), (200, 1));
        assert_eq!(bid.bid_date, None, "zero timestamp stays absent");
        let round = AuctionRound::from_raw(&RawStarGiftAuctionRound::StarGiftAuctionRound {
            num: 1,
            duration: 60,
        });
        assert_eq!(round.extend_time, None);
        let extendable =
            AuctionRound::from_raw(&RawStarGiftAuctionRound::StarGiftAuctionRoundExtendable {
                num: 2,
                duration: 30,
                extend_top: 3,
                extend_window: 10,
            });
        assert_eq!(extendable.top_winner_count, Some(3));
        assert!(
            AuctionState::from_raw(&RawStarGiftAuctionState::StarGiftAuctionStateNotModified)
                .is_none()
        );
        let finished =
            AuctionState::from_raw(&RawStarGiftAuctionState::StarGiftAuctionStateFinished {
                start_date: 1_700_000_000,
                end_date: 1_700_000_100,
                average_price: 150,
                listed_count: Some(2),
                fragment_listed_count: None,
                fragment_listed_url: None,
            })
            .expect("finished parses");
        assert!(matches!(finished, AuctionState::Finished(_)));
    }

    #[test]
    fn rarity_and_attribute_id_roundtrip() {
        for raw in [
            RawStarGiftAttributeRarity::StarGiftAttributeRarity { permille: 5 },
            RawStarGiftAttributeRarity::StarGiftAttributeRarityUncommon,
            RawStarGiftAttributeRarity::StarGiftAttributeRarityRare,
            RawStarGiftAttributeRarity::StarGiftAttributeRarityEpic,
            RawStarGiftAttributeRarity::StarGiftAttributeRarityLegendary,
        ] {
            assert_eq!(UpgradedGiftAttributeRarity::from_raw(&raw).to_raw(), raw);
        }
        for raw in [
            RawStarGiftAttributeId::StarGiftAttributeIdModel { document_id: 1 },
            RawStarGiftAttributeId::StarGiftAttributeIdPattern { document_id: 2 },
            RawStarGiftAttributeId::StarGiftAttributeIdBackdrop { backdrop_id: 3 },
        ] {
            assert_eq!(UpgradedGiftAttributeId::from_raw(&raw).to_raw(), raw);
        }
    }

    #[test]
    fn resale_price_write_and_parameters_parse() {
        let star = GiftResalePrice::Star(GiftResalePriceStar { star_count: 10 });
        assert_eq!(
            star.to_raw(),
            RawStarsAmount::StarsAmount {
                amount: 10,
                nanos: 0
            }
        );
        assert_eq!(GiftResalePrice::from_raw(&star.to_raw()), star);
        let ton = GiftResalePrice::Ton(GiftResalePriceTon {
            toncoin_cent_count: 250,
        });
        assert_eq!(GiftResalePrice::from_raw(&ton.to_raw()), ton);
        assert!(GiftResaleParameters::parse(None, false).is_none());
        assert!(GiftResaleParameters::parse(Some(&[]), false).is_none());
        let amounts = vec![
            Box::new(RawStarsAmount::StarsAmount {
                amount: 10,
                nanos: 0,
            }),
            Box::new(RawStarsAmount::StarsTonAmount { amount: 250 }),
        ];
        let params = GiftResaleParameters::parse(Some(&amounts), true).expect("params");
        assert_eq!(params.star_count, Some(10));
        assert_eq!(params.toncoin_only, Some(true));
        assert!(GiftPurchaseLimit::parse(Some(0), Some(1)).is_none());
        assert!(GiftPurchaseLimit::parse(None, None).is_none());
        assert_eq!(
            GiftPurchaseLimit::parse(Some(2), Some(1))
                .expect("limit")
                .remaining_count,
            Some(1)
        );
    }

    #[test]
    fn regular_gift_parse_keeps_absent_absent() {
        let raw = regular_gift();
        let gift = Gift::from_star_gift(raw.clone());
        assert_eq!(gift.r#type, GiftType::Regular);
        assert_eq!(gift.star_count, Some(100));
        assert_eq!(gift.last_sale_date, None);
        assert_eq!(gift.locked_until_date, None, "zero stays absent");
        assert_eq!(
            gift.overall_limits.as_ref().expect("limits").total_count,
            Some(10)
        );
        assert_eq!(gift.auction_info.as_ref().expect("auction").id, "slug");
        assert!(gift.sticker.is_some());
        assert_eq!(gift.link(), None);
        assert_eq!(gift.to_raw(), Some(GiftRaw::StarGift(Box::new(raw))));
    }

    #[test]
    fn saved_gift_overlay_and_action_origin() {
        let saved = RawSavedStarGift::SavedStarGift {
            name_hidden: true,
            unsaved: false,
            refunded: false,
            can_upgrade: true,
            pinned_to_top: true,
            upgrade_separate: false,
            from_id: Some(Box::new(RawPeer::PeerUser { user_id: 7 })),
            date: 1_700_000_200,
            gift: Box::new(regular_gift()),
            message: Some(Box::new(RawTextWithEntities::TextWithEntities {
                text: "hi".to_owned(),
                entities: Vec::new(),
            })),
            msg_id: Some(11),
            saved_id: Some(22),
            convert_stars: Some(0),
            upgrade_stars: None,
            can_export_at: None,
            transfer_stars: Some(5),
            can_transfer_at: None,
            can_resell_at: None,
            collection_id: Some(vec![1, 2]),
            prepaid_upgrade_hash: None,
            drop_original_details_stars: None,
            gift_num: None,
            can_craft_at: None,
        };
        let gift = Gift::from_saved(saved.clone());
        assert_eq!(gift.received_gift_id.as_deref(), Some("11"));
        assert_eq!(gift.sender_id, Some(7));
        assert_eq!(
            gift.convert_star_count,
            Some(50),
            "zero overlay keeps inner"
        );
        assert_eq!(gift.collection_ids, Some(vec![1, 2]));
        assert_eq!(gift.to_raw(), Some(GiftRaw::SavedStarGift(Box::new(saved))));
        assert!(Gift::from_action(RawMessageAction::MessageActionEmpty).is_none());
    }

    #[test]
    fn attribute_collection_and_upgrade_helpers_parse() {
        let backdrop = GiftAttribute::from_raw(RawStarGiftAttribute::StarGiftAttributeBackdrop {
            name: "Blue".to_owned(),
            backdrop_id: 3,
            center_color: 1,
            edge_color: 2,
            pattern_color: 3,
            text_color: 4,
            rarity: Box::new(RawStarGiftAttributeRarity::StarGiftAttributeRarityRare),
        });
        assert_eq!(backdrop.r#type, GiftAttributeType::Backdrop);
        assert_eq!(backdrop.center_color, Some(1));
        assert!(backdrop.sticker.is_none());
        let collection = GiftCollection::from_raw(RawStarGiftCollection::StarGiftCollection {
            collection_id: 1,
            title: "Set".to_owned(),
            icon: Some(Box::new(document())),
            gifts_count: 9,
            hash: 123,
        });
        assert_eq!(collection.gift_count, 9);
        assert!(collection.icon.is_some());
        let price = GiftUpgradePrice::from_raw(&RawStarGiftUpgradePrice::StarGiftUpgradePrice {
            date: 0,
            upgrade_stars: 10,
        });
        assert_eq!(price.date, None);
        let colors = UniqueGiftBackdropColors {
            center_color: 1,
            edge_color: 2,
            symbol_color: 3,
            text_color: 4,
        };
        assert_eq!(colors.symbol_color, 3);
    }

    #[test]
    fn gift_code_and_gifted_actions_parse() {
        let code = PremiumGiftCode::from_action(RawMessageAction::MessageActionGiftCode {
            via_giveaway: true,
            unclaimed: false,
            boost_peer: Some(Box::new(RawPeer::PeerChannel { channel_id: 9 })),
            days: 90,
            slug: "abc".to_owned(),
            currency: None,
            amount: None,
            crypto_currency: None,
            crypto_amount: None,
            message: None,
        })
        .expect("gift code");
        assert_eq!(code.month_count, 3);
        assert!(code.sticker.is_none(), "client fetch not invented");
        assert_eq!(code.link(), "https://t.me/giftcode/abc");
        let checked = CheckedGiftCode::from_raw(RawCheckedGiftCode::CheckedGiftCode {
            via_giveaway: false,
            from_id: None,
            giveaway_msg_id: None,
            to_id: Some(7),
            date: 1_700_000_000,
            days: 30,
            used_date: Some(0),
            chats: Vec::new(),
            users: Vec::new(),
        });
        assert_eq!(checked.month_count, 1);
        assert_eq!(checked.used_date, None);
        assert!(checked.to_raw().is_some());
        let grams = GiftedGrams::from_action(
            RawMessageAction::MessageActionGiftTon {
                currency: "USD".to_owned(),
                amount: 100,
                crypto_currency: "TON".to_owned(),
                crypto_amount: 50,
                transaction_id: Some("tx".to_owned()),
            },
            Some(1),
            Some(2),
        )
        .expect("grams");
        assert_eq!(grams.gram_amount, Some(50));
        let premium = GiftedPremium::from_action(
            RawMessageAction::MessageActionGiftPremium {
                currency: "USD".to_owned(),
                amount: 100,
                days: 365,
                crypto_currency: None,
                crypto_amount: None,
                message: None,
            },
            None,
            Some(2),
        )
        .expect("premium");
        assert_eq!(premium.month_count, Some(12));
        let stars = GiftedStars::from_action(
            RawMessageAction::MessageActionGiftStars {
                currency: "USD".to_owned(),
                amount: 100,
                stars: 500,
                crypto_currency: None,
                crypto_amount: None,
                transaction_id: None,
            },
            None,
            None,
        )
        .expect("stars");
        assert_eq!(stars.star_count, Some(500));
    }

    #[test]
    fn purchase_offer_states_and_craft_result() {
        let offer = UpgradedGiftPurchaseOffer::from_action(
            RawMessageAction::MessageActionStarGiftPurchaseOffer {
                accepted: false,
                declined: false,
                gift: Box::new(regular_gift()),
                price: Box::new(RawStarsAmount::StarsTonAmount { amount: 250 }),
                expires_at: 1_700_000_300,
            },
        )
        .expect("offer");
        assert_eq!(offer.state, GiftPurchaseOfferState::Pending);
        let rejected = UpgradedGiftPurchaseOfferRejected::from_action(
            RawMessageAction::MessageActionStarGiftPurchaseOfferDeclined {
                expired: true,
                gift: Box::new(regular_gift()),
                price: Box::new(RawStarsAmount::StarsAmount {
                    amount: 10,
                    nanos: 0,
                }),
            },
            99,
        )
        .expect("rejected");
        assert!(rejected.was_expired);
        assert_eq!(rejected.offer_message_id, 99);
        let craft = CraftGiftResult::Success(Box::new(CraftGiftResultSuccess {
            gift: Gift::from_star_gift(regular_gift()),
        }));
        assert!(matches!(craft, CraftGiftResult::Success(_)));
        assert!(matches!(
            CraftGiftResult::Fail(CraftGiftResultFail),
            CraftGiftResult::Fail(_)
        ));
    }

    #[test]
    fn sticker_set_and_input_sticker() {
        let raw = RawStickerSet::StickerSet {
            archived: false,
            official: true,
            masks: false,
            emojis: true,
            text_color: true,
            channel_emoji_status: false,
            creator: false,
            installed_date: Some(1_700_000_000),
            id: 1,
            access_hash: 2,
            title: "Set".to_owned(),
            short_name: "myset".to_owned(),
            thumbs: None,
            thumb_dc_id: None,
            thumb_version: None,
            thumb_document_id: None,
            count: 3,
            hash: 4,
        };
        let set = StickerSet::from_raw(&raw);
        assert_eq!(set.sticker_type, StickerType::CustomEmoji);
        assert_eq!(set.is_installed, Some(true));
        assert_eq!(set.link(), "https://t.me/addstickers/myset");
        assert_eq!(set.to_raw(), Some(raw));
        let input = InputSticker {
            sticker: "a.png".to_owned(),
            format: StickerFormat::Animated,
            emoji_list: vec!["x".to_owned(), "y".to_owned()],
            mask_position: None,
            keywords: Some(vec!["a".to_owned(), "b".to_owned()]),
        };
        assert_eq!(input.emoji_text(), "xy");
        assert_eq!(input.keywords_text().as_deref(), Some("a,b"));
        assert_eq!(input.file_name_and_mime().0, "sticker.tgs");
        assert!(input.to_raw().is_none(), "upload is client work");
    }

    #[test]
    fn value_info_and_preview_variants_parse() {
        let info =
            UpgradedGiftValueInfo::from_raw(&RawUniqueStarGiftValueInfo::UniqueStarGiftValueInfo {
                last_sale_on_fragment: true,
                value_is_average: false,
                currency: "USD".to_owned(),
                value: 100,
                initial_sale_date: 1_700_000_000,
                initial_sale_stars: 10,
                initial_sale_price: 90,
                last_sale_date: None,
                last_sale_price: None,
                floor_price: Some(80),
                average_price: None,
                listed_count: Some(2),
                fragment_listed_count: None,
                fragment_listed_url: None,
            });
        assert_eq!(info.minimum_price, Some(80));
        assert_eq!(info.is_last_sale_on_fragment, Some(true));
        let preview = GiftUpgradePreview::from_raw(&RawUpgradePreview::StarGiftUpgradePreview {
            sample_attributes: vec![Box::new(RawStarGiftAttribute::StarGiftAttributeBackdrop {
                name: "Blue".to_owned(),
                backdrop_id: 1,
                center_color: 1,
                edge_color: 2,
                pattern_color: 3,
                text_color: 4,
                rarity: Box::new(RawStarGiftAttributeRarity::StarGiftAttributeRarityEpic),
            })],
            prices: Vec::new(),
            next_prices: Vec::new(),
        });
        assert_eq!(preview.backdrops.as_ref().expect("backdrops").len(), 1);
        let variants =
            GiftUpgradeVariants::from_raw(&RawUpgradeAttributes::StarGiftUpgradeAttributes {
                attributes: Vec::new(),
            });
        assert_eq!(variants.models.len(), 0);
    }

    #[test]
    fn unique_gift_action_keeps_message_and_name_hidden() {
        let action = RawMessageAction::MessageActionStarGiftUnique {
            upgrade: false,
            transferred: false,
            saved: false,
            refunded: false,
            prepaid_upgrade: false,
            assigned: false,
            from_offer: false,
            craft: false,
            name_hidden: true,
            gift: Box::new(RawStarGift::StarGiftUnique {
                require_premium: false,
                resale_ton_only: false,
                theme_available: false,
                burned: false,
                crafted: false,
                onchain_sale: false,
                fixed_sale: false,
                my_sale: false,
                offer_min_amount: None,
                fee_bps: None,
                id: 100,
                gift_id: 42,
                title: "Gift".to_owned(),
                slug: "gift-1".to_owned(),
                num: 1,
                owner_id: None,
                owner_name: None,
                owner_address: None,
                attributes: Vec::new(),
                availability_issued: 1,
                availability_total: 10,
                gift_address: None,
                resell_amount: None,
                released_by: None,
                value_amount: None,
                value_currency: None,
                value_usd_amount: None,
                theme_peer: None,
                peer_color: None,
                host_id: None,
                offer_min_stars: None,
                craft_chance_permille: None,
            }),
            can_export_at: None,
            transfer_stars: None,
            from_id: None,
            peer: None,
            saved_id: None,
            resale_amount: None,
            can_transfer_at: None,
            can_resell_at: None,
            drop_original_details_stars: None,
            can_craft_at: None,
            message: Some(Box::new(RawTextWithEntities::TextWithEntities {
                text: "for you".to_owned(),
                entities: Vec::new(),
            })),
        };
        let gift = Gift::from_action(action).expect("unique gift action parses");
        assert_eq!(gift.is_name_hidden, Some(true));
        assert_eq!(gift.is_private, Some(true));
        assert_eq!(gift.text.as_ref().map(|t| t.text.as_str()), Some("for you"));
    }

    #[test]
    fn messages_sticker_set_thumb_fallback_and_wrapper_raw() {
        use mgngram_tl::generated::types::{
            PhotoSize as RawPhotoSize, StickerKeyword as RawStickerKeyword,
            StickerPack as RawStickerPack,
        };
        let mut doc = document();
        if let RawDocument::Document { thumbs, .. } = &mut doc {
            *thumbs = Some(vec![Box::new(RawPhotoSize::PhotoSize {
                r#type: "s".to_owned(),
                w: 100,
                h: 100,
                size: 1000,
            })]);
        }
        let inner = RawStickerSet::StickerSet {
            archived: false,
            official: false,
            masks: false,
            emojis: false,
            text_color: false,
            channel_emoji_status: false,
            creator: false,
            installed_date: None,
            id: 1,
            access_hash: 2,
            title: "Set".to_owned(),
            short_name: "myset".to_owned(),
            thumbs: None,
            thumb_dc_id: None,
            thumb_version: None,
            thumb_document_id: None,
            count: 1,
            hash: 4,
        };
        let wrapper = RawMessagesStickerSet::StickerSet {
            set: Box::new(inner),
            packs: vec![Box::new(RawStickerPack::StickerPack {
                emoticon: "x".to_owned(),
                documents: vec![555],
            })],
            keywords: vec![Box::new(RawStickerKeyword::StickerKeyword {
                document_id: 555,
                keyword: vec!["hi".to_owned()],
            })],
            documents: vec![Box::new(doc)],
        };
        let set = StickerSet::from_messages_raw(&wrapper).expect("messages set parses");
        let thumbs = set.thumbs.as_ref().expect("first document thumb fallback");
        assert_eq!(thumbs.len(), 1);
        assert_eq!((thumbs[0].width, thumbs[0].height), (100, 100));
        assert_eq!(set.to_messages_raw(), Some(wrapper));
    }
}
