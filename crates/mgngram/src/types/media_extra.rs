//! Remaining core message-media types: [`Contact`], [`Location`],
//! [`Venue`], [`Dice`], [`Game`], [`Invoice`], [`Poll`],
//! [`PollOption`] and [`WebPage`].
//!
//! Field extraction mirrors Kurigram's `_parse` methods at `778ab4d`.
//! The whole raw media constructor is preserved in each type's `raw`
//! field, so no field the server sent is dropped in either direction,
//! including nested media Kurigram parses through types that land in
//! later batches (`MessageContent`, `FormattedText`, story, giveaway,
//! paid media, checklist and widget media stay declared for later
//! batches and roundtrip through `Message::raw` meanwhile).
//!
//! Declared deviations from Kurigram, all from the no-invented-values
//! rule: a poll option keeps its persistent id as the exact bytes the
//! server sent instead of a lossy string decode, voter counts stay
//! `None` when the server sent no results instead of Kurigram's zero,
//! and recent voters / option authors are explicit peer ids because
//! object resolution belongs to the client layer.

use crate::enums::PollType;
use crate::storage::get_peer_id;
use crate::types::MessageEntity;
use crate::types::media::{Animation, Audio, Document, Photo, Video};
use crate::types::payments::LabeledPrice;
use mgngram_tl::generated::types::{
    Document as RawDocument, DocumentAttribute as RawDocumentAttribute, Game as RawGame,
    GeoPoint as RawGeoPoint, Invoice as RawInvoice, MessageMedia as RawMessageMedia,
    Poll as RawPoll, PollResults as RawPollResults, TextWithEntities as RawTextWithEntities,
    WebPage as RawWebPage,
};

fn non_empty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

fn entities(raw: &RawTextWithEntities) -> Vec<MessageEntity> {
    match raw {
        RawTextWithEntities::TextWithEntities { entities, .. } => entities
            .iter()
            .map(|entity| MessageEntity::from_raw((**entity).clone()))
            .collect(),
    }
}

fn text_of(raw: &RawTextWithEntities) -> String {
    match raw {
        RawTextWithEntities::TextWithEntities { text, .. } => text.clone(),
    }
}

