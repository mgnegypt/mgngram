//! Authorization types, Kurigram's `types/authorization` folder:
//! [`ActiveSession`], [`ActiveSessions`], [`SentCode`],
//! [`TermsOfService`], [`PhoneNumberAuthenticationSettings`] and the
//! Firebase settings it carries.
//!
//! Field extraction mirrors Kurigram's `_parse`/`write` at `778ab4d`:
//! empty strings Kurigram maps to `None` stay `None`, a zero
//! timestamp stays `None`, and the whole raw constructor is
//! preserved in each type's `raw` field so fields Kurigram does not
//! expose (for example `sim_bind_primary`, or a `SentCode` success
//! or payment constructor) are never dropped in either direction.
//! Dates stay unix timestamps; the datetime surface lands with the
//! methods that expose it.

use crate::enums::{NextCodeType, SentCodeType};
use crate::types::MessageEntity;
use mgngram_tl::generated::types::account::Authorizations as RawAuthorizations;
use mgngram_tl::generated::types::auth::{
    CodeType as RawCodeType, SentCode as RawSentCode, SentCodeType as RawSentCodeType,
};
use mgngram_tl::generated::types::help::TermsOfService as RawTermsOfService;
use mgngram_tl::generated::types::{
    Authorization as RawAuthorization, CodeSettings as RawCodeSettings, DataJSON as RawDataJson,
};