/// A shared phone contact, Kurigram's `Contact`.
#[derive(Debug, Clone, PartialEq)]
pub struct Contact {
    pub phone_number: String,
    pub first_name: String,
    pub last_name: Option<String>,
    pub user_id: Option<i64>,
    pub vcard: Option<String>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Contact {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaContact {
            phone_number,
            first_name,
            last_name,
            vcard,
            user_id,
        } = raw
        else {
            return None;
        };
        Some(Self {
            phone_number: phone_number.clone(),
            first_name: first_name.clone(),
            last_name: non_empty(last_name),
            user_id: if *user_id == 0 { None } else { Some(*user_id) },
            vcard: non_empty(vcard),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A point on the map, Kurigram's `Location`.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub longitude: Option<f64>,
    pub latitude: Option<f64>,
    pub accuracy_radius: Option<i32>,
    pub address: Option<String>,
    pub live_period: Option<i32>,
    pub heading: Option<i32>,
    pub proximity_alert_radius: Option<i32>,
    /// Whole raw geo point as received, access hash included.
    pub raw: Option<Box<RawGeoPoint>>,
}

impl Location {
    /// Kurigram's `Location._parse` for a bare geo point. An empty
    /// geo point yields `None`, exactly as Kurigram returns `None`.
    #[must_use]
    pub fn from_geo(raw: &RawGeoPoint) -> Option<Self> {
        let RawGeoPoint::GeoPoint {
            long,
            lat,
            accuracy_radius,
            ..
        } = raw
        else {
            return None;
        };
        Some(Self {
            longitude: Some(*long),
            latitude: Some(*lat),
            accuracy_radius: *accuracy_radius,
            address: None,
            live_period: None,
            heading: None,
            proximity_alert_radius: None,
            raw: Some(Box::new(raw.clone())),
        })
    }

    /// Kurigram's `Location._parse` for geo and live-geo media.
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        match raw {
            RawMessageMedia::MessageMediaGeo { geo } => Self::from_geo(geo),
            RawMessageMedia::MessageMediaGeoLive {
                geo,
                heading,
                period,
                proximity_notification_radius,
            } => {
                let mut location = Self::from_geo(geo).unwrap_or(Self {
                    longitude: None,
                    latitude: None,
                    accuracy_radius: None,
                    address: None,
                    live_period: None,
                    heading: None,
                    proximity_alert_radius: None,
                    raw: Some(Box::new((**geo).clone())),
                });
                location.live_period = Some(*period);
                location.heading = *heading;
                location.proximity_alert_radius = *proximity_notification_radius;
                Some(location)
            }
            _ => None,
        }
    }
}

/// A venue, Kurigram's `Venue`. The provider string Kurigram drops
/// stays in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct Venue {
    pub location: Option<Location>,
    pub title: String,
    pub address: String,
    pub foursquare_id: Option<String>,
    pub foursquare_type: Option<String>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Venue {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaVenue {
            geo,
            title,
            address,
            venue_id,
            venue_type,
            ..
        } = raw
        else {
            return None;
        };
        Some(Self {
            location: Location::from_geo(geo),
            title: title.clone(),
            address: address.clone(),
            foursquare_id: non_empty(venue_id),
            foursquare_type: non_empty(venue_type),
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A dice roll, Kurigram's `Dice`. The emoji-game outcome, when the
/// server sends one, stays in `raw`.
#[derive(Debug, Clone, PartialEq)]
pub struct Dice {
    pub emoji: String,
    pub value: i32,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl Dice {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaDice {
            value, emoticon, ..
        } = raw
        else {
            return None;
        };
        Some(Self {
            emoji: emoticon.clone(),
            value: *value,
            raw: Some(Box::new(raw.clone())),
        })
    }
}

/// A game, Kurigram's `Game`.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub id: i64,
    pub title: String,
    pub short_name: String,
    pub description: String,
    pub photo: Option<Photo>,
    pub animation: Option<Animation>,
    /// Whole raw game constructor as received, access hash included.
    pub raw: Option<Box<RawGame>>,
}

impl Game {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaGame { game } = raw else {
            return None;
        };
        let RawGame::Game {
            id,
            short_name,
            title,
            description,
            photo,
            document,
            ..
        } = &**game;
        Some(Self {
            id: *id,
            title: title.clone(),
            short_name: short_name.clone(),
            description: description.clone(),
            photo: Photo::from_raw((**photo).clone(), None),
            animation: document
                .as_deref()
                .and_then(|document| Animation::from_raw(document.clone())),
            raw: Some(Box::new((**game).clone())),
        })
    }
}

/// An invoice, Kurigram's `Invoice` as parsed from message media.
/// Photo and extended media stay in `raw`, as in Kurigram's own TODO.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Invoice {
    pub currency: String,
    pub is_test: bool,
    pub title: Option<String>,
    pub description: Option<String>,
    pub total_amount: Option<i64>,
    pub start_parameter: Option<String>,
    pub prices: Option<Vec<LabeledPrice>>,
    pub is_name_requested: Option<bool>,
    pub is_phone_requested: Option<bool>,
    pub is_email_requested: Option<bool>,
    pub is_shipping_address_requested: Option<bool>,
    pub is_flexible: Option<bool>,
    pub is_phone_to_provider: Option<bool>,
    pub is_email_to_provider: Option<bool>,
    pub is_recurring: Option<bool>,
    pub max_tip_amount: Option<i64>,
    pub suggested_tip_amounts: Option<Vec<i64>>,
    pub terms_url: Option<String>,
    /// Subscription period in seconds for recurring invoices;
    /// `None` when the constructor does not carry it. Kurigram
    /// keeps it only in `raw`; exposed here so typed callers do
    /// not have to parse the raw constructor.
    pub subscription_period: Option<i32>,
    pub receipt_msg_id: Option<i32>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
    /// Whole raw invoice constructor as received in a payment form.
    pub raw_invoice: Option<Box<RawInvoice>>,
}

impl Invoice {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaInvoice {
            shipping_address_requested,
            test,
            title,
            description,
            receipt_msg_id,
            currency,
            total_amount,
            start_param,
            ..
        } = raw
        else {
            return None;
        };
        Some(Self {
            currency: currency.clone(),
            is_test: *test,
            title: Some(title.clone()),
            description: Some(description.clone()),
            total_amount: Some(*total_amount),
            start_parameter: non_empty(start_param),
            is_shipping_address_requested: Some(*shipping_address_requested),
            receipt_msg_id: *receipt_msg_id,
            raw: Some(Box::new(raw.clone())),
            ..Self::default()
        })
    }

    /// Parse a raw invoice constructor, as in a payment form,
    /// mirroring Kurigram's `Invoice._parse`.
    #[must_use]
    pub fn from_raw_invoice(raw: &RawInvoice) -> Self {
        let RawInvoice::Invoice {
            test,
            name_requested,
            phone_requested,
            email_requested,
            shipping_address_requested,
            flexible,
            phone_to_provider,
            email_to_provider,
            recurring,
            currency,
            prices,
            max_tip_amount,
            suggested_tip_amounts,
            terms_url,
            subscription_period,
        } = raw;
        Self {
            currency: currency.clone(),
            is_test: *test,
            prices: (!prices.is_empty()).then(|| {
                prices
                    .iter()
                    .map(|price| LabeledPrice::from_raw(price))
                    .collect()
            }),
            is_name_requested: Some(*name_requested),
            is_phone_requested: Some(*phone_requested),
            is_email_requested: Some(*email_requested),
            is_shipping_address_requested: Some(*shipping_address_requested),
            is_flexible: Some(*flexible),
            is_phone_to_provider: Some(*phone_to_provider),
            is_email_to_provider: Some(*email_to_provider),
            is_recurring: Some(*recurring),
            max_tip_amount: *max_tip_amount,
            suggested_tip_amounts: suggested_tip_amounts
                .clone()
                .filter(|amounts| !amounts.is_empty()),
            terms_url: terms_url.clone(),
            subscription_period: *subscription_period,
            raw_invoice: Some(Box::new(raw.clone())),
            ..Self::default()
        }
    }
}

/// One poll option, Kurigram's `PollOption`.
#[derive(Debug, Clone, PartialEq)]
pub struct PollOption {
    /// Exact persistent-id bytes the server sent.
    pub persistent_id: Vec<u8>,
    pub text: String,
    pub text_entities: Vec<MessageEntity>,
    pub voter_count: Option<i32>,
    pub vote_percentage: Option<i32>,
    /// High-level peer ids of recent voters; object resolution
    /// belongs to the client layer.
    pub recent_voter_ids: Option<Vec<i64>>,
    pub added_by_peer_id: Option<i64>,
    pub addition_date: Option<i32>,
}

/// A native poll, Kurigram's `Poll`. Question, option and explanation
/// text are explicit with their entities until `FormattedText` lands;
/// attached, option and explanation media stay in `raw` until
/// `MessageContent` lands.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram poll flags, kept explicit.
pub struct Poll {
    pub id: String,
    pub question: String,
    pub question_entities: Vec<MessageEntity>,
    pub options: Vec<PollOption>,
    pub total_voter_count: Option<i32>,
    pub is_closed: bool,
    pub is_anonymous: bool,
    pub poll_type: PollType,
    pub allows_multiple_answers: bool,
    pub allows_revoting: bool,
    pub members_only: bool,
    pub country_codes: Option<Vec<String>>,
    pub chosen_option_ids: Option<Vec<i32>>,
    pub correct_option_ids: Option<Vec<i32>>,
    pub explanation: Option<String>,
    pub explanation_entities: Option<Vec<MessageEntity>>,
    pub open_period: Option<i32>,
    pub close_date: Option<i32>,
    /// Whole raw poll constructor as received.
    pub raw: Option<Box<RawPoll>>,
    /// Whole raw poll-results constructor as received.
    pub raw_results: Option<Box<RawPollResults>>,
}

/// Kurigram's `Poll.get_vote_percentage`, kept faithful so percentages
/// match Kurigram exactly, including its largest-remainder pass.
fn vote_percentages(voter_counts: &[i32], total_voter_count: i32) -> Vec<i32> {
    let total: i32 = voter_counts.iter().sum();
    let total_voter_count = total_voter_count.min(total);
    let mut result = vec![0; voter_counts.len()];
    if total_voter_count == 0 {
        return result;
    }
    if total_voter_count != total {
        for (index, count) in voter_counts.iter().enumerate() {
            result[index] = (count * 200 + total_voter_count) / total_voter_count / 2;
        }
        return result;
    }
    let mut percent_sum = 0;
    let mut gap = vec![0; voter_counts.len()];
    for (index, count) in voter_counts.iter().enumerate() {
        let multiplied = count * 100;
        result[index] = multiplied / total_voter_count;
        gap[index] = (result[index] + 1) * total_voter_count - multiplied;
        percent_sum += result[index];
    }
    if percent_sum == 100 {
        return result;
    }
    // Kurigram groups options by voter count, then hands the missing
    // points to the groups with the smallest gap first.
    let mut groups: Vec<(i32, usize, i32)> = Vec::new();
    for (index, count) in voter_counts.iter().enumerate() {
        let key = count + 1;
        if let Some(group) = groups.iter_mut().find(|group| group.0 == key) {
            group.2 += 1;
        } else {
            groups.push((key, index, 1));
        }
    }
    groups.sort_by_key(|group| gap[group.1]);
    let mut remaining = 100 - percent_sum;
    for group in &groups {
        if remaining <= 0 {
            break;
        }
        let mut handed = 0;
        for (index, count) in voter_counts.iter().enumerate() {
            if count + 1 == group.0 && handed < remaining {
                result[index] += 1;
                handed += 1;
            }
        }
        remaining -= handed.min(group.2);
    }
    result
}

impl Poll {
    #[must_use]
    #[allow(clippy::too_many_lines)] // One pass over poll, answers and results.
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaPoll { poll, results, .. } = raw else {
            return None;
        };
        let RawPoll::Poll {
            id,
            closed,
            public_voters,
            multiple_choice,
            quiz,
            revoting_disabled,
            subscribers_only,
            question,
            answers,
            close_period,
            close_date,
            countries_iso2,
            ..
        } = &**poll;
        let RawPollResults::PollResults {
            results: answer_results,
            total_voters,
            solution,
            solution_entities,
            ..
        } = &**results;

        let result_list: Vec<_> = match answer_results {
            Some(list) => list.iter().map(|item| (**item).clone()).collect(),
            None => Vec::new(),
        };
        let voter_counts: Vec<i32> = (0..answers.len())
            .map(|index| {
                result_list
                    .get(index)
                    .and_then(|result| match result {
                        mgngram_tl::generated::types::PollAnswerVoters::PollAnswerVoters {
                            voters,
                            ..
                        } => *voters,
                    })
                    .unwrap_or(0)
            })
            .collect();
        let percentages = vote_percentages(&voter_counts, total_voters.unwrap_or(0));

        let mut chosen_option_ids = Vec::new();
        let mut correct_option_ids = Vec::new();
        let mut options = Vec::new();
        for (index, answer) in answers.iter().enumerate() {
            let mgngram_tl::generated::types::PollAnswer::PollAnswer {
                text,
                option,
                added_by,
                date,
                ..
            } = &**answer
            else {
                continue;
            };
            let result = result_list.get(index);
            let (voter_count, recent_voter_ids) = match result {
                Some(mgngram_tl::generated::types::PollAnswerVoters::PollAnswerVoters {
                    chosen,
                    correct,
                    voters,
                    recent_voters,
                    ..
                }) => {
                    if *chosen {
                        chosen_option_ids.push(i32::try_from(index).unwrap_or(i32::MAX));
                    }
                    if *correct {
                        correct_option_ids.push(i32::try_from(index).unwrap_or(i32::MAX));
                    }
                    (
                        *voters,
                        recent_voters
                            .as_ref()
                            .map(|peers| peers.iter().map(|peer| get_peer_id(peer)).collect()),
                    )
                }
                None => (None, None),
            };
            options.push(PollOption {
                persistent_id: option.clone(),
                text: text_of(text),
                text_entities: entities(text),
                voter_count,
                vote_percentage: if answer_results.is_some() {
                    percentages.get(index).copied()
                } else {
                    None
                },
                recent_voter_ids,
                added_by_peer_id: added_by.as_deref().map(get_peer_id),
                addition_date: *date,
            });
        }