fn empty_to_none(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

fn timestamp_to_option(value: i32) -> Option<i32> {
    if value == 0 { None } else { Some(value) }
}

/// One active session, Kurigram's `ActiveSession`.
#[derive(Debug, Clone, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Kurigram session flags, kept explicit.
pub struct ActiveSession {
    /// Session identifier (the raw `hash`).
    pub id: i64,
    pub device_model: String,
    pub platform: Option<String>,
    pub system_version: String,
    pub api_id: i32,
    pub application_name: String,
    pub application_version: String,
    /// Unix time the user logged in; `None` when the raw value is 0.
    pub log_in_date: Option<i32>,
    /// Unix time the session was last used; `None` when raw is 0.
    pub last_active_date: Option<i32>,
    pub ip_address: Option<String>,
    /// Kurigram fills this from the raw `region`, like `region`.
    pub location: Option<String>,
    pub country: Option<String>,
    pub region: Option<String>,
    pub can_accept_secret_chats: bool,
    pub can_accept_calls: bool,
    pub is_current: Option<bool>,
    pub is_password_pending: Option<bool>,
    pub is_unconfirmed: Option<bool>,
    pub is_official_application: Option<bool>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawAuthorization>>,
}

impl ActiveSession {
    /// Parse a raw authorization, mirroring Kurigram's `_parse`.
    #[must_use]
    pub fn from_raw(raw: &RawAuthorization) -> Self {
        let RawAuthorization::Authorization {
            current,
            official_app,
            password_pending,
            encrypted_requests_disabled,
            call_requests_disabled,
            unconfirmed,
            sim_bind_primary: _,
            hash,
            device_model,
            platform,
            system_version,
            api_id,
            app_name,
            app_version,
            date_created,
            date_active,
            ip,
            country,
            region,
        } = raw;
        Self {
            id: *hash,
            device_model: device_model.clone(),
            platform: empty_to_none(platform),
            system_version: system_version.clone(),
            api_id: *api_id,
            application_name: app_name.clone(),
            application_version: app_version.clone(),
            log_in_date: timestamp_to_option(*date_created),
            last_active_date: timestamp_to_option(*date_active),
            ip_address: empty_to_none(ip),
            location: empty_to_none(region),
            country: empty_to_none(country),
            region: empty_to_none(region),
            can_accept_secret_chats: !encrypted_requests_disabled,
            can_accept_calls: !call_requests_disabled,
            is_current: Some(*current),
            is_password_pending: Some(*password_pending),
            is_unconfirmed: Some(*unconfirmed),
            is_official_application: Some(*official_app),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Rebuild the raw constructor. Fields Kurigram does not expose
    /// (`sim_bind_primary`) come from the preserved raw when present.
    #[must_use]
    pub fn to_raw(&self) -> RawAuthorization {
        let sim_bind_primary = match self.raw.as_deref() {
            Some(RawAuthorization::Authorization {
                sim_bind_primary, ..
            }) => *sim_bind_primary,
            None => false,
        };
        RawAuthorization::Authorization {
            current: self.is_current.unwrap_or(false),
            official_app: self.is_official_application.unwrap_or(false),
            password_pending: self.is_password_pending.unwrap_or(false),
            encrypted_requests_disabled: !self.can_accept_secret_chats,
            call_requests_disabled: !self.can_accept_calls,
            unconfirmed: self.is_unconfirmed.unwrap_or(false),
            sim_bind_primary,
            hash: self.id,
            device_model: self.device_model.clone(),
            platform: self.platform.clone().unwrap_or_default(),
            system_version: self.system_version.clone(),
            api_id: self.api_id,
            app_name: self.application_name.clone(),
            app_version: self.application_version.clone(),
            date_created: self.log_in_date.unwrap_or(0),
            date_active: self.last_active_date.unwrap_or(0),
            ip: self.ip_address.clone().unwrap_or_default(),
            country: self.country.clone().unwrap_or_default(),
            region: self
                .region
                .clone()
                .or_else(|| self.location.clone())
                .unwrap_or_default(),
        }
    }
}

/// The active sessions list, Kurigram's `ActiveSessions`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActiveSessions {
    pub inactive_session_ttl_days: i32,
    pub active_sessions: Vec<ActiveSession>,
    /// Whole raw constructor as received.
    pub raw: Option<Box<RawAuthorizations>>,
}

impl ActiveSessions {
    /// Parse raw account authorizations.
    #[must_use]
    pub fn from_raw(raw: &RawAuthorizations) -> Self {
        let RawAuthorizations::Authorizations {
            authorization_ttl_days,
            authorizations,
        } = raw;
        Self {
            inactive_session_ttl_days: *authorization_ttl_days,
            active_sessions: authorizations
                .iter()
                .map(|session| ActiveSession::from_raw(session))
                .collect(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Rebuild the raw constructor.
    #[must_use]
    pub fn to_raw(&self) -> RawAuthorizations {
        RawAuthorizations::Authorizations {
            authorization_ttl_days: self.inactive_session_ttl_days,
            authorizations: self
                .active_sessions
                .iter()
                .map(|session| Box::new(session.to_raw()))
                .collect(),
        }
    }
}

fn sent_code_type_from_raw(raw: &RawSentCodeType) -> SentCodeType {
    match raw {
        RawSentCodeType::SentCodeTypeApp { .. } => SentCodeType::App,
        RawSentCodeType::SentCodeTypeSms { .. } => SentCodeType::Sms,
        RawSentCodeType::SentCodeTypeCall { .. } => SentCodeType::Call,
        RawSentCodeType::SentCodeTypeFlashCall { .. } => SentCodeType::FlashCall,
        RawSentCodeType::SentCodeTypeMissedCall { .. } => SentCodeType::MissedCall,
        RawSentCodeType::SentCodeTypeEmailCode { .. } => SentCodeType::EmailCode,
        RawSentCodeType::SentCodeTypeSetUpEmailRequired { .. } => SentCodeType::SetupEmailRequired,
        RawSentCodeType::SentCodeTypeFragmentSms { .. } => SentCodeType::FragmentSms,
        RawSentCodeType::SentCodeTypeFirebaseSms { .. } => SentCodeType::FirebaseSms,
        RawSentCodeType::SentCodeTypeSmsWord { .. } => SentCodeType::SmsWord,
        RawSentCodeType::SentCodeTypeSmsPhrase { .. } => SentCodeType::SmsPhrase,
    }
}

fn next_code_type_from_raw(raw: &RawCodeType) -> NextCodeType {
    match raw {
        RawCodeType::CodeTypeSms => NextCodeType::Sms,
        RawCodeType::CodeTypeCall => NextCodeType::Call,
        RawCodeType::CodeTypeFlashCall => NextCodeType::FlashCall,
        RawCodeType::CodeTypeMissedCall => NextCodeType::MissedCall,
        RawCodeType::CodeTypeFragmentSms => NextCodeType::FragmentSms,
    }
}

/// Info on a sent confirmation code, Kurigram's `SentCode`.
///
/// Kurigram's `_parse` covers the `auth.sentCode` constructor; the
/// success and payment constructors keep their fields in `raw` only,
/// explicitly, instead of inventing a code type for them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SentCode {
    /// Type of the current sent code; `None` for the success and
    /// payment constructors Kurigram does not parse into this type.
    pub code_type: Option<SentCodeType>,
    pub phone_code_hash: Option<String>,
    pub next_type: Option<NextCodeType>,
    pub timeout: Option<i32>,
    /// Whole raw constructor as received, including the sent-code
    /// type payload (length, pattern, email pattern and friends)
    /// Kurigram's enum does not carry.
    pub raw: Option<Box<RawSentCode>>,
}

impl SentCode {
    /// Parse a raw sent code, mirroring Kurigram's `_parse`.
    #[must_use]
    pub fn from_raw(raw: &RawSentCode) -> Self {
        let mut sent = Self {
            raw: Some(Box::new(raw.clone())),
            ..Self::default()
        };
        match raw {
            RawSentCode::SentCode {
                r#type,
                phone_code_hash,
                next_type,
                timeout,
            } => {
                sent.code_type = Some(sent_code_type_from_raw(r#type));
                sent.phone_code_hash = Some(phone_code_hash.clone());
                sent.next_type = next_type.as_deref().map(next_code_type_from_raw);
                sent.timeout = *timeout;
            }
            RawSentCode::SentCodePaymentRequired {
                phone_code_hash, ..
            } => {
                sent.phone_code_hash = Some(phone_code_hash.clone());
            }
            RawSentCode::SentCodeSuccess { .. } => {}
        }
        sent
    }

    /// Rebuild the raw constructor. The preserved raw wins when
    /// present, because the sent-code type payload lives only there;
    /// without it, a plain app code of length 0 is never invented,
    /// so this returns `None` unless `raw` is set.
    #[must_use]
    pub fn to_raw(&self) -> Option<RawSentCode> {
        self.raw.as_deref().cloned()
    }
}

/// Telegram's Terms of Service, Kurigram's `TermsOfService`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TermsOfService {
    /// Terms of Service identifier (the raw `DataJSON` payload).
    pub id: String,
    pub text: String,
    /// Entities in the text; empty when Kurigram would give `None`.
    pub entities: Vec<MessageEntity>,
    /// Whole raw constructor as received, carrying `popup` and
    /// `min_age_confirm`, which Kurigram does not expose.
    pub raw: Option<Box<RawTermsOfService>>,
}

impl TermsOfService {
    /// Parse raw terms of service, mirroring Kurigram's `_parse`.
    #[must_use]
    pub fn from_raw(raw: &RawTermsOfService) -> Self {
        let RawTermsOfService::TermsOfService {
            popup: _,
            id,
            text,
            entities,
            min_age_confirm: _,
        } = raw;
        let RawDataJson::DataJSON { data } = id.as_ref();
        Self {
            id: data.clone(),
            text: text.clone(),
            entities: entities
                .iter()
                .map(|entity| MessageEntity::from_raw((**entity).clone()))
                .collect(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Rebuild the raw constructor, taking `popup` and
    /// `min_age_confirm` from the preserved raw when present.
    ///
    /// # Errors
    /// Returns an error when an entity cannot convert back, matching
    /// [`MessageEntity::to_raw`]; nothing is dropped silently.
    pub fn to_raw(&self) -> Result<RawTermsOfService, String> {
        let (popup, min_age_confirm) = match self.raw.as_deref() {
            Some(RawTermsOfService::TermsOfService {
                popup,
                min_age_confirm,
                ..
            }) => (*popup, *min_age_confirm),
            None => (false, None),
        };
        Ok(RawTermsOfService::TermsOfService {
            popup,
            id: Box::new(RawDataJson::DataJSON {
                data: self.id.clone(),
            }),
            text: self.text.clone(),
            entities: self
                .entities
                .iter()
                .map(|entity| entity.to_raw().map(Box::new))
                .collect::<Result<Vec<_>, _>>()?,
            min_age_confirm,
        })
    }
}

/// Firebase settings for the official Android application,
/// Kurigram's `FirebaseAuthenticationSettingsAndroid`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FirebaseAuthenticationSettingsAndroid;

/// Firebase settings for the official iOS application, Kurigram's
/// `FirebaseAuthenticationSettingsIos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirebaseAuthenticationSettingsIos {
    /// Device token from Apple Push Notification service.
    pub device_token: String,
    /// True if App Sandbox is enabled; `None` when the raw
    /// `app_sandbox` flag field is absent.
    pub is_app_sandbox: Option<bool>,
}

/// Firebase Authentication settings, Kurigram's
/// `FirebaseAuthenticationSettings` base with its two subclasses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirebaseAuthenticationSettings {
    Android(FirebaseAuthenticationSettingsAndroid),
    Ios(FirebaseAuthenticationSettingsIos),
}

/// Settings for phone number authentication, Kurigram's
/// `PhoneNumberAuthenticationSettings`. Absent options stay absent,
/// exactly as Kurigram's `write` passes them through.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhoneNumberAuthenticationSettings {
    pub allow_flash_call: Option<bool>,
    pub allow_missed_call: Option<bool>,
    pub is_current_phone_number: Option<bool>,
    pub has_unknown_phone_number: Option<bool>,
    pub allow_sms_retriever_api: Option<bool>,
    pub firebase_authentication_settings: Option<FirebaseAuthenticationSettings>,
    pub authentication_tokens: Option<Vec<Vec<u8>>>,
    /// Whole raw constructor as received. `codeSettings` puts
    /// `token`/`app_sandbox` on flags.8, independent of
    /// `allow_firebase` on flags.7, so a parsed token survives
    /// here even when Firebase settings are absent.
    pub raw: Option<Box<RawCodeSettings>>,
}

impl PhoneNumberAuthenticationSettings {
    /// Parse raw code settings. Firebase settings are rebuilt only
    /// when the raw flag allows them: a token means iOS settings,
    /// its absence Android settings, matching Kurigram's `write`.
    #[must_use]
    pub fn from_raw(raw: &RawCodeSettings) -> Self {
        let RawCodeSettings::CodeSettings {
            allow_flashcall,
            current_number,
            allow_app_hash,
            allow_missed_call,
            allow_firebase,
            unknown_number,
            logout_tokens,
            token,
            app_sandbox,
        } = raw;
        let firebase_authentication_settings = if *allow_firebase {
            Some(match token {
                Some(device_token) => {
                    FirebaseAuthenticationSettings::Ios(FirebaseAuthenticationSettingsIos {
                        device_token: device_token.clone(),
                        is_app_sandbox: *app_sandbox,
                    })
                }
                None => {
                    FirebaseAuthenticationSettings::Android(FirebaseAuthenticationSettingsAndroid)
                }
            })
        } else {
            None
        };
        Self {
            allow_flash_call: Some(*allow_flashcall),
            allow_missed_call: Some(*allow_missed_call),
            is_current_phone_number: Some(*current_number),
            has_unknown_phone_number: Some(*unknown_number),
            allow_sms_retriever_api: Some(*allow_app_hash),
            firebase_authentication_settings,
            authentication_tokens: logout_tokens.clone(),
            raw: Some(Box::new(raw.clone())),
        }
    }

    /// Kurigram's `write`: build the raw `CodeSettings`.
    #[must_use]
    pub fn to_raw(&self) -> RawCodeSettings {
        let (token, app_sandbox) = match &self.firebase_authentication_settings {
            Some(FirebaseAuthenticationSettings::Ios(ios)) => {
                (Some(ios.device_token.clone()), ios.is_app_sandbox)
            }
            Some(FirebaseAuthenticationSettings::Android(_)) => (None, None),
            None => match self.raw.as_deref() {
                Some(RawCodeSettings::CodeSettings {
                    token, app_sandbox, ..
                }) => (token.clone(), *app_sandbox),
                None => (None, None),
            },
        };
        RawCodeSettings::CodeSettings {
            allow_flashcall: self.allow_flash_call.unwrap_or(false),
            current_number: self.is_current_phone_number.unwrap_or(false),
            allow_app_hash: self.allow_sms_retriever_api.unwrap_or(false),
            allow_missed_call: self.allow_missed_call.unwrap_or(false),
            allow_firebase: self.firebase_authentication_settings.is_some(),
            unknown_number: self.has_unknown_phone_number.unwrap_or(false),
            logout_tokens: self.authentication_tokens.clone(),
            token,
            app_sandbox,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_session() -> RawAuthorization {
        RawAuthorization::Authorization {
            current: true,
            official_app: false,
            password_pending: true,
            encrypted_requests_disabled: true,
            call_requests_disabled: false,
            unconfirmed: true,
            sim_bind_primary: true,
            hash: 42,
            device_model: "Pixel".to_owned(),
            platform: String::new(),
            system_version: "14".to_owned(),
            api_id: 123,
            app_name: "mgngram".to_owned(),
            app_version: "1.0".to_owned(),
            date_created: 1_700_000_000,
            date_active: 0,
            ip: String::new(),
            country: "EG".to_owned(),
            region: "Cairo".to_owned(),
        }
    }

    #[test]
    fn active_session_mirrors_kurigram_parse_and_roundtrips() {
        let raw = raw_session();
        let session = ActiveSession::from_raw(&raw);
        assert_eq!(session.id, 42);
        assert_eq!(session.platform, None);
        assert_eq!(session.ip_address, None);
        assert_eq!(session.location.as_deref(), Some("Cairo"));
        assert_eq!(session.log_in_date, Some(1_700_000_000));
        assert_eq!(session.last_active_date, None);
        assert!(!session.can_accept_secret_chats);
        assert!(session.can_accept_calls);
        assert_eq!(session.is_current, Some(true));
        assert_eq!(session.to_raw(), raw);
    }

    #[test]
    fn active_sessions_roundtrip() {
        let raw = RawAuthorizations::Authorizations {
            authorization_ttl_days: 180,
            authorizations: vec![Box::new(raw_session())],
        };
        let sessions = ActiveSessions::from_raw(&raw);
        assert_eq!(sessions.inactive_session_ttl_days, 180);
        assert_eq!(sessions.active_sessions.len(), 1);
        assert_eq!(sessions.to_raw(), raw);
    }

    #[test]
    fn sent_code_parses_type_next_and_timeout() {
        let raw = RawSentCode::SentCode {
            r#type: Box::new(RawSentCodeType::SentCodeTypeEmailCode {
                apple_signin_allowed: true,
                google_signin_allowed: false,
                email_pattern: "a***@example.com".to_owned(),
                length: 6,
                reset_available_period: Some(3600),
                reset_pending_date: None,
            }),
            phone_code_hash: "hash".to_owned(),
            next_type: Some(Box::new(RawCodeType::CodeTypeCall)),
            timeout: Some(60),
        };
        let sent = SentCode::from_raw(&raw);
        assert_eq!(sent.code_type, Some(SentCodeType::EmailCode));
        assert_eq!(sent.phone_code_hash.as_deref(), Some("hash"));
        assert_eq!(sent.next_type, Some(NextCodeType::Call));
        assert_eq!(sent.timeout, Some(60));
        assert_eq!(sent.to_raw(), Some(raw));
    }

    #[test]
    fn terms_of_service_roundtrips_with_entities() {
        let raw = RawTermsOfService::TermsOfService {
            popup: true,
            id: Box::new(RawDataJson::DataJSON {
                data: "{\"id\":1}".to_owned(),
            }),
            text: "terms".to_owned(),
            entities: Vec::new(),
            min_age_confirm: Some(18),
        };
        let terms = TermsOfService::from_raw(&raw);
        assert_eq!(terms.id, "{\"id\":1}");
        assert_eq!(terms.entities.len(), 0);
        assert_eq!(terms.to_raw(), Ok(raw));
    }

    #[test]
    fn phone_settings_write_mirrors_kurigram() {
        let settings = PhoneNumberAuthenticationSettings {
            allow_flash_call: Some(true),
            firebase_authentication_settings: Some(FirebaseAuthenticationSettings::Ios(
                FirebaseAuthenticationSettingsIos {
                    device_token: "token".to_owned(),
                    is_app_sandbox: Some(true),
                },
            )),
            authentication_tokens: Some(vec![vec![1, 2, 3]]),
            ..Default::default()
        };
        let raw = settings.to_raw();
        let RawCodeSettings::CodeSettings {
            allow_flashcall,
            allow_firebase,
            token,
            app_sandbox,
            ..
        } = &raw;
        assert!(*allow_flashcall);
        assert!(*allow_firebase);
        assert_eq!(token.as_deref(), Some("token"));
        assert_eq!(*app_sandbox, Some(true));
        let parsed = PhoneNumberAuthenticationSettings::from_raw(&raw);
        assert_eq!(parsed.to_raw(), raw);

        let android = PhoneNumberAuthenticationSettings {
            firebase_authentication_settings: Some(FirebaseAuthenticationSettings::Android(
                FirebaseAuthenticationSettingsAndroid,
            )),
            ..Default::default()
        };
        assert_eq!(
            PhoneNumberAuthenticationSettings::from_raw(&android.to_raw()).to_raw(),
            android.to_raw()
        );
    }

    #[test]
    fn phone_settings_parse_preserves_token_and_sandbox_without_firebase() {
        // codeSettings token/app_sandbox sit on flags.8, independent
        // of allow_firebase on flags.7: parsing must not drop them.
        let raw = RawCodeSettings::CodeSettings {
            allow_flashcall: false,
            current_number: false,
            allow_app_hash: false,
            allow_missed_call: false,
            allow_firebase: false,
            unknown_number: false,
            logout_tokens: None,
            token: Some("token".to_owned()),
            app_sandbox: Some(true),
        };
        let parsed = PhoneNumberAuthenticationSettings::from_raw(&raw);
        assert_eq!(parsed.to_raw(), raw);

        // A token with no app_sandbox stays absent, not Some(false).
        let raw = RawCodeSettings::CodeSettings {
            allow_flashcall: false,
            current_number: false,
            allow_app_hash: false,
            allow_missed_call: false,
            allow_firebase: true,
            unknown_number: false,
            logout_tokens: None,
            token: Some("token".to_owned()),
            app_sandbox: None,
        };
        let parsed = PhoneNumberAuthenticationSettings::from_raw(&raw);
        assert_eq!(parsed.to_raw(), raw);
    }

    #[test]
    fn sent_code_success_and_payment_keep_raw_only() {
        let raw = RawSentCode::SentCodeSuccess {
            authorization: Box::new(
                mgngram_tl::generated::types::auth::Authorization::Authorization {
                    setup_password_required: false,
                    otherwise_relogin_days: None,
                    tmp_sessions: None,
                    future_auth_token: None,
                    user: Box::new(mgngram_tl::generated::types::User::UserEmpty { id: 1 }),
                },
            ),
        };
        let sent = SentCode::from_raw(&raw);
        assert_eq!(sent.code_type, None);
        assert_eq!(sent.to_raw(), Some(raw));

        let raw = RawSentCode::SentCodePaymentRequired {
            store_product: "product".to_owned(),
            phone_code_hash: "hash".to_owned(),
            support_email_address: "support@example.com".to_owned(),
            support_email_subject: "subject".to_owned(),
            premium_days: 30,
            currency: "USD".to_owned(),
            amount: 100,
        };
        let sent = SentCode::from_raw(&raw);
        assert_eq!(sent.code_type, None);
        assert_eq!(sent.phone_code_hash.as_deref(), Some("hash"));
        assert_eq!(sent.to_raw(), Some(raw));
    }
}