        Some(Self {
            id: id.to_string(),
            question: text_of(question),
            question_entities: entities(question),
            options,
            total_voter_count: *total_voters,
            is_closed: *closed,
            is_anonymous: !public_voters,
            poll_type: if *quiz {
                PollType::Quiz
            } else {
                PollType::Regular
            },
            allows_multiple_answers: *multiple_choice,
            allows_revoting: !revoting_disabled,
            members_only: *subscribers_only,
            country_codes: countries_iso2.clone().filter(|codes| !codes.is_empty()),
            chosen_option_ids: if chosen_option_ids.is_empty() {
                None
            } else {
                Some(chosen_option_ids)
            },
            correct_option_ids: if correct_option_ids.is_empty() {
                None
            } else {
                Some(correct_option_ids)
            },
            explanation: solution.clone().filter(|text| !text.is_empty()),
            explanation_entities: solution_entities.as_ref().map(|list| {
                list.iter()
                    .map(|entity| MessageEntity::from_raw((**entity).clone()))
                    .collect()
            }),
            open_period: *close_period,
            close_date: *close_date,
            raw: Some(Box::new((**poll).clone())),
            raw_results: Some(Box::new((**results).clone())),
        })
    }
}

/// A web page preview, Kurigram's `WebPage`. A not-modified page
/// yields `None`, exactly as Kurigram returns `None` there; the
/// cached page and attributes stay in `raw`.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram web page flags, kept explicit.
pub struct WebPage {
    pub id: String,
    pub url: Option<String>,
    pub display_url: Option<String>,
    pub page_type: Option<String>,
    pub site_name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub audio: Option<Audio>,
    pub document: Option<Document>,
    pub photo: Option<Photo>,
    pub animation: Option<Animation>,
    pub video: Option<Video>,
    pub embed_url: Option<String>,
    pub embed_type: Option<String>,
    pub embed_width: Option<i32>,
    pub embed_height: Option<i32>,
    pub has_large_media: Option<bool>,
    pub prefer_large_media: bool,
    pub prefer_small_media: bool,
    pub manual: bool,
    pub safe: bool,
    pub duration: Option<i32>,
    pub author: Option<String>,
    /// Whole raw media constructor as received.
    pub raw: Option<Box<RawMessageMedia>>,
}

impl WebPage {
    #[must_use]
    pub fn from_media(raw: &RawMessageMedia) -> Option<Self> {
        let RawMessageMedia::MessageMediaWebPage {
            force_large_media,
            force_small_media,
            manual,
            safe,
            webpage,
        } = raw
        else {
            return None;
        };
        let mut page = Self {
            id: String::new(),
            url: None,
            display_url: None,
            page_type: None,
            site_name: None,
            title: None,
            description: None,
            audio: None,
            document: None,
            photo: None,
            animation: None,
            video: None,
            embed_url: None,
            embed_type: None,
            embed_width: None,
            embed_height: None,
            has_large_media: None,
            prefer_large_media: *force_large_media,
            prefer_small_media: *force_small_media,
            manual: *manual,
            safe: *safe,
            duration: None,
            author: None,
            raw: Some(Box::new(raw.clone())),
        };
        match &**webpage {
            RawWebPage::WebPageNotModified { .. } => return None,
            RawWebPage::WebPageEmpty { id, url } | RawWebPage::WebPagePending { id, url, .. } => {
                page.id = id.to_string();
                page.url.clone_from(url);
            }
            RawWebPage::WebPage {
                has_large_media,
                id,
                url,
                display_url,
                r#type: page_type,
                site_name,
                title,
                description,
                photo,
                embed_url,
                embed_type,
                embed_width,
                embed_height,
                duration,
                author,
                document,
                ..
            } => {
                page.id = id.to_string();
                page.url = Some(url.clone());
                page.display_url = Some(display_url.clone());
                page.page_type.clone_from(page_type);
                page.site_name.clone_from(site_name);
                page.title.clone_from(title);
                page.description.clone_from(description);
                page.photo = photo
                    .as_deref()
                    .and_then(|photo| Photo::from_raw(photo.clone(), None));
                page.embed_url.clone_from(embed_url);
                page.embed_type.clone_from(embed_type);
                page.embed_width = *embed_width;
                page.embed_height = *embed_height;
                page.has_large_media = Some(*has_large_media);
                page.duration = *duration;
                page.author.clone_from(author);
                if let Some(document) = document.as_deref() {
                    parse_webpage_document(&mut page, document.clone());
                }
            }
        }
        Some(page)
    }
}

/// Kurigram's web-page document dispatch: audio, animated, video,
/// else plain document.
fn parse_webpage_document(page: &mut WebPage, document: RawDocument) {
    let attributes: &[Box<RawDocumentAttribute>] = match &document {
        RawDocument::Document { attributes, .. } => attributes,
        RawDocument::DocumentEmpty { .. } => return,
    };
    let has = |predicate: fn(&RawDocumentAttribute) -> bool| {
        attributes.iter().any(|attribute| predicate(attribute))
    };
    if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeAudio { .. })) {
        page.audio = Audio::from_raw(document);
    } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeAnimated)) {
        page.animation = Animation::from_raw(document);
    } else if has(|a| matches!(a, RawDocumentAttribute::DocumentAttributeVideo { .. })) {
        page.video = Video::from_raw(document, None, None, None, None);
    } else {
        page.document = Document::from_raw(document);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgngram_tl::generated::types::{
        GeoPoint as RawGeo, MessageEntity as RawEntity, Photo as RawPhoto,
        PollAnswer as RawPollAnswer, PollAnswerVoters as RawPollAnswerVoters,
    };

    fn geo() -> RawGeo {
        RawGeo::GeoPoint {
            long: 31.25,
            lat: 30.06,
            access_hash: 77,
            accuracy_radius: Some(15),
        }
    }

    #[test]
    fn contact_keeps_every_field_and_empties_become_none() {
        let media = RawMessageMedia::MessageMediaContact {
            phone_number: "+201000000000".to_owned(),
            first_name: "Mahmoud".to_owned(),
            last_name: String::new(),
            vcard: String::new(),
            user_id: 0,
        };
        let contact = Contact::from_media(&media).expect("contact parses");
        assert_eq!(contact.phone_number, "+201000000000");
        assert_eq!(contact.first_name, "Mahmoud");
        assert_eq!(contact.last_name, None);
        assert_eq!(contact.vcard, None);
        assert_eq!(contact.user_id, None);
        assert_eq!(contact.raw.as_deref(), Some(&media));
    }

    #[test]
    fn live_location_keeps_period_heading_and_radius() {
        let media = RawMessageMedia::MessageMediaGeoLive {
            geo: Box::new(geo()),
            heading: Some(90),
            period: 3600,
            proximity_notification_radius: Some(100),
        };
        let location = Location::from_media(&media).expect("live location parses");
        assert_eq!(location.longitude, Some(31.25));
        assert_eq!(location.latitude, Some(30.06));
        assert_eq!(location.accuracy_radius, Some(15));
        assert_eq!(location.live_period, Some(3600));
        assert_eq!(location.heading, Some(90));
        assert_eq!(location.proximity_alert_radius, Some(100));
        assert_eq!(location.raw.as_deref(), Some(&geo()));
    }

    #[test]
    fn empty_geo_point_is_none_like_kurigram() {
        assert!(Location::from_geo(&RawGeo::GeoPointEmpty).is_none());
    }

    #[test]
    fn venue_keeps_provider_in_raw() {
        let media = RawMessageMedia::MessageMediaVenue {
            geo: Box::new(geo()),
            title: "Cafe".to_owned(),
            address: "Street".to_owned(),
            provider: "foursquare".to_owned(),
            venue_id: "abc".to_owned(),
            venue_type: String::new(),
        };
        let venue = Venue::from_media(&media).expect("venue parses");
        assert_eq!(venue.title, "Cafe");
        assert_eq!(venue.foursquare_id.as_deref(), Some("abc"));
        assert_eq!(venue.foursquare_type, None);
        assert_eq!(venue.location.and_then(|l| l.longitude), Some(31.25));
        assert_eq!(venue.raw.as_deref(), Some(&media));
    }

    #[test]
    fn dice_and_invoice_keep_every_field() {
        let dice_media = RawMessageMedia::MessageMediaDice {
            value: 6,
            emoticon: "dice".to_owned(),
            game_outcome: None,
        };
        let dice = Dice::from_media(&dice_media).expect("dice parses");
        assert_eq!(dice.value, 6);
        assert_eq!(dice.emoji, "dice");
        assert_eq!(dice.raw.as_deref(), Some(&dice_media));

        let invoice_media = RawMessageMedia::MessageMediaInvoice {
            shipping_address_requested: true,
            test: true,
            title: "Item".to_owned(),
            description: "Desc".to_owned(),
            photo: None,
            receipt_msg_id: Some(42),
            currency: "EGP".to_owned(),
            total_amount: 1500,
            start_param: String::new(),
            extended_media: None,
        };
        let invoice = Invoice::from_media(&invoice_media).expect("invoice parses");
        assert_eq!(invoice.currency, "EGP");
        assert!(invoice.is_test);
        assert_eq!(invoice.total_amount, Some(1500));
        assert_eq!(invoice.start_parameter, None);
        assert_eq!(invoice.is_shipping_address_requested, Some(true));
        assert_eq!(invoice.receipt_msg_id, Some(42));
        assert_eq!(invoice.raw.as_deref(), Some(&invoice_media));
    }

    #[test]
    fn game_keeps_access_hash_in_raw() {
        let media = RawMessageMedia::MessageMediaGame {
            game: Box::new(RawGame::Game {
                id: 9,
                access_hash: 123,
                short_name: "game".to_owned(),
                title: "Game".to_owned(),
                description: "Desc".to_owned(),
                photo: Box::new(RawPhoto::PhotoEmpty { id: 1 }),
                document: None,
            }),
        };
        let game = Game::from_media(&media).expect("game parses");
        assert_eq!(game.id, 9);
        assert_eq!(game.short_name, "game");
        assert!(game.photo.is_none());
        assert!(matches!(
            game.raw.as_deref(),
            Some(RawGame::Game {
                access_hash: 123,
                ..
            })
        ));
    }

    fn text_with_entities(text: &str) -> RawTextWithEntities {
        RawTextWithEntities::TextWithEntities {
            text: text.to_owned(),
            entities: vec![Box::new(RawEntity::MessageEntityBold {
                offset: 0,
                length: 1,
            })],
        }
    }

    #[test]
    fn poll_keeps_options_results_and_chosen() {
        let media = RawMessageMedia::MessageMediaPoll {
            poll: Box::new(RawPoll::Poll {
                id: 555,
                closed: false,
                public_voters: false,
                multiple_choice: true,
                quiz: true,
                open_answers: false,
                revoting_disabled: true,
                shuffle_answers: false,
                hide_results_until_close: false,
                creator: false,
                subscribers_only: false,
                question: Box::new(text_with_entities("Q?")),
                answers: vec![
                    Box::new(RawPollAnswer::PollAnswer {
                        text: Box::new(text_with_entities("A")),
                        option: vec![1],
                        media: None,
                        added_by: None,
                        date: None,
                    }),
                    Box::new(RawPollAnswer::PollAnswer {
                        text: Box::new(text_with_entities("B")),
                        option: vec![2],
                        media: None,
                        added_by: None,
                        date: None,
                    }),
                ],
                close_period: Some(60),
                close_date: None,
                countries_iso2: Some(vec!["EG".to_owned()]),
                hash: 7,
            }),
            results: Box::new(RawPollResults::PollResults {
                min: false,
                has_unread_votes: false,
                can_view_stats: false,
                results: Some(vec![
                    Box::new(RawPollAnswerVoters::PollAnswerVoters {
                        chosen: true,
                        correct: true,
                        option: vec![1],
                        voters: Some(3),
                        recent_voters: None,
                    }),
                    Box::new(RawPollAnswerVoters::PollAnswerVoters {
                        chosen: false,
                        correct: false,
                        option: vec![2],
                        voters: Some(1),
                        recent_voters: None,
                    }),
                ]),
                total_voters: Some(4),
                recent_voters: None,
                solution: Some("Because".to_owned()),
                solution_entities: Some(vec![]),
                solution_media: None,
            }),
            attached_media: None,
        };
        let poll = Poll::from_media(&media).expect("poll parses");
        assert_eq!(poll.id, "555");
        assert_eq!(poll.question, "Q?");
        assert_eq!(poll.question_entities.len(), 1);
        assert_eq!(poll.options.len(), 2);
        assert_eq!(poll.options[0].persistent_id, vec![1]);
        assert_eq!(poll.options[0].voter_count, Some(3));
        assert_eq!(poll.options[0].vote_percentage, Some(75));
        assert_eq!(poll.options[1].vote_percentage, Some(25));
        assert_eq!(poll.chosen_option_ids, Some(vec![0]));
        assert_eq!(poll.correct_option_ids, Some(vec![0]));
        assert!(poll.is_anonymous);
        assert_eq!(poll.poll_type, PollType::Quiz);
        assert!(!poll.allows_revoting);
        assert_eq!(poll.country_codes, Some(vec!["EG".to_owned()]));
        assert_eq!(poll.explanation.as_deref(), Some("Because"));
        assert!(poll.raw.is_some() && poll.raw_results.is_some());
    }

    #[test]
    fn webpage_not_modified_is_none_and_pending_keeps_url() {
        let not_modified = RawMessageMedia::MessageMediaWebPage {
            force_large_media: false,
            force_small_media: false,
            manual: false,
            safe: false,
            webpage: Box::new(RawWebPage::WebPageNotModified {
                cached_page_views: Some(3),
            }),
        };
        assert!(WebPage::from_media(&not_modified).is_none());

        let pending = RawMessageMedia::MessageMediaWebPage {
            force_large_media: true,
            force_small_media: false,
            manual: true,
            safe: true,
            webpage: Box::new(RawWebPage::WebPagePending {
                id: 8,
                url: Some("https://example.com".to_owned()),
                date: 100,
            }),
        };
        let page = WebPage::from_media(&pending).expect("pending page parses");
        assert_eq!(page.id, "8");
        assert_eq!(page.url.as_deref(), Some("https://example.com"));
        assert!(page.prefer_large_media && page.manual && page.safe);
        assert_eq!(page.raw.as_deref(), Some(&pending));
    }

    #[test]
    fn invoice_subscription_period_is_exposed() {
        let raw = RawInvoice::Invoice {
            test: false,
            name_requested: false,
            phone_requested: false,
            email_requested: false,
            shipping_address_requested: false,
            flexible: false,
            phone_to_provider: false,
            email_to_provider: false,
            recurring: true,
            currency: "XTR".to_owned(),
            prices: Vec::new(),
            max_tip_amount: None,
            suggested_tip_amounts: None,
            terms_url: None,
            subscription_period: Some(2_592_000),
        };
        let parsed = Invoice::from_raw_invoice(&raw);
        assert_eq!(parsed.is_recurring, Some(true));
        assert_eq!(parsed.subscription_period, Some(2_592_000));
        assert_eq!(parsed.raw_invoice.as_deref(), Some(&raw));
    }
}
