// The client, mirroring Kurigram's `pyrogram.Client` wiring: it owns the
// storage, the dispatcher and the live session, loads or prepares the
// stored session exactly like `load_session`, connects with
// `initConnection`/`invokeWithLayer`, and pumps session updates through
// per-stream gap tracking into the dispatcher, persisting update states.
//
// Catch-up slice (first of the agreed sequential PRs): container
// `users`/`chats` peer caching (Kurigram's `fetch_peers`) and the live
// `getDifference`/`getChannelDifference` fetcher over the session, with
// the injectable `DifferenceFetcher` seam kept for offline tests. A gap
// is never dispatched out of order or dropped silently: without a
// fetcher it is reported with the update held back. Reconnection with
// a declared backoff schedule and attempt limit, a session stop API,
// terminal-auth handling outside the backoff loop, and resume from
// persisted stream state land in this slice. Rank, mute and global-ban
// decision caching lands here too: a confirmed chat-member change
// invalidates the affected decisions before handler delivery, and
// restart/catch-up compensation drops every cached decision instead of
// assuming an at-most-once event arrived. Live proof is still
// blocked on direct-network permission plus account credentials, so
// nothing live is claimed from these offline tests.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

use tokio::sync::{Mutex, Notify, mpsc};

use mgngram_tl::TlFunction;
use mgngram_tl::generated::functions::{
    InitConnection, InvokeWithLayer, help, updates as updates_fn,
};
use mgngram_tl::generated::types::{
    ChannelMessagesFilter, Chat, InputChannel, Update as TlUpdate, User, auth as auth_types,
    updates as updates_types,
};

use crate::connection::proxy::Proxy;
use crate::dispatcher::{Dispatcher, HandlerId};
use crate::filters::BoundedIdSet;
use crate::handlers::{Handler, HandlerKind, chat_member_view_of};
use crate::session::auth::{AuthKey, create_auth_key};
use crate::session::{ReconnectPolicy, Session, SessionError, is_terminal_auth_error};
use crate::storage::{
    PeerRecord, SessionData, Storage, StorageError, UpdateState, ZERO_CHANNEL_ID, get_peer_id,
};
use crate::updates::{GapCheck, IncomingUpdate, StreamState, unpack};

/// How often the storage saver flushes while initialized, mirroring
/// Kurigram's `Client.STORAGE_SAVE_INTERVAL` (seconds).
pub const STORAGE_SAVE_INTERVAL_SECS: u64 = 20;

/// Client configuration, mirroring the `pyrogram.Client` constructor fields
/// this slice wires. Fields Kurigram carries for later phases (plugins,
/// parse mode, workers, caches) join with those phases.
#[derive(Clone)]
pub struct ClientConfig {
    /// Session name, as in Kurigram's first constructor argument.
    pub name: String,
    /// API id; required for new authorizations.
    pub api_id: Option<i32>,
    /// API hash; required for new authorizations. Never logged.
    pub api_hash: Option<String>,
    /// App version sent in `initConnection`.
    pub app_version: String,
    /// Device model sent in `initConnection`.
    pub device_model: String,
    /// System version sent in `initConnection`.
    pub system_version: String,
    /// Language pack sent in `initConnection` (lowercased, like Kurigram).
    pub lang_pack: String,
    /// Language code sent in `initConnection` (lowercased, like Kurigram).
    pub lang_code: String,
    /// System language code sent in `initConnection` (lowercased).
    pub system_lang_code: String,
    /// Connect to the test DCs.
    pub test_mode: bool,
    /// Proxy to connect through, when set.
    pub proxy: Option<Proxy>,
    /// Do not receive updates (Kurigram's `no_updates`).
    pub no_updates: bool,
    /// Skip updates that arrived while offline (Kurigram's default).
    pub skip_updates: bool,
    /// Declared reconnection backoff schedule and attempt limit.
    pub reconnect: ReconnectPolicy,
    /// `FloodWait` seconds at or below which invoke sleeps and retries
    /// (Kurigram's `sleep_threshold`, default 10).
    pub sleep_threshold: u64,
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // api_hash and proxy credentials are secrets: presence only,
        // never the values, in any debug output.
        f.debug_struct("ClientConfig")
            .field("name", &self.name)
            .field("api_id", &self.api_id)
            .field("api_hash", &self.api_hash.as_ref().map(|_| "<redacted>"))
            .field("app_version", &self.app_version)
            .field("device_model", &self.device_model)
            .field("system_version", &self.system_version)
            .field("lang_pack", &self.lang_pack)
            .field("lang_code", &self.lang_code)
            .field("system_lang_code", &self.system_lang_code)
            .field("test_mode", &self.test_mode)
            .field("proxy", &self.proxy.as_ref().map(|_| "<redacted>"))
            .field("no_updates", &self.no_updates)
            .field("skip_updates", &self.skip_updates)
            .field("reconnect", &self.reconnect)
            .field("sleep_threshold", &self.sleep_threshold)
            .finish()
    }
}

impl ClientConfig {
    /// A config with Kurigram's defaults for everything but the name:
    /// empty language pack, `en` language codes, production DCs, updates
    /// on, and offline updates skipped.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            api_id: None,
            api_hash: None,
            app_version: format!("MGNGRAM {}", env!("CARGO_PKG_VERSION")),
            device_model: "Rust".to_owned(),
            system_version: std::env::consts::OS.to_owned(),
            lang_pack: String::new(),
            lang_code: "en".to_owned(),
            system_lang_code: "en".to_owned(),
            test_mode: false,
            proxy: None,
            no_updates: false,
            skip_updates: true,
            reconnect: ReconnectPolicy::default(),
            sleep_threshold: 10,
        }
    }

    /// Sets the API credentials a new authorization needs.
    #[must_use]
    pub fn with_api_credentials(mut self, api_id: i32, api_hash: impl Into<String>) -> Self {
        self.api_id = Some(api_id);
        self.api_hash = Some(api_hash.into());
        self
    }
}

/// What can go wrong in the client wiring.
#[derive(Debug)]
pub enum ClientError {
    /// The storage engine failed.
    Storage(StorageError),
    /// The live session failed.
    Session(SessionError),
    /// A new authorization needs `api_id`/`api_hash` (Kurigram raises
    /// `AttributeError` with this meaning in `load_session`).
    ApiCredentialsRequired,
    /// The stored session is missing a field connecting needs; the field
    /// is named, never silently defaulted.
    CorruptSession(&'static str),
    /// Connect/initialize/disconnect called in the wrong state, mirroring
    /// Kurigram's `ConnectionError` cases.
    ConnectionState(&'static str),
    /// An updates body did not parse.
    MalformedUpdates(String),
    /// A channel difference needs the channel's access hash, which the
    /// peers cache does not hold; named, never invented.
    PeerNotCached(i64),
    /// The server answered an authorization this client cannot record
    /// (for example sign-up required where a signed-in user was expected).
    UnexpectedAuthorization(&'static str),
    /// A final authentication failure ended reconnection: the named
    /// terminal state, requiring explicit re-authorization. No further
    /// automatic attempts are made.
    ReauthRequired(String),
    /// The declared reconnect attempt limit was reached; the client is
    /// left disconnected, never half-connected.
    ReconnectExhausted {
        /// Attempts that were made, equal to the declared limit.
        attempts: u32,
    },
    /// A stop arrived during backoff; reconnection ended cleanly.
    ReconnectStopped,
    /// A rank/mute/global-ban cache key or decision does not match its
    /// scope; the mismatch is named instead of storing a decision under
    /// the wrong chat or user.
    InvalidMemberCacheKey(&'static str),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::Storage(error) => write!(f, "{error}"),
            ClientError::Session(error) => write!(f, "{error}"),
            ClientError::ApiCredentialsRequired => {
                write!(f, "the API key is required for new authorizations")
            }
            ClientError::CorruptSession(field) => {
                write!(f, "the session storage holds no valid {field}")
            }
            ClientError::ConnectionState(what) => write!(f, "{what}"),
            ClientError::MalformedUpdates(what) => write!(f, "malformed updates body: {what}"),
            ClientError::PeerNotCached(id) => {
                write!(f, "peer {id} is not in the peers cache")
            }
            ClientError::UnexpectedAuthorization(what) => {
                write!(f, "unexpected authorization: {what}")
            }
            ClientError::ReauthRequired(what) => {
                write!(f, "re-authorization required: {what}")
            }
            ClientError::ReconnectExhausted { attempts } => {
                write!(f, "reconnection failed after {attempts} attempts")
            }
            ClientError::ReconnectStopped => write!(f, "reconnection stopped"),
            ClientError::InvalidMemberCacheKey(what) => {
                write!(f, "invalid member cache key: {what}")
            }
        }
    }
}

impl std::error::Error for ClientError {}

impl From<StorageError> for ClientError {
    fn from(error: StorageError) -> Self {
        ClientError::Storage(error)
    }
}

impl From<SessionError> for ClientError {
    fn from(error: SessionError) -> Self {
        ClientError::Session(error)
    }
}

/// The outcome of feeding one updates container to the client.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UpdatesOutcome {
    /// Handler callbacks that ran for this container.
    pub handlers_ran: usize,
    /// Updates dropped as already seen on their stream.
    pub duplicates: usize,
    /// Streams that hit a gap, as `(stream id, have, got)`. The gapped
    /// update was not dispatched and the stream did not advance; fetching
    /// the difference is the catch-up slice.
    pub gaps: Vec<(i64, i32, i32)>,
    /// The server said `updatesTooLong`: a full difference is required.
    pub too_long: bool,
    /// Handler callbacks that panicked; each was caught and routed to
    /// error handlers instead of killing the client.
    pub handler_panics: usize,
    /// Peer-cache write failures from this container's `users`/`chats`,
    /// by message. Caching peers never blocks delivery: a failed write
    /// is reported here, delivery continues in order, and the missing
    /// peers are compensated on the next container or catch-up that
    /// carries them. Stream state still advances only for delivered
    /// updates, never past undelivered ones because of this failure.
    pub peer_cache_errors: Vec<String>,
    /// Difference requests still unfinished when the declared round
    /// bound was reached: recovery is incomplete, never reported as
    /// success, and the next recovery pass resumes from the confirmed
    /// cursor these requests carry.
    pub incomplete_recovery: Vec<DifferenceRequest>,
    /// Rank/mute/global-ban invalidations confirmed by chat-member
    /// changes in this container or recovery, applied before handler
    /// delivery so a handler panic or crash cannot leave a decision
    /// cached from before the change.
    pub member_cache_invalidations: Vec<MemberCacheInvalidation>,
    /// Restart/catch-up compensation ran for this outcome: every cached
    /// rank/mute/global-ban decision and the account-admin filter fact
    /// were dropped as stale before difference batches were applied.
    pub member_cache_compensated: bool,
}

/// Which protection decision a cached member entry holds. Rank and mute
/// are per chat and user; a global ban is per user across chats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberCacheScope {
    /// The member's rank/title decision in one chat.
    Rank,
    /// Whether the member is muted/restricted in one chat.
    Mute,
    /// Whether the user is globally banned.
    GlobalBan,
}

/// One cached protection decision. The value is the caller's observed
/// decision; the client never invents it from an update. Updates only
/// invalidate entries, and compensation drops them all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberCacheDecision {
    /// Observed rank/title, or `None` for an observed member with no rank.
    Rank(Option<String>),
    /// Observed mute/restriction decision.
    Muted(bool),
    /// Observed global-ban decision.
    GlobalBanned(bool),
}

impl MemberCacheDecision {
    /// The scope this decision belongs to.
    #[must_use]
    pub const fn scope(&self) -> MemberCacheScope {
        match self {
            Self::Rank(_) => MemberCacheScope::Rank,
            Self::Muted(_) => MemberCacheScope::Mute,
            Self::GlobalBanned(_) => MemberCacheScope::GlobalBan,
        }
    }
}

/// One confirmed chat-member change and the cache scopes it invalidated.
/// Fields the update does not carry stay `None`; nothing is reconstructed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberCacheInvalidation {
    /// High-level chat id whose membership changed.
    pub chat_id: i64,
    /// User whose membership changed, or `None` for a chat-wide change
    /// such as default banned rights or a full participant list.
    pub user_id: Option<i64>,
    /// User who caused the change, when the update carries one.
    pub actor_id: Option<i64>,
    /// Change date, when the update carries one.
    pub date: Option<i32>,
    /// Confirming qts, when the update carries one.
    pub qts: Option<i32>,
    /// Participant state before, when sent.
    pub old_status: Option<&'static str>,
    /// Participant state after, when sent.
    pub new_status: Option<&'static str>,
    /// Cache scopes invalidated by this change.
    pub scopes: Vec<MemberCacheScope>,
}

/// Most difference rounds one container may trigger before its remaining
/// gaps are reported as final. Declared bound: catch-up never loops
/// forever on a server that keeps answering with holes.
pub const MAX_DIFFERENCE_ROUNDS: usize = 3;

/// Most `FloodWait` sleeps one invoke performs before returning the
/// named RPC error. Declared bound: invoke never loops forever.
pub const MAX_FLOOD_WAIT_RETRIES: u32 = 3;

/// Parses `FLOOD_WAIT_<seconds>` (and the premium variant) from an RPC
/// error message; anything else is not a flood wait.
fn clamp_cursor(have: Option<i32>, got: Option<i32>) -> Option<i32> {
    match (have, got) {
        (Some(have), Some(got)) => Some(have.max(got)),
        (have, got) => got.or(have),
    }
}

fn flood_wait_seconds(message: &str) -> Option<u64> {
    message
        .strip_prefix("FLOOD_WAIT_")
        .or_else(|| message.strip_prefix("FLOOD_PREMIUM_WAIT_"))?
        .parse()
        .ok()
}

/// Parses a `303 *_MIGRATE_<dc>` RPC error into its target DC id.
fn migrate_dc(code: i32, message: &str) -> Option<i16> {
    if code != 303 {
        return None;
    }
    message.rsplit('_').next()?.parse().ok()
}

/// A difference the client needs to close a gap, mirroring the
/// `updates.getDifference` / `updates.getChannelDifference` inputs.
/// Values come from the confirmed stream state, never invented; `qts`
/// is -1 when the stream holds none, exactly Kurigram's short-message
/// difference call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifferenceRequest {
    /// Common-stream difference from the confirmed state.
    Common {
        /// Confirmed pts.
        pts: i32,
        /// Confirmed qts, or -1 when none is stored.
        qts: i32,
        /// Confirmed date.
        date: i32,
    },
    /// Channel-stream difference from the confirmed channel pts.
    Channel {
        /// Raw channel id.
        channel_id: i64,
        /// Confirmed channel pts.
        pts: i32,
    },
    /// `updatesTooLong`: a full difference is required.
    TooLong,
}

/// One batch a difference fetch produced, in delivery order.
#[derive(Debug, Clone)]
pub enum DifferenceBatch {
    /// A raw `Updates` container body, processed through the same gap
    /// tracking as a live container.
    Container(Vec<u8>),
    /// A difference answer: the server's confirmed stream state plus the
    /// updates it carries. The state is persisted before the updates
    /// dispatch (the same at-most-once order as live containers), and
    /// the updates are not gap-checked again: the difference itself is
    /// the server's answer for exactly the confirmed position, as
    /// Kurigram's `recover_gaps` enqueues them. Fields the answer does
    /// not carry stay `None` and keep the stored values.
    Advance {
        /// Confirmed state after this batch (stream id plus fields).
        state: UpdateState,
        /// Updates to dispatch, in server order.
        updates: Vec<TlUpdate>,
        /// Container users for the peers cache.
        users: Vec<User>,
        /// Container chats for the peers cache.
        chats: Vec<Chat>,
    },
    /// The fetch hit its declared slice bound with more to come: the
    /// client re-requests from this confirmed position in its next
    /// bounded round instead of treating recovery as complete.
    Continue {
        /// The next difference request, from the confirmed cursor.
        request: DifferenceRequest,
    },
    /// Terminal stream deletion (a channel the account can no longer
    /// read), applied after the batches before it so their delivery is
    /// preserved and cannot recreate the deleted stream.
    DeleteStream {
        /// Stream id to delete, in memory and in storage.
        id: i64,
    },
}

/// Fetches difference batches for a gap. The client processes them in
/// order before retrying the held update. The live implementation over
/// `getDifference`/`getChannelDifference` is installed on connect;
/// tests inject recorded batches through this seam.
pub trait DifferenceFetcher: Send + Sync {
    /// Fetches the batches that close `request`'s gap.
    ///
    /// # Errors
    /// Returns the fetch failure; the gap stays reported, not hidden.
    fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_>;
}

/// The boxed future a [`DifferenceFetcher`] returns.
pub type FetchFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Vec<DifferenceBatch>, ClientError>> + Send + 'a>,
>;

/// Most difference slices one fetch follows before returning what it has
/// and letting the client's bounded rounds re-request from the advanced
/// state. Declared bound: catch-up never loops forever.
pub const MAX_DIFFERENCE_SLICES: usize = 100;

/// Work waiting on a difference fetch: a whole container (seq gap), one
/// held update (pts/qts gap), or a fetched batch.
/// Outcome of one pending item, plus what a fetch could unblock.
type PendingOutcome = (UpdatesOutcome, Vec<Pending>, Vec<DifferenceRequest>);

enum Pending {
    Body(Vec<u8>),
    Update(IncomingUpdate),
    Batch(DifferenceBatch),
}

/// Connection phase, mirroring Kurigram's `is_connected`/`is_initialized`
/// pair as one state machine so impossible combinations cannot exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Initialized,
    Reconnecting,
    ReauthRequired,
}

/// The client's named connection state. A failed reconnect attempt
/// leaves the client in one of these named states, never
/// half-connected; a final authentication failure ends in
/// [`ConnectionState::ReauthRequired`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// No live session.
    Disconnected,
    /// First connect in progress.
    Connecting,
    /// Connected, not initialized.
    Connected,
    /// Connected and initialized.
    Initialized,
    /// A reconnect backoff loop is running.
    Reconnecting,
    /// Terminal: explicit re-authorization is required.
    ReauthRequired,
}

/// The outcome of a successful reconnection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconnectOutcome {
    /// Attempts used, within the declared limit.
    pub attempts: u32,
    /// Catch-up outcome from resuming the persisted stream state;
    /// missed updates recovered here are delivered before newer ones
    /// on the same stream, and confirmed events are not redelivered.
    pub recovered: UpdatesOutcome,
}

#[derive(Default)]
struct Flags {
    phase: Phase,
    storage_open: bool,
    /// Bumped by every connect/reconnect claim and by the session
    /// stop API, so a completion that belongs to a stopped or
    /// superseded operation can never install resources or commit
    /// a connected phase.
    generation: u64,
    /// The client was initialized and its saver is running; a
    /// successful reconnect restores `Initialized`, not `Connected`.
    initialized: bool,
    /// Generation whose installed session's transport terminated
    /// while its connect or reconnect attempt was still in flight,
    /// before the phase commit. Recorded by the updates pump under
    /// this same lock and checked by the commit under it, so a dead
    /// transport is never committed as connected and never
    /// discarded either.
    transport_dead_generation: Option<u64>,
}

/// Clears the reconnect-loop ownership on drop, including when the
/// reconnect future is cancelled, so one loop per client never
/// wedges the client shut.
struct ReconnectGuard<S: Storage> {
    inner: Arc<Inner<S>>,
    generation: u64,
}

impl<S: Storage> Drop for ReconnectGuard<S> {
    fn drop(&mut self) {
        let mut owner = self
            .inner
            .reconnect_owner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *owner == Some(self.generation) {
            *owner = None;
        }
    }
}

/// One cached decision and the qts position it was observed at, when
/// the caller knows it. An entry observed before a confirmed
/// chat-member change is never served after that change.
struct MemberCacheEntry {
    decision: MemberCacheDecision,
    observed_qts: Option<i32>,
}

/// Rank/mute/global-ban decision cache with confirmed-change guards.
///
/// Invalidation is tied to chat-member changes themselves, applied
/// after stream state is persisted and before handler delivery, so the
/// at-most-once crash window cannot leave a stale decision behind.
/// Compensation (restart and catch-up) drops every entry and the
/// account-admin filter fact: an event whose delivery was lost is
/// treated as stale state, never as proof nothing changed. Applying
/// compensation again with nothing refreshed in between removes
/// nothing further, and a redelivered event cannot remove a decision
/// observed at or after its qts.
/// Declared bound on cached rank/mute/global-ban decisions: at
/// capacity the oldest-inserted decision is evicted and reads as
/// unknown (refresh from the server), never as a stale positive.
pub const MEMBER_CACHE_CAPACITY: usize = 8192;
/// Declared bound on per-(chat, user) participant-qts guards. At
/// capacity the guards reset behind a conservative qts floor (see
/// [`MemberCache::note_participant_qts`]) instead of evicting one
/// guard silently and reopening a stale-decision window.
pub const PARTICIPANT_QTS_CAPACITY: usize = 8192;
/// Declared bound on per-chat legacy participant-version guards,
/// reset behind a conservative version floor at capacity.
pub const LEGACY_VERSION_CAPACITY: usize = 1024;

#[derive(Default)]
struct MemberCache {
    entries: HashMap<(MemberCacheScope, Option<i64>, i64), MemberCacheEntry>,
    entries_order: VecDeque<(MemberCacheScope, Option<i64>, i64)>,
    /// Highest participant-update qts applied per (chat, user).
    last_participant_qts: HashMap<(i64, i64), i32>,
    /// Highest participant qts per user across chats, so a global-ban
    /// guard check is O(1) instead of scanning every guard.
    participant_qts_by_user: HashMap<i64, i32>,
    /// Conservative floor left by a capacity reset: every guard at or
    /// below it is treated as known, so a decision observed before
    /// the reset is refused for any member, not just evicted ones.
    participant_qts_floor: Option<i32>,
    /// Highest legacy participant-list version applied per chat.
    last_legacy_version: HashMap<i64, i32>,
    /// Conservative floor left by a legacy capacity reset.
    legacy_version_floor: Option<i32>,
}

impl MemberCache {
    /// Drops every cached decision and the account-admin filter fact.
    /// Returns how many decisions were removed; a second application
    /// with nothing refreshed in between removes zero.
    fn compensate(&mut self, dispatcher: &mut Dispatcher) -> usize {
        let removed = self.entries.len();
        self.entries.clear();
        self.entries_order.clear();
        dispatcher.context.admin_chat_ids.clear();
        removed
    }

    /// Highest confirmed participant qts for a user, across chats for
    /// a global-ban decision or in one chat for rank/mute. O(1): the
    /// per-user index replaces the old full scan, and the capacity
    /// floor keeps an evicted guard from reading as unknown.
    fn known_qts(
        &self,
        scope: MemberCacheScope,
        chat_id: Option<i64>,
        user_id: i64,
    ) -> Option<i32> {
        let known = match scope {
            MemberCacheScope::GlobalBan => self.participant_qts_by_user.get(&user_id).copied(),
            MemberCacheScope::Rank | MemberCacheScope::Mute => {
                chat_id.and_then(|chat| self.last_participant_qts.get(&(chat, user_id)).copied())
            }
        };
        match (known, self.participant_qts_floor) {
            (Some(known), Some(floor)) => Some(known.max(floor)),
            (known, floor) => known.or(floor),
        }
    }

    /// Stores one decision, evicting the oldest-inserted decision at
    /// [`MEMBER_CACHE_CAPACITY`]. An evicted decision reads as
    /// unknown, so protection refreshes instead of serving stale.
    fn insert_entry(&mut self, key: (MemberCacheScope, Option<i64>, i64), entry: MemberCacheEntry) {
        if self.entries.insert(key, entry).is_none() {
            self.entries_order.push_back(key);
        }
        while self.entries.len() > MEMBER_CACHE_CAPACITY {
            let Some(oldest) = self.entries_order.pop_front() else {
                break;
            };
            self.entries.remove(&oldest);
        }
        if self.entries_order.len() > MEMBER_CACHE_CAPACITY * 2 {
            self.entries_order
                .retain(|queued| self.entries.contains_key(queued));
        }
    }

    /// Records a confirmed participant change at `qts`. At
    /// [`PARTICIPANT_QTS_CAPACITY`] distinct (chat, user) guards the
    /// map resets: every cached decision drops (compensation, never
    /// a stale serve) and a floor at the highest qts seen keeps
    /// pre-reset observations refused for every member.
    fn note_participant_qts(&mut self, chat_id: i64, user_id: i64, qts: i32) {
        if !self.last_participant_qts.contains_key(&(chat_id, user_id))
            && self.last_participant_qts.len() >= PARTICIPANT_QTS_CAPACITY
        {
            let floor = self
                .last_participant_qts
                .values()
                .copied()
                .chain(self.participant_qts_floor)
                .max();
            self.participant_qts_floor = floor;
            self.last_participant_qts.clear();
            self.participant_qts_by_user.clear();
            self.entries.clear();
            self.entries_order.clear();
        }
        let last = self
            .last_participant_qts
            .entry((chat_id, user_id))
            .or_insert(qts);
        *last = (*last).max(qts);
        let by_user = self.participant_qts_by_user.entry(user_id).or_insert(qts);
        *by_user = (*by_user).max(qts);
    }

    /// Highest legacy version applied for a chat, with the capacity
    /// floor applied so an evicted guard cannot let an older list
    /// flip the account-admin fact back.
    fn legacy_version(&self, chat_id: i64) -> Option<i32> {
        match (
            self.last_legacy_version.get(&chat_id).copied(),
            self.legacy_version_floor,
        ) {
            (Some(known), Some(floor)) => Some(known.max(floor)),
            (known, floor) => known.or(floor),
        }
    }

    /// Records a legacy participant version, resetting behind a
    /// conservative floor at [`LEGACY_VERSION_CAPACITY`] chats.
    /// Legacy versions are per-chat counters, so the floor can sit
    /// above a quiet chat's genuine next version and its demotion
    /// would be ignored; the reset therefore also clears every
    /// account-admin fact (compensation), so no stale positive
    /// survives behind the floor. Facts re-prove from fresh lists.
    fn note_legacy_version(&mut self, dispatcher: &mut Dispatcher, chat_id: i64, version: i32) {
        if !self.last_legacy_version.contains_key(&chat_id)
            && self.last_legacy_version.len() >= LEGACY_VERSION_CAPACITY
        {
            self.legacy_version_floor = self
                .last_legacy_version
                .values()
                .copied()
                .chain(self.legacy_version_floor)
                .max();
            self.last_legacy_version.clear();
            dispatcher.context.admin_chat_ids.clear();
        }
        let last = self.last_legacy_version.entry(chat_id).or_insert(version);
        *last = (*last).max(version);
    }
}

/// Validates a member-cache key against its scope: rank and mute need
/// a chat, a global ban must not carry one, and ids must be real peers.
fn validate_member_cache_key(
    scope: MemberCacheScope,
    chat_id: Option<i64>,
    user_id: i64,
) -> Result<(), ClientError> {
    if user_id <= 0 {
        return Err(ClientError::InvalidMemberCacheKey(
            "user_id must be a positive user id",
        ));
    }
    match scope {
        MemberCacheScope::Rank | MemberCacheScope::Mute => match chat_id {
            Some(chat) if chat < 0 => Ok(()),
            _ => Err(ClientError::InvalidMemberCacheKey(
                "rank and mute decisions need a chat_id",
            )),
        },
        MemberCacheScope::GlobalBan => {
            if chat_id.is_none() {
                Ok(())
            } else {
                Err(ClientError::InvalidMemberCacheKey(
                    "a global-ban decision carries no chat_id",
                ))
            }
        }
    }
}

struct Inner<S: Storage> {
    config: ClientConfig,
    storage: Mutex<S>,
    dispatcher: Mutex<Dispatcher>,
    session: Mutex<Option<Session>>,
    streams: Mutex<HashMap<i64, StreamState>>,
    flags: Mutex<Flags>,
    saver: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    pump: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    ping: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    reconnect_task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Generation of the one reconnect loop allowed per client.
    reconnect_owner: std::sync::Mutex<Option<u64>>,
    /// Set by stop/disconnect so a backoff loop ends cleanly instead
    /// of attempting again; cleared on a fresh connect.
    stopping: Mutex<bool>,
    stop_notify: Notify,
    difference_fetcher: Mutex<Option<Arc<dyn DifferenceFetcher>>>,
    /// Rank/mute/global-ban decisions plus the confirmed-change guards
    /// that keep a redelivered or out-of-order event from flipping a
    /// newer cached state back to an older one.
    member_cache: Mutex<MemberCache>,
    /// Last difference Advance cursor applied per stream, so a
    /// redelivered difference batch is idempotent: no handler
    /// redelivery, no peer-fact flip back, no cache flip back.
    advance_states: Mutex<HashMap<i64, UpdateState>>,
    /// Difference requests still unfinished, owned by the client
    /// itself: an outcome carrying them can be dropped by its caller
    /// (start, the pump, a reconnect spawn), and a cursorless
    /// channel request has no stored state a later scan could find,
    /// so the leftover lives here until a resume pass completes it
    /// or a `skip_updates` reset discards it (issue #26).
    incomplete_recovery: Mutex<Vec<DifferenceRequest>>,
    /// Serializes cursor selection, difference fetching and batch
    /// application across the updates pump, startup recovery and any
    /// concurrent `recover_gaps` call, so two recoveries can never
    /// fetch from the same confirmed cursor and deliver the same
    /// updates twice or move a cursor backwards. Kurigram gets the
    /// same guarantee from its single dispatcher queue.
    updates_gate: Mutex<()>,
}

/// A Telegram client: storage, dispatcher and live session wired together,
/// mirroring `pyrogram.Client`. Cloning shares the same client, like
/// passing the Python object around.
pub struct Client<S: Storage> {
    inner: Arc<Inner<S>>,
}

impl<S: Storage> Clone for Client<S> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

/// The high-level stream id of an incoming update: 0 for the common
/// stream, the offset channel id for channel streams, exactly the key
/// Kurigram stores update states under.
fn stream_id(channel_id: i64) -> i64 {
    if channel_id == 0 {
        0
    } else {
        ZERO_CHANNEL_ID.saturating_sub(channel_id)
    }
}

impl<S: Storage + Send + 'static> Client<S> {
    /// Creates a client over the given storage engine. Nothing connects
    /// until [`Client::connect`] (or [`Client::start`]) is called.
    #[must_use]
    pub fn new(config: ClientConfig, storage: S) -> Self {
        let mut config = config;
        // Kurigram lowercases the language fields in the constructor.
        config.lang_pack = config.lang_pack.to_lowercase();
        config.lang_code = config.lang_code.to_lowercase();
        config.system_lang_code = config.system_lang_code.to_lowercase();
        Self {
            inner: Arc::new(Inner {
                config,
                storage: Mutex::new(storage),
                dispatcher: Mutex::new(Dispatcher::new()),
                session: Mutex::new(None),
                streams: Mutex::new(HashMap::new()),
                flags: Mutex::new(Flags::default()),
                saver: std::sync::Mutex::new(None),
                pump: std::sync::Mutex::new(None),
                ping: std::sync::Mutex::new(None),
                reconnect_task: std::sync::Mutex::new(None),
                reconnect_owner: std::sync::Mutex::new(None),
                stopping: Mutex::new(false),
                stop_notify: Notify::new(),
                difference_fetcher: Mutex::new(None),
                member_cache: Mutex::new(MemberCache::default()),
                advance_states: Mutex::new(HashMap::new()),
                incomplete_recovery: Mutex::new(Vec::new()),
                updates_gate: Mutex::new(()),
            }),
        }
    }

    /// The client configuration.
    #[must_use]
    pub fn config(&self) -> &ClientConfig {
        &self.inner.config
    }

    /// Whether the client is connected, Kurigram's `is_connected`.
    /// The named connection state.
    pub async fn connection_state(&self) -> ConnectionState {
        match self.inner.flags.lock().await.phase {
            Phase::Disconnected => ConnectionState::Disconnected,
            Phase::Connecting => ConnectionState::Connecting,
            Phase::Connected => ConnectionState::Connected,
            Phase::Initialized => ConnectionState::Initialized,
            Phase::Reconnecting => ConnectionState::Reconnecting,
            Phase::ReauthRequired => ConnectionState::ReauthRequired,
        }
    }

    pub async fn is_connected(&self) -> bool {
        matches!(
            self.inner.flags.lock().await.phase,
            Phase::Connected | Phase::Initialized
        )
    }

    /// Whether the client is initialized, Kurigram's `is_initialized`.
    pub async fn is_initialized(&self) -> bool {
        self.inner.flags.lock().await.phase == Phase::Initialized
    }

    /// Adds a handler to a group (Kurigram's `add_handler`, default
    /// group 0). Returns the handler's stable id, for later removal.
    pub async fn add_handler(&self, handler: Handler, group: i32) -> HandlerId {
        self.inner
            .dispatcher
            .lock()
            .await
            .add_handler(handler, group)
    }

    /// Removes the handler with `id` from `group` (Kurigram's
    /// `remove_handler`). Returns false when there is no such handler.
    pub async fn remove_handler(&self, group: i32, id: HandlerId) -> bool {
        self.inner.dispatcher.lock().await.remove_handler(group, id)
    }

    /// Opens the storage and prepares the stored session, mirroring
    /// Kurigram's `load_session` up to auth-key creation: a session with
    /// any of test mode, auth key, user id or is-bot missing is new, needs
    /// the API credentials, and is reset to DC 2 with the production or
    /// test address; a stored session keeps its fields, adopting the
    /// configured `api_id` only when it holds none. The auth key itself is
    /// created in [`Client::connect`], the first step that needs the
    /// network. Returns the stored session fields.
    ///
    /// # Errors
    /// [`ClientError::ApiCredentialsRequired`] for a new session without
    /// API credentials, or the storage error.
    pub async fn load_session(&self) -> Result<SessionData, ClientError> {
        self.load_session_owned(None).await
    }

    async fn load_session_owned(
        &self,
        generation: Option<u64>,
    ) -> Result<SessionData, ClientError> {
        let mut storage = self.inner.storage.lock().await;
        let mut flags = self.inner.flags.lock().await;
        if let Some(generation) = generation
            && flags.generation != generation
        {
            // A stopped operation must not reopen storage the stop
            // already saved and closed.
            return Err(ClientError::ConnectionState(
                "Client stopped during connect",
            ));
        }
        if !flags.storage_open {
            storage.open()?;
            flags.storage_open = true;
        }
        drop(flags);
        let mut data = storage.session()?;
        let session_empty = data.test_mode.is_none()
            || data.auth_key.is_none()
            || data.user_id.is_none()
            || data.is_bot.is_none();
        if session_empty {
            let (Some(api_id), Some(_)) = (self.inner.config.api_id, &self.inner.config.api_hash)
            else {
                return Err(ClientError::ApiCredentialsRequired);
            };
            // Exactly Kurigram's fresh-session reset. IPv6 addressing
            // joins with the transport slice that supports it.
            data = SessionData {
                dc_id: Some(2),
                api_id: Some(api_id),
                server_address: Some(
                    if self.inner.config.test_mode {
                        "149.154.167.40"
                    } else {
                        "149.154.167.51"
                    }
                    .to_owned(),
                ),
                port: Some(if self.inner.config.test_mode { 80 } else { 443 }),
                test_mode: Some(self.inner.config.test_mode),
                auth_key: data.auth_key,
                date: Some(0),
                user_id: None,
                is_bot: None,
            };
            storage.set_session(&data)?;
        } else if data.api_id.is_none() {
            // Migration from storage v2 to v3 in Kurigram; here the
            // configured api_id is adopted, and without one the session
            // cannot run initConnection, so it is named, not guessed.
            match self.inner.config.api_id {
                Some(api_id) => {
                    data.api_id = Some(api_id);
                    storage.set_session(&data)?;
                }
                None => return Err(ClientError::ApiCredentialsRequired),
            }
        }
        // The dispatcher filters need the account identity; it comes from
        // the stored session, never invented. The stored session carries
        // username column; it is restored from the peers cache
        // record_authorization writes for the account itself.
        let mut dispatcher = self.inner.dispatcher.lock().await;
        dispatcher.context.me_id = data.user_id;
        // me_username survives restart through the peers cache:
        // record_authorization caches the account itself there, so a
        // stored session restores it instead of breaking
        // `/cmd@BotUsername` filters until the next authorization
        // (issue #26 item 11). Absent cache stays absent, never guessed.
        if let Some(user_id) = data.user_id
            && let Ok(Some(peer)) = storage.get_peer_by_id(user_id)
            && let Some(username) = peer.usernames.into_iter().next()
        {
            dispatcher.context.me_username = Some(username);
        }
        // Restart compensation: loading a session is a restart (and
        // every reconnect attempt loads again), so cached protection
        // decisions and the account-admin fact from before it are
        // stale. A chat-member event confirmed before a crash may
        // never have reached a handler; nothing cached predating this
        // load is assumed current.
        self.inner
            .member_cache
            .lock()
            .await
            .compensate(&mut dispatcher);
        Ok(data)
    }

    /// Connects to Telegram, mirroring Kurigram's `connect`: loads the
    /// session, creates and persists a fresh auth key when the stored
    /// session has none, opens the live session, runs
    /// `invokeWithLayer(initConnection(help.getConfig))`, starts the ping
    /// worker and the updates pump, and returns whether the stored
    /// session is already authorized.
    ///
    /// # Panics
    /// Panics if the operating system random source fails while creating
    /// the session id.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when already connected, a named
    /// [`ClientError::CorruptSession`] field, or the session/storage
    /// error. On failure the client stays disconnected.
    pub async fn connect(&self) -> Result<bool, ClientError> {
        let generation = {
            let mut flags = self.inner.flags.lock().await;
            if flags.phase == Phase::ReauthRequired {
                return Err(ClientError::ReauthRequired(
                    "explicit re-authorization is required".to_owned(),
                ));
            }
            if flags.phase != Phase::Disconnected {
                return Err(ClientError::ConnectionState("Client is already connected"));
            }
            flags.phase = Phase::Connecting;
            flags.generation += 1;
            flags.transport_dead_generation = None;
            flags.generation
        };
        *self.inner.stopping.lock().await = false;
        // An in-flight connect is cancellable by stop_session
        // (issue #26 item 12): the stop notification is armed before
        // the attempt starts, so a stop during auth-key creation or
        // initConnection ends it instead of waiting it out.
        let stopped = self.inner.stop_notify.notified();
        tokio::pin!(stopped);
        stopped.as_mut().enable();
        let result = tokio::select! {
            biased;
            () = &mut stopped => Err(ClientError::ConnectionState(
                "Client stopped during connect",
            )),
            result = self.connect_inner(generation, true) => result,
        };
        // DC migration (issue #26 item 12): a 303 *_MIGRATE_<dc>
        // during connect moves the stored session to that DC with a
        // fresh auth key and retries once, Kurigram's login path.
        let result = match result {
            Err(ClientError::Session(SessionError::Rpc { code, message }))
                if migrate_dc(code, &message).is_some() =>
            {
                let dc = migrate_dc(code, &message).expect("checked above");
                match self.migrate_stored_dc(dc).await {
                    Ok(()) => self.connect_inner(generation, true).await,
                    Err(error) => Err(error),
                }
            }
            result => result,
        };
        let transport_dead = {
            let mut flags = self.inner.flags.lock().await;
            if flags.generation != generation {
                // A stop landed while connecting and already cleaned
                // up; this completion must not resurrect the
                // connection.
                return Err(ClientError::ConnectionState(
                    "Client stopped during connect",
                ));
            }
            // The pump records a transport termination against this
            // generation under the same lock, so the check and the
            // phase commit are atomic against it: either the death
            // is recorded first and the commit refuses, or the
            // commit lands first and the pump then observes
            // `Connected` and schedules reconnection.
            let transport_dead = flags.transport_dead_generation == Some(generation);
            if transport_dead {
                flags.transport_dead_generation = None;
            }
            flags.phase = if result.is_ok() && !transport_dead {
                Phase::Connected
            } else {
                Phase::Disconnected
            };
            transport_dead
        };
        if transport_dead {
            self.cleanup_failed_attempt(generation).await;
            if result.is_ok() {
                return Err(ClientError::Session(SessionError::Io(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "transport closed during connect",
                ))));
            }
        }
        result
    }

    /// Moves the stored session to `dc` after a 303 migrate: new
    /// address from the known DC table, auth key dropped so the retry
    /// creates one on the target DC. Unknown DC is named, not guessed.
    async fn migrate_stored_dc(&self, dc: i16) -> Result<(), ClientError> {
        let address = match (self.inner.config.test_mode, dc) {
            (false, 1) => "149.154.175.53",
            (false, 2) => "149.154.167.51",
            (false, 3) => "149.154.175.100",
            (false, 4) => "149.154.167.91",
            (false, 5) => "91.108.56.130",
            (true, 1) => "149.154.175.10",
            (true, 2) => "149.154.167.40",
            (true, 3) => "149.154.175.117",
            _ => return Err(ClientError::CorruptSession("dc_id")),
        };
        let mut storage = self.inner.storage.lock().await;
        let mut data = storage.session()?;
        data.dc_id = Some(i32::from(dc));
        data.server_address = Some(address.to_owned());
        data.port = Some(if self.inner.config.test_mode { 80 } else { 443 });
        data.auth_key = None;
        storage.set_session(&data)?;
        Ok(())
    }

    async fn connect_inner(
        &self,
        generation: u64,
        dispatch_connect: bool,
    ) -> Result<bool, ClientError> {
        let data = self.load_session_owned(Some(generation)).await?;
        let dc_id = data.dc_id.ok_or(ClientError::CorruptSession("dc_id"))?;
        let dc_id = i16::try_from(dc_id).map_err(|_| ClientError::CorruptSession("dc_id"))?;
        let address = data
            .server_address
            .clone()
            .ok_or(ClientError::CorruptSession("server_address"))?;
        let port = data.port.ok_or(ClientError::CorruptSession("port"))?;
        let port = u16::try_from(port).map_err(|_| ClientError::CorruptSession("port"))?;
        let api_id = data.api_id.ok_or(ClientError::CorruptSession("api_id"))?;

        let auth = if let Some(bytes) = &data.auth_key {
            let key: [u8; 256] = bytes
                .as_slice()
                .try_into()
                .map_err(|_| ClientError::CorruptSession("auth_key"))?;
            AuthKey {
                key,
                // A stored session carries no salt or time offset; the
                // server corrects the salt through bad_server_salt
                // recovery, exactly the path Session::invoke retries,
                // and the session bootstraps the time offset from the
                // first authenticated server message before enforcing
                // the receive window.
                server_salt: 0,
                time_offset: None,
            }
        } else {
            let auth = create_auth_key((&address, port), dc_id, self.inner.config.proxy.as_ref())
                .await
                .map_err(SessionError::Io)?;
            if self.inner.flags.lock().await.generation != generation {
                return Err(ClientError::ConnectionState(
                    "Client stopped during connect",
                ));
            }
            let mut stored = data.clone();
            stored.auth_key = Some(auth.key.to_vec());
            self.inner.storage.lock().await.set_session(&stored)?;
            auth
        };

        let (session, updates_rx) = Session::connect_with_auth_key(
            (&address, port),
            dc_id,
            self.inner.config.proxy.as_ref(),
            auth,
        )
        .await?;

        // initConnection, as Kurigram's Session.start sends it before the
        // session counts as started.
        let init = InvokeWithLayer {
            layer: i32::try_from(crate::LAYER).expect("layer fits i32"),
            query: InitConnection {
                api_id,
                device_model: self.inner.config.device_model.clone(),
                system_version: self.inner.config.system_version.clone(),
                app_version: self.inner.config.app_version.clone(),
                system_lang_code: self.inner.config.system_lang_code.clone(),
                lang_pack: self.inner.config.lang_pack.clone(),
                lang_code: self.inner.config.lang_code.clone(),
                proxy: None,
                params: None,
                query: help::GetConfig {},
            },
        };
        if let Err(error) = session.invoke(&init).await {
            // End the receive task instead of leaking one transport
            // per failed attempt.
            session.stop().await;
            return Err(ClientError::Session(error));
        }
        self.install_session(generation, session, updates_rx)
            .await?;
        if dispatch_connect {
            self.inner
                .dispatcher
                .lock()
                .await
                .dispatch_lifecycle(HandlerKind::Connect);
        }
        Ok(data.user_id.is_some())
    }

    /// Installs a connected session, its ping worker and the updates
    /// pump, only while `generation` still owns the client.
    async fn install_session(
        &self,
        generation: u64,
        session: Session,
        updates_rx: mpsc::Receiver<Vec<u8>>,
    ) -> Result<(), ClientError> {
        // Install resources only while this operation still owns the
        // client, holding the flags lock so a concurrent stop either
        // lands first (and this completion is rejected) or after
        // (and takes the installed resources down).
        let old_session = {
            let flags = self.inner.flags.lock().await;
            if flags.generation != generation {
                drop(flags);
                session.stop().await;
                return Err(ClientError::ConnectionState(
                    "Client stopped during connect",
                ));
            }
            // The ping worker is owned by the client so the session
            // stop API ends it cleanly instead of leaving it running.
            let ping_session = session.clone();
            let ping = tokio::spawn(async move {
                let mut health = PingHealth::default();
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    if health.observe(&ping_session.ping().await) {
                        // Zombie transport: ending the session closes
                        // the updates channel, so the pump runs
                        // Disconnect and schedules reconnection
                        // instead of waiting forever (issue #26).
                        ping_session.stop().await;
                        break;
                    }
                }
            });
            if let Some(old) = self
                .inner
                .ping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .replace(ping)
            {
                old.abort();
            }
            let old_session = self.inner.session.lock().await.replace(session);
            {
                // The live difference fetcher, unless the caller
                // installed their own seam before connecting.
                let mut fetcher = self.inner.difference_fetcher.lock().await;
                if fetcher.is_none() {
                    *fetcher = Some(Arc::new(LiveDifferenceFetcher {
                        inner: Arc::downgrade(&self.inner),
                    }));
                }
            }
            self.spawn_updates_pump(generation, updates_rx);
            old_session
        };
        if let Some(old) = old_session {
            old.stop().await;
        }
        Ok(())
    }

    /// Initializes a connected client, mirroring Kurigram's `initialize`:
    /// starts the storage saver. The updates pump already runs from
    /// [`Client::connect`]; the watchdog joins with catch-up.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when disconnected or already
    /// initialized.
    pub async fn initialize(&self) -> Result<(), ClientError> {
        // The phase commit and the saver installation are one
        // critical section under the flags lock, the same lock
        // `stop_session` takes before it reads the saver slot:
        // either the stop lands first and initialize is rejected, or
        // the stop sees the installed saver and ends it. The saver
        // can never be installed into a stopped client.
        let mut flags = self.inner.flags.lock().await;
        match flags.phase {
            Phase::Disconnected
            | Phase::Connecting
            | Phase::Reconnecting
            | Phase::ReauthRequired => {
                return Err(ClientError::ConnectionState(
                    "Can't initialize a disconnected client",
                ));
            }
            Phase::Initialized => {
                return Err(ClientError::ConnectionState(
                    "Client is already initialized",
                ));
            }
            Phase::Connected => {
                flags.phase = Phase::Initialized;
                flags.initialized = true;
            }
        }
        let client = self.clone();
        let saver = tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(STORAGE_SAVE_INTERVAL_SECS))
                    .await;
                // A failed save retries next interval; it must not end
                // the saver, exactly Kurigram's _storage_saver guard.
                let _ = client.inner.storage.lock().await.save();
            }
        });
        if let Some(old) = self
            .inner
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(saver)
        {
            old.abort();
        }
        drop(flags);
        Ok(())
    }

    /// Connects and initializes, mirroring the authorized path of
    /// Kurigram's `start`: when the stored session is authorized, the
    /// updates state is seeded from `updates.getState` if none is stored,
    /// then the client initializes and Start handlers run. Authorizing a
    /// new session (bot token, phone, QR) is the caller's explicit step
    /// through the session login methods plus
    /// [`Client::record_authorization`]; this client never prompts.
    ///
    /// # Errors
    /// The connect/initialize error, or
    /// [`ClientError::ConnectionState`] when the session still needs
    /// authorization (the client is left connected for that step).
    pub async fn start(&self) -> Result<(), ClientError> {
        // The updates gate spans connect, the getState snapshot and
        // the cursor reset: the pump starts inside connect, and a
        // container it delivered while getState was in flight must
        // not be rolled back by the older snapshot (issue #26).
        let gate = self.inner.updates_gate.lock().await;
        let authorized = self.connect().await?;
        if !authorized {
            return Err(ClientError::ConnectionState(
                "Client session needs authorization before start",
            ));
        }
        let state = self.invoke(&updates_fn::GetState {}).await?;
        let updates_types::State::State {
            pts,
            qts,
            date,
            seq,
            ..
        } = state;
        {
            // Same lock order as the updates pump (streams, then
            // storage): a container landing while getState was in
            // flight is either fully before or fully after seeding.
            let mut streams = self.inner.streams.lock().await;
            let mut storage = self.inner.storage.lock().await;
            if self.inner.config.skip_updates {
                skip_offline_cursor(&mut *storage, &mut streams, pts, qts, date, seq)?;
            } else {
                seed_common_cursor(&mut *storage, &mut streams, pts, qts, date, seq)?;
            }
            storage.save()?;
        }
        if self.inner.config.skip_updates {
            self.inner.advance_states.lock().await.clear();
            // Skipping offline updates discards any unfinished
            // recovery from before the reset with it.
            self.inner.incomplete_recovery.lock().await.clear();
        }
        drop(gate);
        self.initialize().await?;
        self.inner
            .dispatcher
            .lock()
            .await
            .dispatch_lifecycle(HandlerKind::Start);
        if !self.inner.config.skip_updates && !self.inner.config.no_updates {
            // Kurigram's dispatcher start recovers gaps after the start
            // handler, when offline updates are not skipped. The
            // outcome is consumed, not dropped: unfinished requests
            // resume here and stay client-owned if they still fail.
            let outcome = self.recover_gaps(None).await?;
            self.resume_incomplete_recovery(outcome).await?;
        }
        Ok(())
    }

    /// Records a completed authorization in the stored session: the user
    /// id and bot flag from the server's answer, and the dispatcher
    /// identity. Nothing is taken from anywhere else.
    ///
    /// # Errors
    /// [`ClientError::UnexpectedAuthorization`] when the answer carries no
    /// signed-in user, or the storage error.
    pub async fn record_authorization(
        &self,
        authorization: &auth_types::Authorization,
    ) -> Result<i64, ClientError> {
        let auth_types::Authorization::Authorization { user, .. } = authorization else {
            return Err(ClientError::UnexpectedAuthorization(
                "sign-up required, no signed-in user",
            ));
        };
        let (user_id, is_bot, username) = match &**user {
            mgngram_tl::generated::types::User::User {
                id, bot, username, ..
            } => (*id, *bot, username.clone()),
            mgngram_tl::generated::types::User::UserEmpty { .. } => {
                return Err(ClientError::UnexpectedAuthorization("empty user"));
            }
        };
        {
            let mut storage = self.inner.storage.lock().await;
            let mut data = storage.session()?;
            data.user_id = Some(user_id);
            data.is_bot = Some(is_bot);
            storage.set_session(&data)?;
            // Cache the account itself so load_session can restore
            // me_username after restart (issue #26 item 11).
            storage.update_peers(&[PeerRecord {
                id: user_id,
                access_hash: 0,
                peer_type: if is_bot { "bot" } else { "user" }.to_owned(),
                phone_number: None,
                usernames: username.iter().map(|name| name.to_lowercase()).collect(),
            }])?;
            storage.save()?;
        }
        {
            // A successful explicit re-authorization is the exit
            // from the terminal state.
            let mut flags = self.inner.flags.lock().await;
            if flags.phase == Phase::ReauthRequired {
                flags.phase = Phase::Disconnected;
            }
        }
        let mut dispatcher = self.inner.dispatcher.lock().await;
        dispatcher.context.me_id = Some(user_id);
        dispatcher.context.me_username = username;
        if is_bot {
            dispatcher.context.bot_ids.insert(user_id);
        }
        Ok(user_id)
    }

    /// Caches one observed rank, mute or global-ban decision.
    ///
    /// `observed_qts` is the common-stream position the decision was
    /// observed at, when the caller knows it (for example the qts of
    /// the chat-member event it refreshed from). A decision known to
    /// predate a confirmed chat-member change is refused, not stored:
    /// it returns `Ok(false)` and no stale decision can be served from
    /// it later. A decision with no known qts is stored only while no
    /// confirmed change for that member is known; the next confirmed
    /// change invalidates it. Returns whether the decision was stored.
    ///
    /// # Errors
    /// [`ClientError::InvalidMemberCacheKey`] when the key or decision
    /// does not match the scope.
    pub async fn cache_member_decision(
        &self,
        scope: MemberCacheScope,
        chat_id: Option<i64>,
        user_id: i64,
        decision: MemberCacheDecision,
        observed_qts: Option<i32>,
    ) -> Result<bool, ClientError> {
        validate_member_cache_key(scope, chat_id, user_id)?;
        if decision.scope() != scope {
            return Err(ClientError::InvalidMemberCacheKey(
                "decision does not match its scope",
            ));
        }
        let mut cache = self.inner.member_cache.lock().await;
        if let Some(known_qts) = cache.known_qts(scope, chat_id, user_id)
            && observed_qts.is_none_or(|observed| observed < known_qts)
        {
            return Ok(false);
        }
        cache.insert_entry(
            (scope, chat_id, user_id),
            MemberCacheEntry {
                decision,
                observed_qts,
            },
        );
        Ok(true)
    }

    /// The cached rank, mute or global-ban decision, when one is held
    /// and no confirmed chat-member change has invalidated it. `None`
    /// means refresh from the server; it never means a default rank,
    /// unmuted or unbanned decision.
    ///
    /// # Errors
    /// [`ClientError::InvalidMemberCacheKey`] when the key does not
    /// match the scope.
    pub async fn member_decision(
        &self,
        scope: MemberCacheScope,
        chat_id: Option<i64>,
        user_id: i64,
    ) -> Result<Option<MemberCacheDecision>, ClientError> {
        validate_member_cache_key(scope, chat_id, user_id)?;
        let cache = self.inner.member_cache.lock().await;
        Ok(cache
            .entries
            .get(&(scope, chat_id, user_id))
            .map(|entry| entry.decision.clone()))
    }

    /// Drops one cached decision by hand. Returns whether one was held.
    ///
    /// # Errors
    /// [`ClientError::InvalidMemberCacheKey`] when the key does not
    /// match the scope.
    pub async fn invalidate_member_decision(
        &self,
        scope: MemberCacheScope,
        chat_id: Option<i64>,
        user_id: i64,
    ) -> Result<bool, ClientError> {
        validate_member_cache_key(scope, chat_id, user_id)?;
        let mut cache = self.inner.member_cache.lock().await;
        Ok(cache.entries.remove(&(scope, chat_id, user_id)).is_some())
    }

    /// Restart/catch-up compensation, by hand: drops every cached
    /// rank/mute/global-ban decision and the account-admin filter fact
    /// as stale, returning how many decisions were removed. The client
    /// runs this itself on session load (restart and every reconnect
    /// attempt) and before catch-up difference fetching; applying it
    /// again with nothing refreshed in between removes zero.
    pub async fn compensate_member_cache(&self) -> usize {
        let mut dispatcher = self.inner.dispatcher.lock().await;
        let mut cache = self.inner.member_cache.lock().await;
        cache.compensate(&mut dispatcher)
    }

    /// Invokes a raw TL function on the live session, mirroring
    /// Kurigram's `invoke` guard: a disconnected client refuses instead
    /// of queueing or guessing.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when not connected, or the
    /// session error.
    pub async fn invoke<T: TlFunction>(&self, query: &T) -> Result<T::Response, ClientError> {
        let session = {
            let guard = self.inner.session.lock().await;
            guard.clone().ok_or(ClientError::ConnectionState(
                "Client has not been started yet",
            ))?
        };
        // FloodWait at or below the declared sleep threshold sleeps
        // and retries, Kurigram's invoke behaviour (issue #26 item
        // 12); above it, or after the bounded retries, the named RPC
        // error returns instead of sleeping unboundedly.
        let mut retries = 0;
        loop {
            match session.invoke(query).await {
                Err(SessionError::Rpc { code: 420, message })
                    if retries < MAX_FLOOD_WAIT_RETRIES =>
                {
                    let Some(wait) = flood_wait_seconds(&message) else {
                        return Err(ClientError::Session(SessionError::Rpc {
                            code: 420,
                            message,
                        }));
                    };
                    if wait > self.inner.config.sleep_threshold {
                        return Err(ClientError::Session(SessionError::Rpc {
                            code: 420,
                            message,
                        }));
                    }
                    retries += 1;
                    tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                }
                result => return Ok(result?),
            }
        }
    }

    /// Installs the difference fetcher used to close gaps, replacing the
    /// live one installed on connect. The client requests the
    /// difference, processes the returned batches in order, then retries
    /// the held update, for at most [`MAX_DIFFERENCE_ROUNDS`] rounds per
    /// container. Tests inject recorded batches through this seam.
    pub async fn set_difference_fetcher(&self, fetcher: Arc<dyn DifferenceFetcher>) {
        *self.inner.difference_fetcher.lock().await = Some(fetcher);
    }

    /// Feeds one raw updates container body through gap tracking into the
    /// dispatcher. This is the exact path the updates pump runs; it is
    /// public so the wiring is testable offline with recorded containers.
    ///
    /// Delivery guarantee, mirroring Kurigram's `handle_updates` order:
    /// an accepted update's stream state is persisted before its handlers
    /// run, so a crash between the two cannot redeliver it to a handler
    /// twice (at-most-once handler delivery; the state is the confirmed
    /// record). A handler panic is caught, counted in the outcome, routed
    /// to error handlers, and stops only the remaining groups of that
    /// update; the client keeps processing later containers.
    ///
    /// # Errors
    /// [`ClientError::MalformedUpdates`] when the body is not a valid
    /// `Updates` container, or the storage/fetcher error. A peer-cache
    /// write failure is not an error here: it is reported in
    /// [`UpdatesOutcome::peer_cache_errors`] and delivery continues. A
    /// failed state
    /// write rolls the in-memory stream back and the update is not
    /// dispatched, so no half-updated state survives.
    pub async fn process_updates_body(&self, body: &[u8]) -> Result<UpdatesOutcome, ClientError> {
        // One recovery at a time, across fetching and delivery: the
        // pump and startup recovery can never overlap a fetch.
        let _gate = self.inner.updates_gate.lock().await;
        let mut total = UpdatesOutcome::default();
        let mut pending: Vec<Pending> = vec![Pending::Body(body.to_vec())];
        // Requests whose fetch already succeeded in this call: their
        // streams leave the client-owned leftover only once their
        // batches applied, and they return to it if applying fails.
        let mut completed_fetches: Vec<DifferenceRequest> = Vec::new();
        for round in 0..=MAX_DIFFERENCE_ROUNDS {
            let mut held: Vec<Pending> = Vec::new();
            let mut requests: Vec<DifferenceRequest> = Vec::new();
            // Gaps reported are the latest round's: a later round that
            // closes a gap replaces it, and a gap still open when the
            // round bound is reached stays reported.
            total.gaps.clear();
            for item in pending {
                match self.process_pending(item).await {
                    Ok((outcome, item_held, item_requests)) => {
                        merge_outcome(&mut total, outcome);
                        held.extend(item_held);
                        merge_difference_requests(&mut requests, item_requests);
                    }
                    Err(error) => {
                        // Applying failed partway: the requests seen
                        // so far and the ones whose batches were
                        // still queued stay unfinished client-side.
                        let mut unfinished = requests;
                        merge_difference_requests(&mut unfinished, completed_fetches);
                        self.remember_incomplete_recovery(&unfinished).await;
                        return Err(error);
                    }
                }
            }
            if requests.is_empty() {
                self.forget_completed_recovery(&completed_fetches, &[])
                    .await;
                return Ok(total);
            }
            if round == MAX_DIFFERENCE_ROUNDS {
                // Bound reached with requests still open: report them
                // unfinished instead of fetching past the bound or
                // claiming recovery.
                total.incomplete_recovery = requests;
                self.remember_incomplete_recovery(&total.incomplete_recovery)
                    .await;
                self.forget_completed_recovery(&completed_fetches, &total.incomplete_recovery)
                    .await;
                return Ok(total);
            }
            // Catch-up compensation: a gap or too-long signal means
            // confirmed changes may sit in the difference, including
            // a chat-member event whose handler delivery was lost.
            // Cached protection decisions are dropped as stale before
            // fetching, never served across the catch-up.
            if !total.member_cache_compensated {
                self.compensate_member_cache().await;
                total.member_cache_compensated = true;
            }
            // A request with nothing held is the too-long signal: the
            // difference itself is the work, so it still fetches.
            let fetcher = self.inner.difference_fetcher.lock().await.clone();
            let Some(fetcher) = fetcher else {
                total.incomplete_recovery = requests;
                self.remember_incomplete_recovery(&total.incomplete_recovery)
                    .await;
                return Ok(total);
            };
            let mut next: Vec<Pending> = Vec::new();
            let mut round_fetches: Vec<DifferenceRequest> = Vec::new();
            let mut remaining = requests.into_iter();
            for request in &mut remaining {
                match fetcher.fetch(request).await {
                    Ok(batches) => {
                        round_fetches.push(request);
                        for batch in batches {
                            next.push(Pending::Batch(batch));
                        }
                    }
                    Err(error) => {
                        // A failed fetch is retryable work, never a
                        // lost request: the requests already fetched
                        // this round (their batches are unapplied),
                        // this one and every one behind it stay
                        // unfinished, and resume re-issues them
                        // exactly, including cursorless channels no
                        // stored-state scan can see (issue #26). A
                        // terminal auth failure still propagates: it
                        // is not a gap to retry past.
                        let mut unfinished = round_fetches;
                        merge_difference_requests(&mut unfinished, [request]);
                        merge_difference_requests(&mut unfinished, remaining);
                        total.incomplete_recovery = unfinished;
                        self.remember_incomplete_recovery(&total.incomplete_recovery)
                            .await;
                        self.forget_completed_recovery(
                            &completed_fetches,
                            &total.incomplete_recovery,
                        )
                        .await;
                        if is_terminal_fetch_error(&error) {
                            return Err(error);
                        }
                        return Ok(total);
                    }
                }
            }
            completed_fetches.extend(round_fetches);
            // Difference first, then the held updates in their order.
            next.extend(held);
            pending = next;
        }
        Ok(total)
    }

    /// One pass over a container, a held update or a fetched batch,
    /// without fetching. Returns the outcome plus what a difference
    /// fetch could unblock.
    async fn process_pending(&self, pending: Pending) -> Result<PendingOutcome, ClientError> {
        if let Pending::Batch(batch) = pending {
            return self.process_batch(batch).await;
        }
        let (unpacked, whole_body) = unpack_pending(pending)?;
        let crate::updates::UnpackedUpdates {
            updates,
            seq,
            seq_start,
            date,
            too_long,
            users,
            chats,
        } = unpacked;
        let mut outcome = UpdatesOutcome {
            too_long,
            ..UpdatesOutcome::default()
        };
        if too_long {
            // The too-long body is only the signal: the difference
            // replaces it, so it is not retried after the fetch.
            return Ok((outcome, Vec::new(), vec![DifferenceRequest::TooLong]));
        }
        let mut streams = self.inner.streams.lock().await;
        let mut storage = self.inner.storage.lock().await;
        let mut dispatcher = self.inner.dispatcher.lock().await;
        let (saved_seq_date, staged_date, early) = container_seq_gate(
            &mut streams,
            &mut *storage,
            seq_start,
            seq,
            date,
            updates.len(),
            whole_body,
            &mut outcome,
        )?;
        if let Some(early) = early {
            return Ok(early);
        }
        Self::cache_container_peers(&mut *storage, &mut dispatcher, &users, &chats, &mut outcome);

        let mut held: Vec<Pending> = Vec::new();
        let mut requests: Vec<DifferenceRequest> = Vec::new();
        let mut recovering_channels: Vec<i64> = Vec::new();
        let mut common_touched = false;
        for incoming in updates {
            let Some(incoming) =
                hold_recovering(incoming, &recovering_channels, &mut held, &mut outcome)
            else {
                continue;
            };
            let dispatch = apply_incoming_update(
                &mut streams,
                &mut *storage,
                incoming,
                staged_date,
                &mut held,
                &mut requests,
                &mut recovering_channels,
                &mut common_touched,
                &mut outcome,
            )?;
            if let Some(update) = dispatch {
                // State is persisted above, before the handler runs:
                // at-most-once delivery and Kurigram's interleaved
                // order are unchanged. The streams and storage locks
                // drop around the synchronous user callback so it can
                // take them (peer lookups, storage save) instead of
                // deadlocking against the pump (issue #26 item 10);
                // invalidation still precedes this update's delivery.
                drop(streams);
                drop(storage);
                self.dispatch_accepted_update(&mut dispatcher, update, &mut outcome)
                    .await;
                streams = self.inner.streams.lock().await;
                storage = self.inner.storage.lock().await;
            }
        }
        finalize_seq(
            &mut streams,
            &mut *storage,
            &outcome,
            saved_seq_date,
            staged_date,
            seq.is_some() || date.is_some(),
            common_touched,
        )?;
        Ok((outcome, held, requests))
    }

    /// Caches container peers before dispatching, Kurigram's order. A
    /// cache write failure is reported in the outcome and delivery
    /// continues; it never holds the container.
    fn cache_container_peers(
        storage: &mut S,
        dispatcher: &mut Dispatcher,
        users: &[User],
        chats: &[Chat],
        outcome: &mut UpdatesOutcome,
    ) {
        cache_peers_reported(storage, dispatcher, users, chats, outcome);
    }

    /// Invalidates member-cache decisions for one accepted update,
    /// then delivers it to handlers unless updates are off. The
    /// confirmed change, not its delivery, is what makes a cached
    /// decision stale, so invalidation runs first either way.
    async fn dispatch_accepted_update(
        &self,
        dispatcher: &mut Dispatcher,
        update: TlUpdate,
        outcome: &mut UpdatesOutcome,
    ) {
        {
            let mut member_cache = self.inner.member_cache.lock().await;
            apply_member_cache_update(dispatcher, &mut member_cache, &update, outcome);
        }
        if !self.inner.config.no_updates {
            dispatch_isolated(dispatcher, update, outcome);
        }
    }

    /// One fetched difference batch: peers cached, confirmed state
    /// persisted, then updates dispatched, in that order.
    async fn process_batch(&self, batch: DifferenceBatch) -> Result<PendingOutcome, ClientError> {
        let mut outcome = UpdatesOutcome::default();
        match batch {
            DifferenceBatch::Container(body) => {
                Box::pin(self.process_pending(Pending::Body(body))).await
            }
            DifferenceBatch::Continue { request } => Ok((outcome, Vec::new(), vec![request])),
            DifferenceBatch::DeleteStream { id } => {
                self.inner.streams.lock().await.remove(&id);
                self.inner.advance_states.lock().await.remove(&id);
                self.inner
                    .storage
                    .lock()
                    .await
                    .delete_update_states(&[id])?;
                Ok((outcome, Vec::new(), Vec::new()))
            }
            DifferenceBatch::Advance {
                state,
                updates,
                users,
                chats,
            } => {
                // A redelivered difference batch whose cursor is
                // already applied is idempotent: no peer caching, no
                // invalidation replay, no handler redelivery.
                {
                    let advance_states = self.inner.advance_states.lock().await;
                    if let Some(applied) = advance_states.get(&state.id)
                        && advance_state_dominates(applied, &state)
                    {
                        outcome.duplicates += updates.len();
                        return Ok((outcome, Vec::new(), Vec::new()));
                    }
                }
                let mut streams = self.inner.streams.lock().await;
                let mut storage = self.inner.storage.lock().await;
                let mut dispatcher = self.inner.dispatcher.lock().await;
                Self::cache_container_peers(
                    &mut *storage,
                    &mut dispatcher,
                    &users,
                    &chats,
                    &mut outcome,
                );
                let stream = load_stream(&mut streams, &*storage, state.id)?;
                let before = stream.state;
                // Confirmed cursors never regress (issue #26 item 12):
                // every field clamps monotonically like date already did.
                let merged = UpdateState {
                    id: state.id,
                    pts: clamp_cursor(before.pts, state.pts),
                    qts: clamp_cursor(before.qts, state.qts),
                    date: clamp_cursor(before.date, state.date),
                    seq: clamp_cursor(before.seq, state.seq),
                };
                stream.state = merged;
                if let Err(error) = storage.set_update_states(&[merged]) {
                    stream.state = before;
                    return Err(ClientError::Storage(error));
                }
                // Confirmed state is persisted above; drop the
                // streams and storage locks before user callbacks,
                // exactly like live containers (issue #26 item 10).
                // Invalidation still precedes each handler delivery.
                drop(streams);
                drop(storage);
                for update in updates {
                    self.dispatch_accepted_update(&mut dispatcher, update, &mut outcome)
                        .await;
                }
                self.inner
                    .advance_states
                    .lock()
                    .await
                    .insert(state.id, merged);
                Ok((outcome, Vec::new(), Vec::new()))
            }
        }
    }

    /// Caches peers exactly like Kurigram's `fetch_peers`: `min` peers
    /// are skipped and reported, usernames lowercased, peer types named
    /// as Kurigram names them. Also fills the filter context facts the
    /// container itself proves (bots, forums, direct chats, supergroups,
    /// chats the account administers). Returns whether any peer was
    /// `min`.
    ///
    /// # Errors
    /// The storage error.
    pub async fn fetch_peers(&self, users: &[User], chats: &[Chat]) -> Result<bool, ClientError> {
        let mut storage = self.inner.storage.lock().await;
        let mut dispatcher = self.inner.dispatcher.lock().await;
        cache_peers(&mut *storage, &mut dispatcher, users, chats)
    }

    /// Recovers missed updates for the stored streams, mirroring
    /// Kurigram's `recover_gaps`: every stored state (or only `ids`)
    /// fetches its difference in order. Streams without pts are skipped,
    /// as Kurigram skips secret chats. Runs automatically in
    /// [`Client::start`] when `skip_updates` is off.
    ///
    /// # Errors
    /// The storage or fetcher error; a failed stream stops recovery
    /// instead of silently skipping its gap.
    pub async fn recover_gaps(&self, ids: Option<&[i64]>) -> Result<UpdatesOutcome, ClientError> {
        // Serialized with the pump and other recoveries, and the stored
        // states are read inside the gate: a second recovery starts
        // from the cursor the first one confirmed, never the same one.
        let _gate = self.inner.updates_gate.lock().await;
        self.recover_gaps_locked(ids).await
    }

    /// [`Client::recover_gaps`] with the updates gate already held, so
    /// reconnection can connect and recover while newer live updates
    /// wait behind the gate: missed updates are delivered before newer
    /// ones on the same stream.
    async fn recover_gaps_locked(
        &self,
        ids: Option<&[i64]>,
    ) -> Result<UpdatesOutcome, ClientError> {
        let states = self.inner.storage.lock().await.get_update_states(ids)?;
        let mut total = UpdatesOutcome::default();
        // Catch-up compensation before any difference batch applies:
        // decisions cached before the disconnect or crash are stale,
        // including when the fetch then fails.
        self.compensate_member_cache().await;
        total.member_cache_compensated = true;
        let mut requests: Vec<DifferenceRequest> = Vec::new();
        for state in states {
            let Some(pts) = state.pts else {
                continue;
            };
            let request = if state.id == 0 {
                DifferenceRequest::Common {
                    pts,
                    // The confirmed stored qts, per the catch-up
                    // acceptance criteria; never reset.
                    qts: state.qts.unwrap_or(0),
                    date: state.date.unwrap_or(0),
                }
            } else if state.id < ZERO_CHANNEL_ID {
                DifferenceRequest::Channel {
                    channel_id: ZERO_CHANNEL_ID.saturating_sub(state.id),
                    pts,
                }
            } else {
                continue;
            };
            requests.push(request);
        }
        self.fetch_requests_locked(requests, &mut total).await?;
        Ok(total)
    }

    /// Fetches exact difference requests in bounded continuation
    /// passes, with the updates gate already held. A fetch that hit
    /// its slice bound re-requests here; a failed fetch keeps its
    /// request (and every one behind it) in `incomplete_recovery`
    /// for resume to re-issue exactly, including cursorless
    /// channels no stored-state scan can see. Whatever is still
    /// unfinished at the bound is reported, never claimed recovered,
    /// and stays in client-owned state until a later pass completes
    /// it. A terminal auth failure propagates instead of reporting
    /// retryable success, so the reconnect loop can end in its
    /// declared re-authorization state.
    async fn fetch_requests_locked(
        &self,
        mut requests: Vec<DifferenceRequest>,
        total: &mut UpdatesOutcome,
    ) -> Result<(), ClientError> {
        let fetcher = match self.inner.difference_fetcher.lock().await.clone() {
            Some(fetcher) => fetcher,
            None => Arc::new(LiveDifferenceFetcher {
                inner: Arc::downgrade(&self.inner),
            }) as Arc<dyn DifferenceFetcher>,
        };
        let mut completed: Vec<DifferenceRequest> = Vec::new();
        for _pass in 0..=MAX_DIFFERENCE_ROUNDS {
            if requests.is_empty() {
                break;
            }
            // Captured requests go stale while they wait: reconcile
            // each against the confirmed cursor under the gate, so
            // live progress is never replayed (issue #26).
            requests = match self.reconcile_difference_requests(&requests).await {
                Ok(reconciled) => reconciled,
                Err(error) => {
                    total.incomplete_recovery = requests;
                    self.remember_incomplete_recovery(&total.incomplete_recovery)
                        .await;
                    return Err(error);
                }
            };
            let mut next: Vec<DifferenceRequest> = Vec::new();
            let mut remaining = requests.into_iter();
            for request in &mut remaining {
                match fetcher.fetch(request).await {
                    Ok(batches) => {
                        let mut batch_requests_all: Vec<DifferenceRequest> = Vec::new();
                        for batch in batches {
                            match self.process_pending(Pending::Batch(batch)).await {
                                Ok((outcome, _held, batch_requests)) => {
                                    merge_outcome(total, outcome);
                                    merge_difference_requests(&mut next, batch_requests.clone());
                                    merge_difference_requests(
                                        &mut batch_requests_all,
                                        batch_requests,
                                    );
                                }
                                Err(error) => {
                                    // The batch did not apply: this
                                    // request, the continuations
                                    // already queued and every request
                                    // behind it stay unfinished.
                                    let mut unfinished = next;
                                    merge_difference_requests(&mut unfinished, [request]);
                                    merge_difference_requests(&mut unfinished, remaining.by_ref());
                                    total.incomplete_recovery = unfinished;
                                    self.remember_incomplete_recovery(&total.incomplete_recovery)
                                        .await;
                                    self.forget_completed_recovery(
                                        &completed,
                                        &total.incomplete_recovery,
                                    )
                                    .await;
                                    return Err(error);
                                }
                            }
                        }
                        if batch_requests_all.is_empty() {
                            completed.push(request);
                        }
                    }
                    Err(error) => {
                        let mut unfinished = next;
                        merge_difference_requests(&mut unfinished, [request]);
                        merge_difference_requests(&mut unfinished, remaining.by_ref());
                        total.incomplete_recovery = unfinished;
                        self.remember_incomplete_recovery(&total.incomplete_recovery)
                            .await;
                        self.forget_completed_recovery(&completed, &total.incomplete_recovery)
                            .await;
                        if is_terminal_fetch_error(&error) {
                            return Err(error);
                        }
                        // `total.incomplete_recovery` already carries
                        // the unfinished requests from the failure.
                        return Ok(());
                    }
                }
            }
            requests = next;
        }
        total.incomplete_recovery = requests;
        self.remember_incomplete_recovery(&total.incomplete_recovery)
            .await;
        self.forget_completed_recovery(&completed, &total.incomplete_recovery)
            .await;
        Ok(())
    }

    /// Reconciles captured difference requests with the confirmed
    /// stored cursors, gate already held: a request captured at an
    /// older pts fetches from the confirmed one instead, so updates
    /// live delivery already confirmed are not replayed. A
    /// cursorless channel request (pts 0) is preserved exactly: it
    /// is the too-long recovery itself, and a cursor a later live
    /// update established does not prove the missed range arrived.
    async fn reconcile_difference_requests(
        &self,
        requests: &[DifferenceRequest],
    ) -> Result<Vec<DifferenceRequest>, ClientError> {
        let states = self.inner.storage.lock().await.get_update_states(None)?;
        let confirmed = |id: i64| {
            states
                .iter()
                .find(|state| state.id == id)
                .and_then(|state| state.pts.map(|pts| (pts, state)))
        };
        let mut reconciled: Vec<DifferenceRequest> = Vec::new();
        for &request in requests {
            let request = match request {
                DifferenceRequest::Common { pts, qts, date } => match confirmed(0) {
                    Some((have, state)) if have > pts => DifferenceRequest::Common {
                        pts: have,
                        qts: state.qts.unwrap_or(qts),
                        date: state.date.unwrap_or(date),
                    },
                    _ => request,
                },
                DifferenceRequest::Channel { channel_id, pts } if pts > 0 => {
                    match confirmed(stream_id(channel_id)) {
                        Some((have, _)) if have > pts => DifferenceRequest::Channel {
                            channel_id,
                            pts: have,
                        },
                        _ => request,
                    }
                }
                _ => request,
            };
            merge_difference_requests(&mut reconciled, [request]);
        }
        Ok(reconciled)
    }

    /// Keeps unfinished requests in client-owned state, one per
    /// stream, the widest request for that stream.
    async fn remember_incomplete_recovery(&self, requests: &[DifferenceRequest]) {
        if requests.is_empty() {
            return;
        }
        let mut held = self.inner.incomplete_recovery.lock().await;
        merge_difference_requests(&mut held, requests.iter().copied());
    }

    /// Drops completed streams from the client-owned leftover,
    /// keeping any stream that is unfinished again in the same pass.
    async fn forget_completed_recovery(
        &self,
        completed: &[DifferenceRequest],
        unfinished: &[DifferenceRequest],
    ) {
        if completed.is_empty() {
            return;
        }
        let mut held = self.inner.incomplete_recovery.lock().await;
        held.retain(|request| {
            let stream = difference_request_stream(request);
            !completed
                .iter()
                .any(|done| difference_request_covers(done, request))
                || unfinished
                    .iter()
                    .any(|open| difference_request_stream(open) == stream)
        });
    }

    /// Whether client-owned unfinished recovery is waiting.
    async fn has_incomplete_recovery(&self) -> bool {
        !self.inner.incomplete_recovery.lock().await.is_empty()
    }

    /// Terminates an initialized client, mirroring Kurigram's
    /// `terminate`: stops the storage saver and saves. Handler clearing
    /// and media sessions join with their phases. The live session is
    /// ended by [`Client::disconnect`] through the session stop API,
    /// which [`Client::stop`] runs right after this.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when not initialized, or the
    /// storage error.
    pub async fn terminate(&self) -> Result<(), ClientError> {
        {
            let mut flags = self.inner.flags.lock().await;
            if flags.phase != Phase::Initialized {
                return Err(ClientError::ConnectionState("Client is already terminated"));
            }
            flags.phase = Phase::Connected;
            flags.initialized = false;
        }
        if let Some(saver) = self
            .inner
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            saver.abort();
        }
        self.inner.storage.lock().await.save()?;
        self.inner
            .dispatcher
            .lock()
            .await
            .dispatch_lifecycle(HandlerKind::Stop);
        Ok(())
    }

    /// The session stop API: ends the updates pump, the ping worker
    /// and any reconnect backoff loop cleanly, drops the live session,
    /// and leaves the client in the named
    /// [`ConnectionState::Disconnected`] state (a terminal
    /// [`ConnectionState::ReauthRequired`] state is kept, since only
    /// explicit re-authorization clears it). Disconnect lifecycle
    /// handlers run when a live session was present. Storage is left
    /// open; [`Client::disconnect`] saves and closes it. The storage
    /// saver ends here too, so it never outlives the session it
    /// flushes for. Any connect or reconnect completion still in
    /// flight is invalidated and cannot restore the connection.
    pub async fn stop_session(&self) {
        *self.inner.stopping.lock().await = true;
        self.inner.stop_notify.notify_waiters();
        // The generation bump and the resource removal are one
        // critical section under the flags lock, the same lock
        // `install_session` installs under and a failed attempt's
        // cleanup checks ownership under. A new connection therefore
        // either installs before the stop (and the stop takes those
        // resources down, invalidating its completion) or claims
        // after the stop has taken everything, so the stop can never
        // take resources a later connection installed. The taken
        // resources are stopped after the lock is released.
        let (pump, ping, saver, session) = {
            let mut flags = self.inner.flags.lock().await;
            flags.generation += 1;
            flags.initialized = false;
            flags.transport_dead_generation = None;
            if flags.phase != Phase::ReauthRequired {
                flags.phase = Phase::Disconnected;
            }
            // Detach, never abort, the reconnect task: the stopping
            // flag ends its loop cleanly and its ownership guard
            // clears, so a later reconnect is not wedged by an
            // aborted future.
            let _ = self
                .inner
                .reconnect_task
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let pump = self
                .inner
                .pump
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let ping = self
                .inner
                .ping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let saver = self
                .inner
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let session = self.inner.session.lock().await.take();
            (pump, ping, saver, session)
        };
        if let Some(pump) = pump {
            pump.abort();
        }
        if let Some(ping) = ping {
            ping.abort();
        }
        if let Some(saver) = saver {
            saver.abort();
        }
        let had_session = session.is_some();
        if let Some(session) = session {
            session.stop().await;
        }
        if had_session {
            self.inner
                .dispatcher
                .lock()
                .await
                .dispatch_lifecycle(HandlerKind::Disconnect);
        }
    }

    /// Saves and closes the storage and ends the saver, independent
    /// of the transport phase, so shutdown stays possible after
    /// reconnect exhaustion, a session stop, or a terminal auth
    /// failure. Idempotent when the storage is already closed.
    async fn shutdown_storage(&self) -> Result<(), ClientError> {
        if let Some(saver) = self
            .inner
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            saver.abort();
        }
        // Serialized on the storage lock, in the same
        // storage-then-flags order `load_session` uses. The closure
        // is recorded only after the save and close actually
        // succeed: a failed shutdown leaves the storage recorded
        // open, so a later stop retries instead of reporting a
        // closure that never happened.
        let mut storage = self.inner.storage.lock().await;
        if !self.inner.flags.lock().await.storage_open {
            return Ok(());
        }
        storage.save()?;
        storage.close()?;
        self.inner.flags.lock().await.storage_open = false;
        Ok(())
    }

    /// Disconnects, mirroring Kurigram's `disconnect`: refuses while
    /// initialized, ends the live session through the session stop
    /// API, saves and closes the storage. From a disconnected or
    /// re-authorization-required state with the storage still open
    /// (reconnect exhaustion, a session stop, terminal auth), it
    /// still saves and closes the storage instead of refusing.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when already disconnected
    /// with the storage closed, or still initialized, or the
    /// storage error.
    pub async fn disconnect(&self) -> Result<(), ClientError> {
        {
            let flags = self.inner.flags.lock().await;
            match flags.phase {
                Phase::Connecting => {
                    return Err(ClientError::ConnectionState("Client is connecting"));
                }
                Phase::Initialized => {
                    return Err(ClientError::ConnectionState(
                        "Can't disconnect an initialized client",
                    ));
                }
                Phase::Disconnected | Phase::ReauthRequired if !flags.storage_open => {
                    return Err(ClientError::ConnectionState(
                        "Client is already disconnected",
                    ));
                }
                Phase::Connected
                | Phase::Reconnecting
                | Phase::Disconnected
                | Phase::ReauthRequired => {}
            }
        }
        self.stop_session().await;
        // A concurrent connect claiming after the stop owns the
        // client now: this disconnect must not clobber its phase or
        // close its storage (issue #26 item 12).
        let generation = self.inner.flags.lock().await.generation;
        {
            let mut flags = self.inner.flags.lock().await;
            if flags.generation != generation {
                return Ok(());
            }
            flags.phase = Phase::Disconnected;
        }
        if self.inner.flags.lock().await.generation != generation {
            return Ok(());
        }
        self.shutdown_storage().await
    }

    /// Stops the client, mirroring Kurigram's `stop`: terminate when
    /// initialized, end the session, then save and close the
    /// storage. Works from every phase, including reconnect
    /// backoff, reconnect exhaustion, a prior session stop, and the
    /// terminal re-authorization state.
    ///
    /// # Errors
    /// The terminate or storage error; cleanup still runs.
    pub async fn stop(&self) -> Result<(), ClientError> {
        let terminate_result = if self.connection_state().await == ConnectionState::Initialized {
            self.terminate().await
        } else {
            Ok(())
        };
        self.stop_session().await;
        // Same concurrent-connect guard as disconnect.
        let generation = self.inner.flags.lock().await.generation;
        {
            let mut flags = self.inner.flags.lock().await;
            if flags.generation == generation {
                flags.phase = Phase::Disconnected;
            }
        }
        let shutdown_result = if self.inner.flags.lock().await.generation == generation {
            self.shutdown_storage().await
        } else {
            Ok(())
        };
        terminate_result?;
        shutdown_result
    }

    /// Reconnects with the declared backoff schedule and attempt
    /// limit, resuming update streams from the persisted
    /// `pts`/`qts`/`seq`/`date` and per-channel state: missed updates
    /// are recovered through difference fetching, under the updates
    /// gate, before newer live updates on the same stream are
    /// delivered, and events confirmed before the disconnect are not
    /// redelivered (at-most-once). Lifecycle order is declared:
    /// Disconnect handlers already ran when the drop was detected,
    /// Connect handlers run on the successful attempt.
    ///
    /// A final authentication failure does not enter the backoff loop:
    /// reconnection ends in the named
    /// [`ConnectionState::ReauthRequired`] state. Exhausting the
    /// declared attempts leaves the client disconnected. A stop
    /// during backoff ends the loop cleanly.
    ///
    /// # Errors
    /// [`ClientError::ReauthRequired`], [`ClientError::ReconnectExhausted`],
    /// [`ClientError::ReconnectStopped`], or the storage error from
    /// recovery after a successful connect.
    pub async fn reconnect(&self) -> Result<ReconnectOutcome, ClientError> {
        self.reconnect_inner(None).await
    }

    /// A reconnect scheduled by the updates pump when its transport
    /// dropped, bound to the generation that scheduled it. A stop
    /// (or a newer connection) after the scheduling bumps the
    /// generation, so the scheduled task can never claim ownership
    /// and resurrect a stopped client, however late it runs. The
    /// explicit public [`Client::reconnect`] path stays available
    /// after a stop.
    async fn reconnect_scheduled(
        &self,
        scheduled_generation: u64,
    ) -> Result<ReconnectOutcome, ClientError> {
        self.reconnect_inner(Some(scheduled_generation)).await
    }

    async fn reconnect_inner(
        &self,
        scheduled_generation: Option<u64>,
    ) -> Result<ReconnectOutcome, ClientError> {
        let generation = {
            let mut flags = self.inner.flags.lock().await;
            if let Some(scheduled) = scheduled_generation
                && flags.generation != scheduled
            {
                return Err(ClientError::ReconnectStopped);
            }
            match flags.phase {
                Phase::Disconnected | Phase::Reconnecting => {}
                Phase::ReauthRequired => {
                    return Err(ClientError::ReauthRequired(
                        "explicit re-authorization is required".to_owned(),
                    ));
                }
                Phase::Connecting | Phase::Connected | Phase::Initialized => {
                    return Err(ClientError::ConnectionState("Client is already connected"));
                }
            }
            // One reconnect loop per client: a second call is
            // rejected instead of racing the running loop and
            // replacing its success. The check and claim are atomic
            // under the flags lock, and the guard clears ownership
            // even if this future is cancelled.
            let mut owner = self
                .inner
                .reconnect_owner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if owner.is_some() {
                return Err(ClientError::ConnectionState(
                    "Reconnection already in progress",
                ));
            }
            flags.phase = Phase::Reconnecting;
            flags.generation += 1;
            flags.transport_dead_generation = None;
            *owner = Some(flags.generation);
            flags.generation
        };
        let _guard = ReconnectGuard {
            inner: Arc::clone(&self.inner),
            generation,
        };
        *self.inner.stopping.lock().await = false;
        let client = self.clone();
        let attempts = run_reconnect_loop(
            self.inner.config.reconnect,
            &self.inner.stopping,
            &self.inner.stop_notify,
            move || {
                let client = client.clone();
                async move { client.reconnect_attempt(generation).await }
            },
        )
        .await;
        let outcome = {
            let mut flags = self.inner.flags.lock().await;
            if flags.generation != generation {
                // A stop invalidated this loop; its completion,
                // success or failure, commits nothing.
                return Err(ClientError::ReconnectStopped);
            }
            // A transport that terminated after the successful
            // attempt's own check but before this commit is recorded
            // against this generation under the same lock; the
            // commit refuses instead of marking a dead transport
            // connected. A termination after the commit observes
            // `Connected` in the pump and schedules reconnection.
            let transport_dead = flags.transport_dead_generation == Some(generation);
            if transport_dead {
                flags.transport_dead_generation = None;
            }
            match attempts {
                Ok((attempts, recovered)) if !transport_dead => {
                    flags.phase = if flags.initialized {
                        Phase::Initialized
                    } else {
                        Phase::Connected
                    };
                    Ok(ReconnectOutcome {
                        attempts,
                        recovered,
                    })
                }
                Ok(_) => {
                    flags.phase = Phase::Disconnected;
                    flags.initialized = false;
                    Err(ClientError::Session(SessionError::Io(std::io::Error::new(
                        std::io::ErrorKind::ConnectionReset,
                        "transport closed during reconnect",
                    ))))
                }
                Err(error) => {
                    flags.phase = if matches!(error, ClientError::ReauthRequired(_)) {
                        Phase::ReauthRequired
                    } else {
                        Phase::Disconnected
                    };
                    if flags.phase == Phase::ReauthRequired {
                        flags.initialized = false;
                    }
                    Err(error)
                }
            }
        };
        // The loop itself never returns a raw session error, so this
        // is exactly the transport-death commit refusal above; its
        // installed resources come down with it.
        if matches!(outcome, Err(ClientError::Session(SessionError::Io(_)))) {
            self.cleanup_failed_attempt(generation).await;
        }
        outcome
    }

    /// One reconnect attempt: connect, then recover missed updates
    /// from the persisted state while the updates gate holds newer
    /// live updates back.
    async fn reconnect_attempt(&self, generation: u64) -> Result<UpdatesOutcome, ClientError> {
        let _gate = self.inner.updates_gate.lock().await;
        let result = async {
            // Connect lifecycle handlers run only after the whole
            // attempt, recovery included, succeeds: a failed
            // recovery emits no Connect for the next attempt to
            // repeat.
            self.connect_inner(generation, false).await?;
            if self.inner.config.skip_updates {
                // Skipping offline updates on reconnect means the
                // same fresh getState cursor as at start; keeping
                // the pre-drop cursor would gap-fetch and replay
                // everything missed anyway (issue #26 item 3).
                let state = self.invoke(&updates_fn::GetState {}).await?;
                let updates_types::State::State {
                    pts,
                    qts,
                    date,
                    seq,
                    ..
                } = state;
                {
                    let mut streams = self.inner.streams.lock().await;
                    let mut storage = self.inner.storage.lock().await;
                    skip_offline_cursor(&mut *storage, &mut streams, pts, qts, date, seq)?;
                    storage.save()?;
                }
                self.inner.advance_states.lock().await.clear();
                // Skipping offline updates discards any unfinished
                // recovery from before the reset with it.
                self.inner.incomplete_recovery.lock().await.clear();
                return Ok(UpdatesOutcome::default());
            }
            if self.inner.config.no_updates {
                return Ok(UpdatesOutcome::default());
            }
            self.recover_gaps_locked(None).await
        }
        .await;
        // A transport termination during the attempt is recorded
        // against this generation by the pump; a nominally
        // successful attempt on a dead transport is a failed
        // attempt, so the loop retries it instead of committing it.
        let result = match result {
            Ok(recovered) => {
                let mut flags = self.inner.flags.lock().await;
                if flags.generation == generation
                    && flags.transport_dead_generation == Some(generation)
                {
                    flags.transport_dead_generation = None;
                    Err(ClientError::Session(SessionError::Io(std::io::Error::new(
                        std::io::ErrorKind::ConnectionReset,
                        "transport closed during reconnect",
                    ))))
                } else {
                    Ok(recovered)
                }
            }
            Err(error) => Err(error),
        };
        let current = self.inner.flags.lock().await.generation == generation;
        match result {
            Ok(recovered) if current => {
                self.inner
                    .dispatcher
                    .lock()
                    .await
                    .dispatch_lifecycle(HandlerKind::Connect);
                Ok(recovered)
            }
            Ok(_) => Err(ClientError::ReconnectStopped),
            Err(error) => {
                self.cleanup_failed_attempt(generation).await;
                Err(error)
            }
        }
    }

    /// Cleans up after a failed reconnect attempt. A failed attempt
    /// leaves no half-connected session, pump or ping worker behind
    /// for the next attempt. A stale attempt cleans nothing: the stop
    /// already did, and newer resources are not its to take.
    async fn cleanup_failed_attempt(&self, generation: u64) {
        // The ownership check and the resource removal are one
        // critical section under the flags lock, the same lock
        // `install_session` installs under and `stop_session` bumps
        // the generation under. Either this cleanup still owns the
        // client and takes its own resources before any stop or new
        // connect can interleave, or the generation has moved on and
        // it takes nothing: a stop followed by a new connection can
        // never have its pump, ping or session taken by the stale
        // attempt. The taken resources are stopped after the lock is
        // released, so no stop handler waits on the flags lock.
        let taken = {
            let mut flags = self.inner.flags.lock().await;
            if flags.generation != generation {
                return;
            }
            // A recorded transport death belongs to this attempt's
            // session; the next attempt under the same reconnect
            // generation installs a fresh one.
            if flags.transport_dead_generation == Some(generation) {
                flags.transport_dead_generation = None;
            }
            let pump = self
                .inner
                .pump
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let ping = self
                .inner
                .ping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let session = self.inner.session.lock().await.take();
            (pump, ping, session)
        };
        let (pump, ping, session) = taken;
        if let Some(pump) = pump {
            pump.abort();
        }
        if let Some(ping) = ping {
            ping.abort();
        }
        if let Some(session) = session {
            session.stop().await;
        }
    }

    /// Resumes an unfinished recovery after an automatic reconnect,
    /// in bounded extra passes, so missed updates are not left
    /// undelivered until unrelated live traffic arrives. The
    /// client-owned leftover joins whatever the caller's outcome
    /// carries, so a dropped outcome loses nothing; whatever is
    /// still unfinished at the bound stays reported in the returned
    /// outcome and in client-owned state for the next container or
    /// reconnect. The client-owned copy is only cloned, never
    /// taken, until a pass completes it: aborting the pump
    /// mid-fetch cannot drop the only copy of a cursorless request.
    ///
    /// # Errors
    /// The fetch error when a pass fails terminally (a terminal
    /// auth failure, a batch that cannot apply); the unfinished
    /// requests stay retained either way. Retryable fetch failures
    /// report through the outcome instead.
    async fn resume_incomplete_recovery(
        &self,
        mut outcome: UpdatesOutcome,
    ) -> Result<UpdatesOutcome, ClientError> {
        let mut merged = self.inner.incomplete_recovery.lock().await.clone();
        merge_difference_requests(
            &mut merged,
            std::mem::take(&mut outcome.incomplete_recovery),
        );
        // The snapshot this resume took responsibility for: entries
        // whose stream finishes leave client-owned state at the
        // end, even when reconciliation fetched from a newer
        // confirmed cursor than the captured one.
        let snapshot = merged.clone();
        outcome.incomplete_recovery = merged;
        for _ in 0..MAX_DIFFERENCE_ROUNDS {
            if outcome.incomplete_recovery.is_empty() || *self.inner.stopping.lock().await {
                break;
            }
            // Re-issue the exact unfinished requests, not a
            // stored-state scan: a cursorless channel has no stored
            // state for recover_gaps to find (issue #26). Each pass
            // reconciles them with confirmed state under the gate.
            let requests = std::mem::take(&mut outcome.incomplete_recovery);
            let _gate = self.inner.updates_gate.lock().await;
            if let Err(error) = self.fetch_requests_locked(requests, &mut outcome).await {
                self.remember_incomplete_recovery(&outcome.incomplete_recovery)
                    .await;
                return Err(error);
            }
        }
        self.remember_incomplete_recovery(&outcome.incomplete_recovery)
            .await;
        {
            let mut held = self.inner.incomplete_recovery.lock().await;
            held.retain(|request| {
                !snapshot.contains(request)
                    || outcome.incomplete_recovery.iter().any(|open| {
                        difference_request_stream(open) == difference_request_stream(request)
                    })
            });
        }
        Ok(outcome)
    }

    fn spawn_updates_pump(&self, generation: u64, mut updates_rx: mpsc::Receiver<Vec<u8>>) {
        let client = self.clone();
        let pump = tokio::spawn(async move {
            while let Some(body) = updates_rx.recv().await {
                // A malformed or gapped container must not kill the pump;
                // gaps are recorded by the outcome for the catch-up slice.
                if let Ok(outcome) = client.process_updates_body(&body).await
                    && (!outcome.incomplete_recovery.is_empty()
                        || client.has_incomplete_recovery().await)
                {
                    // Unfinished recovery (a failed fetch, the round
                    // bound, or a client-owned leftover from an
                    // earlier pass) is re-issued here in bounded
                    // passes, not left for unrelated live traffic.
                    // A terminal failure here stays retained
                    // client-side; the disconnect/reconnect path
                    // owns the terminal state transition.
                    let _ = client.resume_incomplete_recovery(outcome).await;
                }
            }
            // The session's receive loop ended: a dropped transport.
            // Unless a stop is in progress, run Disconnect handlers and
            // reconnect with the declared backoff. An aborted pump (the
            // session stop API) never reaches this point.
            if *client.inner.stopping.lock().await {
                return;
            }
            // The phase decision and the resource removal are one
            // critical section under the flags lock, bound to the
            // generation this pump was installed for. A termination
            // before the connect/reconnect commit is recorded
            // against that generation for the commit to refuse,
            // never discarded; a termination after the commit
            // schedules reconnection bound to the same generation,
            // so a later stop invalidates the scheduled task. A
            // stale pump from a superseded generation does nothing.
            let (ping, session) = {
                let mut flags = client.inner.flags.lock().await;
                if flags.generation != generation {
                    return;
                }
                match flags.phase {
                    Phase::Connected | Phase::Initialized => {
                        flags.phase = Phase::Reconnecting;
                    }
                    Phase::Connecting | Phase::Reconnecting => {
                        flags.transport_dead_generation = Some(generation);
                        return;
                    }
                    Phase::Disconnected | Phase::ReauthRequired => return,
                }
                let ping = client
                    .inner
                    .ping
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take();
                let session = client.inner.session.lock().await.take();
                (ping, session)
            };
            if let Some(ping) = ping {
                ping.abort();
            }
            if let Some(session) = session {
                session.stop().await;
            }
            client
                .inner
                .dispatcher
                .lock()
                .await
                .dispatch_lifecycle(HandlerKind::Disconnect);
            let reconnect_client = client.clone();
            let task = tokio::spawn(async move {
                if let Ok(outcome) = reconnect_client.reconnect_scheduled(generation).await {
                    // Recovery that stopped at its round bound
                    // resumes here, bounded, instead of waiting for
                    // unrelated live traffic to notice the gap.
                    let _ = reconnect_client
                        .resume_incomplete_recovery(outcome.recovered)
                        .await;
                }
            });
            *client
                .inner
                .reconnect_task
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(task);
        });
        if let Some(old) = self
            .inner
            .pump
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(pump)
        {
            old.abort();
        }
    }
}

/// The reconnect backoff loop, generic over one attempt so offline
/// tests drive it with a fake transport: declared schedule, declared
/// attempt limit, terminal auth failure outside the loop, and a clean
/// stop during backoff.
async fn run_reconnect_loop<F, Fut>(
    policy: ReconnectPolicy,
    stopping: &Mutex<bool>,
    stop_notify: &Notify,
    mut attempt: F,
) -> Result<(u32, UpdatesOutcome), ClientError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<UpdatesOutcome, ClientError>>,
{
    let mut last_error = None;
    for attempt_no in 1..=policy.max_attempts {
        let delay = policy
            .delay_for_attempt(attempt_no)
            .expect("attempt within the declared limit");
        if !delay.is_zero() {
            // Register for the stop signal before checking the flag:
            // a stop that landed during the previous attempt notified
            // waiters that did not exist yet, and checking only after
            // the sleep would hold the reconnect owner for the full
            // declared delay. Enable-then-check, the same order the
            // session receive loop uses.
            let notified = stop_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if *stopping.lock().await {
                return Err(ClientError::ReconnectStopped);
            }
            tokio::select! {
                () = tokio::time::sleep(delay) => {}
                () = &mut notified => {
                    if *stopping.lock().await {
                        return Err(ClientError::ReconnectStopped);
                    }
                }
            }
        }
        if *stopping.lock().await {
            return Err(ClientError::ReconnectStopped);
        }
        match attempt().await {
            Ok(recovered) => return Ok((attempt_no, recovered)),
            Err(ClientError::Session(error)) if is_terminal_auth_error(&error) => {
                return Err(ClientError::ReauthRequired(error.to_string()));
            }
            Err(error) => last_error = Some(error),
        }
    }
    let _ = last_error;
    Err(ClientError::ReconnectExhausted {
        attempts: policy.max_attempts,
    })
}

/// The difference request that closes a gap on `channel_id`'s stream,
/// from its confirmed state.
fn difference_request(channel_id: i64, state: &UpdateState) -> DifferenceRequest {
    if channel_id == 0 {
        DifferenceRequest::Common {
            pts: state.pts.unwrap_or(0),
            qts: state.qts.unwrap_or(-1),
            date: state.date.unwrap_or(0),
        }
    } else {
        DifferenceRequest::Channel {
            channel_id,
            pts: state.pts.unwrap_or(0),
        }
    }
}

/// The difference request for a gap, from the confirmed state. Only
/// when no date is confirmed does the container date stand in,
/// exactly Kurigram's short-message path, which sends updates.date
/// with an older pts; finalization persists that same date, so
/// restart recovery uses it too, never date=0.
/// The later of two optional container dates; dates never move
/// backwards.
/// Unpacks one pending container or held update; batches are handled
/// by the caller.
fn unpack_pending(
    pending: Pending,
) -> Result<(crate::updates::UnpackedUpdates, Option<Vec<u8>>), ClientError> {
    match pending {
        Pending::Body(body) => {
            let unpacked =
                unpack(&body).map_err(|error| ClientError::MalformedUpdates(error.to_string()))?;
            Ok((unpacked, Some(body)))
        }
        Pending::Update(incoming) => Ok((
            crate::updates::UnpackedUpdates {
                updates: vec![incoming],
                ..crate::updates::UnpackedUpdates::default()
            },
            None,
        )),
        Pending::Batch(_) => unreachable!("batch handled above"),
    }
}

fn max_date(have: Option<i32>, date: Option<i32>) -> Option<i32> {
    match (have, date) {
        (Some(have), Some(date)) => Some(have.max(date)),
        (have, date) => date.or(have),
    }
}

/// The channel difference an `UpdateChannelTooLong` signal needs
/// when the gap path cannot see it: with a pts ahead of the stored
/// cursor the gap fetches, but with no pts, or no stored cursor to
/// compare against, the signal applied silently and the missed
/// channel updates were lost.
fn channel_too_long_request(
    incoming: &IncomingUpdate,
    before: &UpdateState,
) -> Option<DifferenceRequest> {
    (matches!(incoming.update, TlUpdate::UpdateChannelTooLong { .. })
        && (incoming.pts.is_none() || before.pts.is_none()))
    .then_some(DifferenceRequest::Channel {
        channel_id: incoming.channel_id,
        pts: before.pts.unwrap_or(0),
    })
}

/// Holds an update whose channel difference is already requested
/// in this container: the difference overlaps it, and dispatching
/// both copies would break at-most-once delivery. It retries
/// against the recovered cursor; a repeated signal is a duplicate.
/// Returns the update when it may proceed now.
fn hold_recovering(
    incoming: IncomingUpdate,
    recovering: &[i64],
    held: &mut Vec<Pending>,
    outcome: &mut UpdatesOutcome,
) -> Option<IncomingUpdate> {
    if !recovering.contains(&incoming.channel_id) {
        return Some(incoming);
    }
    if matches!(incoming.update, TlUpdate::UpdateChannelTooLong { .. }) {
        outcome.duplicates += 1;
    } else {
        held.push(Pending::Update(incoming));
    }
    None
}

/// Queues an explicit too-long difference and marks the channel
/// recovering so its later updates in this container hold.
fn queue_too_long_recovery(
    request: Option<DifferenceRequest>,
    channel_id: i64,
    recovering: &mut Vec<i64>,
    requests: &mut Vec<DifferenceRequest>,
) {
    if let Some(request) = request {
        recovering.push(channel_id);
        push_request(requests, request);
    }
}

/// Marks a gapped too-long signal's channel recovering, so its
/// later updates in this container hold for the same difference.
fn mark_gap_recovery(incoming: &IncomingUpdate, recovering: &mut Vec<i64>) {
    if matches!(incoming.update, TlUpdate::UpdateChannelTooLong { .. }) {
        recovering.push(incoming.channel_id);
    }
}

/// Queues a difference request once per container pass.
fn push_request(requests: &mut Vec<DifferenceRequest>, request: DifferenceRequest) {
    if !requests.contains(&request) {
        requests.push(request);
    }
}

fn gap_difference_request(
    channel_id: i64,
    before: &UpdateState,
    staged_date: Option<i32>,
) -> DifferenceRequest {
    let mut request = difference_request(channel_id, before);
    if before.date.is_none()
        && let DifferenceRequest::Common { date, .. } = &mut request
        && let Some(staged) = staged_date
    {
        *date = staged;
    }
    request
}

/// Drops cached decisions matching one confirmed member change. An
/// entry observed at or after `threshold_qts` already reflects the
/// change and survives a redelivery; an entry with no known qts, or
/// one observed before it, is stale and goes.
fn clear_member_entries(
    cache: &mut MemberCache,
    chat_id: i64,
    user_id: Option<i64>,
    scopes: &[MemberCacheScope],
    threshold_qts: Option<i32>,
) {
    cache
        .entries
        .retain(|(scope, entry_chat, entry_user), entry| {
            if !scopes.contains(scope) {
                return true;
            }
            if user_id.is_some_and(|user| user != *entry_user) {
                return true;
            }
            let chat_matches = match scope {
                MemberCacheScope::GlobalBan => entry_chat.is_none(),
                MemberCacheScope::Rank | MemberCacheScope::Mute => *entry_chat == Some(chat_id),
            };
            if !chat_matches {
                return true;
            }
            entry.observed_qts.is_some_and(|observed| {
                threshold_qts.is_some_and(|threshold| observed >= threshold)
            })
        });
}

/// Applies one confirmed update to the member cache, before handler
/// delivery. Chat-member changes invalidate the affected rank, mute
/// and global-ban decisions; unrelated updates touch nothing. The
/// account-admin filter fact follows the account's own new status,
/// guarded by qts/version so a redelivered or out-of-order older
/// change cannot flip a newer fact back.
fn apply_member_cache_update(
    dispatcher: &mut Dispatcher,
    cache: &mut MemberCache,
    update: &TlUpdate,
    outcome: &mut UpdatesOutcome,
) {
    if apply_participant_member_update(dispatcher, cache, update, outcome) {
        return;
    }
    if apply_legacy_member_update(dispatcher, cache, update, outcome) {
        return;
    }
    match update {
        TlUpdate::UpdateChatParticipants { participants } => {
            apply_chat_participants_update(dispatcher, cache, participants, outcome);
        }
        TlUpdate::UpdateChatDefaultBannedRights { peer, .. } => {
            // Default rights decide muting for every non-admin member,
            // so every cached mute decision in the chat is stale.
            let chat_id = get_peer_id(peer);
            let scopes = vec![MemberCacheScope::Mute];
            clear_member_entries(cache, chat_id, None, &scopes, None);
            outcome
                .member_cache_invalidations
                .push(MemberCacheInvalidation {
                    chat_id,
                    user_id: None,
                    actor_id: None,
                    date: None,
                    qts: None,
                    old_status: None,
                    new_status: None,
                    scopes,
                });
        }
        _ => {}
    }
}

/// The modern participant update: old/new/actor with a confirming qts.
fn apply_participant_member_update(
    dispatcher: &mut Dispatcher,
    cache: &mut MemberCache,
    update: &TlUpdate,
    outcome: &mut UpdatesOutcome,
) -> bool {
    let Some(view) = chat_member_view_of(update) else {
        return false;
    };
    let scopes = vec![
        MemberCacheScope::Rank,
        MemberCacheScope::Mute,
        MemberCacheScope::GlobalBan,
    ];
    // The capacity-reset floor counts as the last qts: a guard
    // evicted by the reset must not let a redelivered pre-reset
    // update flip the account-admin fact back.
    let last_qts = match (
        cache
            .last_participant_qts
            .get(&(view.chat_id, view.user_id))
            .copied(),
        cache.participant_qts_floor,
    ) {
        (Some(known), Some(floor)) => Some(known.max(floor)),
        (known, floor) => known.or(floor),
    };
    let threshold = last_qts.map_or(view.qts, |last| last.max(view.qts));
    clear_member_entries(
        cache,
        view.chat_id,
        Some(view.user_id),
        &scopes,
        Some(threshold),
    );
    if dispatcher.context.me_id == Some(view.user_id) && last_qts.is_none_or(|last| view.qts > last)
    {
        note_membership(
            &mut dispatcher.context.admin_chat_ids,
            view.chat_id,
            matches!(view.new_status, Some("admin" | "creator")),
        );
    }
    cache.note_participant_qts(view.chat_id, view.user_id, view.qts);
    outcome
        .member_cache_invalidations
        .push(MemberCacheInvalidation {
            chat_id: view.chat_id,
            user_id: Some(view.user_id),
            actor_id: Some(view.actor_id),
            date: Some(view.date),
            qts: Some(view.qts),
            old_status: view.old_status,
            new_status: view.new_status,
            scopes,
        });
    true
}

/// One legacy basic-group participant change, extracted with the
/// fields it actually carries.
struct LegacyMemberChange {
    chat_id: i64,
    user_id: i64,
    actor_id: Option<i64>,
    date: Option<i32>,
    version: i32,
    new_status: Option<&'static str>,
    scopes: Vec<MemberCacheScope>,
    admin: Option<bool>,
}

fn all_member_scopes() -> Vec<MemberCacheScope> {
    vec![
        MemberCacheScope::Rank,
        MemberCacheScope::Mute,
        MemberCacheScope::GlobalBan,
    ]
}

/// Legacy basic-group participant updates carry a version instead of
/// qts; they prove the same membership changes, so they invalidate
/// the same decisions.
fn legacy_member_change(update: &TlUpdate) -> Option<LegacyMemberChange> {
    Some(match update {
        TlUpdate::UpdateChatParticipantAdd {
            chat_id,
            user_id,
            inviter_id,
            date,
            version,
        } => LegacyMemberChange {
            chat_id: chat_id.saturating_neg(),
            user_id: *user_id,
            actor_id: Some(*inviter_id),
            date: Some(*date),
            version: *version,
            new_status: Some("member"),
            scopes: all_member_scopes(),
            admin: Some(false),
        },
        TlUpdate::UpdateChatParticipantDelete {
            chat_id,
            user_id,
            version,
        } => LegacyMemberChange {
            chat_id: chat_id.saturating_neg(),
            user_id: *user_id,
            actor_id: None,
            date: None,
            version: *version,
            new_status: Some("left"),
            scopes: all_member_scopes(),
            admin: Some(false),
        },
        TlUpdate::UpdateChatParticipantAdmin {
            chat_id,
            user_id,
            is_admin,
            version,
        } => LegacyMemberChange {
            chat_id: chat_id.saturating_neg(),
            user_id: *user_id,
            actor_id: None,
            date: None,
            version: *version,
            new_status: Some(if *is_admin { "admin" } else { "member" }),
            scopes: all_member_scopes(),
            admin: Some(*is_admin),
        },
        TlUpdate::UpdateChatParticipantRank {
            chat_id,
            user_id,
            version,
            ..
        } => LegacyMemberChange {
            chat_id: chat_id.saturating_neg(),
            user_id: *user_id,
            actor_id: None,
            date: None,
            version: *version,
            new_status: None,
            scopes: vec![MemberCacheScope::Rank],
            admin: None,
        },
        _ => return None,
    })
}

fn apply_legacy_member_update(
    dispatcher: &mut Dispatcher,
    cache: &mut MemberCache,
    update: &TlUpdate,
    outcome: &mut UpdatesOutcome,
) -> bool {
    let Some(change) = legacy_member_change(update) else {
        return false;
    };
    clear_member_entries(
        cache,
        change.chat_id,
        Some(change.user_id),
        &change.scopes,
        None,
    );
    if let Some(admin) = change.admin
        && dispatcher.context.me_id == Some(change.user_id)
        && cache
            .legacy_version(change.chat_id)
            .is_none_or(|last| change.version > last)
    {
        note_membership(
            &mut dispatcher.context.admin_chat_ids,
            change.chat_id,
            admin,
        );
    }
    cache.note_legacy_version(dispatcher, change.chat_id, change.version);
    outcome
        .member_cache_invalidations
        .push(MemberCacheInvalidation {
            chat_id: change.chat_id,
            user_id: Some(change.user_id),
            actor_id: change.actor_id,
            date: change.date,
            qts: None,
            old_status: None,
            new_status: change.new_status,
            scopes: change.scopes,
        });
    true
}

/// A full participant list: every rank/mute decision in the chat is
/// stale, and the account-admin fact follows the account's own entry.
fn apply_chat_participants_update(
    dispatcher: &mut Dispatcher,
    cache: &mut MemberCache,
    participants: &mgngram_tl::generated::types::ChatParticipants,
    outcome: &mut UpdatesOutcome,
) {
    use mgngram_tl::generated::types::ChatParticipant as CP;
    use mgngram_tl::generated::types::ChatParticipants as P;
    let (chat_id, version, self_admin) = match participants {
        P::ChatParticipants {
            chat_id,
            participants,
            version,
        } => {
            let self_admin = dispatcher.context.me_id.map(|me_id| {
                participants.iter().any(|participant| {
                    matches!(
                        &**participant,
                        CP::ChatParticipantAdmin { user_id, .. }
                            | CP::ChatParticipantCreator { user_id, .. }
                            if *user_id == me_id
                    )
                })
            });
            (chat_id.saturating_neg(), Some(*version), self_admin)
        }
        P::ChatParticipantsForbidden {
            chat_id,
            self_participant,
        } => {
            let self_admin = dispatcher.context.me_id.map(|_| {
                matches!(
                    self_participant.as_deref(),
                    Some(CP::ChatParticipantAdmin { .. } | CP::ChatParticipantCreator { .. })
                )
            });
            // The forbidden form carries no version; forbidden proves
            // the account no longer administers the chat, so its
            // admin fact is cleared without a version guard.
            (chat_id.saturating_neg(), None, self_admin)
        }
    };
    let scopes = vec![MemberCacheScope::Rank, MemberCacheScope::Mute];
    clear_member_entries(cache, chat_id, None, &scopes, None);
    if let Some(admin) = self_admin
        && version.is_none_or(|version| {
            cache
                .legacy_version(chat_id)
                .is_none_or(|last| version > last)
        })
    {
        note_membership(&mut dispatcher.context.admin_chat_ids, chat_id, admin);
    }
    if let Some(version) = version {
        cache.note_legacy_version(dispatcher, chat_id, version);
    }
    outcome
        .member_cache_invalidations
        .push(MemberCacheInvalidation {
            chat_id,
            user_id: None,
            actor_id: None,
            date: None,
            qts: None,
            old_status: None,
            new_status: None,
            scopes,
        });
}

/// Caches container peers, reporting a write failure in the outcome
/// instead of failing the container: delivery continues in order and
/// the missing peers are compensated on the next container or catch-up
/// that carries them.
fn cache_peers_reported<S: Storage>(
    storage: &mut S,
    dispatcher: &mut Dispatcher,
    users: &[User],
    chats: &[Chat],
    outcome: &mut UpdatesOutcome,
) {
    if let Err(error) = cache_peers(storage, dispatcher, users, chats) {
        outcome.peer_cache_errors.push(error.to_string());
    }
}

/// Caches container peers into storage and the filter context, mirroring
/// Kurigram's `fetch_peers`. Returns whether any peer was `min` (skipped,
/// because its access hash is not trustworthy for resolving).
fn cache_peers<S: Storage>(
    storage: &mut S,
    dispatcher: &mut Dispatcher,
    users: &[User],
    chats: &[Chat],
) -> Result<bool, ClientError> {
    let mut is_min = false;
    let mut records: Vec<PeerRecord> = Vec::new();
    for user in users {
        let (record, min) = user_peer_record(dispatcher, user);
        is_min |= min;
        records.extend(record);
    }
    for chat in chats {
        let (record, min) = chat_peer_record(dispatcher, chat);
        is_min |= min;
        records.extend(record);
    }
    if !records.is_empty() {
        storage.update_peers(&records)?;
    }
    Ok(is_min)
}

/// One user as a cache record, plus whether it was `min` and skipped.
fn user_peer_record(dispatcher: &mut Dispatcher, user: &User) -> (Option<PeerRecord>, bool) {
    let User::User {
        min,
        bot,
        id,
        access_hash,
        username,
        phone,
        usernames,
        ..
    } = user
    else {
        return (None, false);
    };
    if *min {
        return (None, true);
    }
    if *bot {
        dispatcher.context.bot_ids.insert(*id);
    }
    (
        Some(PeerRecord {
            id: *id,
            // A missing access hash is stored as 0, the cache's
            // "unknown" value; resolving such a peer fails by name
            // instead of inventing a hash.
            access_hash: access_hash.unwrap_or(0),
            peer_type: if *bot { "bot" } else { "user" }.to_owned(),
            phone_number: phone.clone(),
            usernames: peer_usernames(username.as_deref(), usernames.as_deref()),
        }),
        false,
    )
}

/// One chat as a cache record, plus whether it was `min` and skipped.
fn chat_peer_record(dispatcher: &mut Dispatcher, chat: &Chat) -> (Option<PeerRecord>, bool) {
    let record = match chat {
        Chat::ChatEmpty { .. } => None,
        Chat::Chat {
            creator,
            left,
            id,
            admin_rights,
            ..
        } => {
            note_admin(
                dispatcher,
                id.saturating_neg(),
                *creator || admin_rights.is_some(),
                *left,
            );
            Some(group_record(id.saturating_neg()))
        }
        Chat::ChatForbidden { id, .. } => {
            // A forbidden chat proves the account no longer administers
            // it; the stale admin fact must not survive the container.
            note_admin(dispatcher, id.saturating_neg(), false, true);
            Some(group_record(id.saturating_neg()))
        }
        Chat::Channel { .. } => return channel_peer_record(dispatcher, chat),
        Chat::ChannelForbidden {
            broadcast,
            id,
            access_hash,
            ..
        } => {
            let peer_id = ZERO_CHANNEL_ID.saturating_sub(*id);
            note_admin(dispatcher, peer_id, false, true);
            // A forbidden supergroup is still a supergroup for
            // filters (issue #26 item 11); a forbidden broadcast
            // channel clears any stale supergroup fact.
            note_membership(
                &mut dispatcher.context.supergroup_chat_ids,
                peer_id,
                !*broadcast,
            );
            Some(PeerRecord {
                id: peer_id,
                access_hash: *access_hash,
                peer_type: if *broadcast { "channel" } else { "supergroup" }.to_owned(),
                phone_number: None,
                usernames: Vec::new(),
            })
        }
        Chat::Community {
            creator,
            left,
            min,
            id,
            access_hash,
            admin_rights,
            ..
        } => {
            if *min {
                return (None, true);
            }
            let peer_id = ZERO_CHANNEL_ID.saturating_sub(*id);
            note_admin(
                dispatcher,
                peer_id,
                *creator || admin_rights.is_some(),
                *left,
            );
            Some(PeerRecord {
                id: peer_id,
                access_hash: access_hash.unwrap_or(0),
                peer_type: "community".to_owned(),
                phone_number: None,
                usernames: Vec::new(),
            })
        }
        Chat::CommunityForbidden {
            id, access_hash, ..
        } => {
            note_admin(dispatcher, ZERO_CHANNEL_ID.saturating_sub(*id), false, true);
            Some(PeerRecord {
                id: ZERO_CHANNEL_ID.saturating_sub(*id),
                access_hash: access_hash.unwrap_or(0),
                peer_type: "community".to_owned(),
                phone_number: None,
                usernames: Vec::new(),
            })
        }
    };
    (record, false)
}

/// One channel as a cache record, plus whether it was `min` and skipped.
fn channel_peer_record(dispatcher: &mut Dispatcher, chat: &Chat) -> (Option<PeerRecord>, bool) {
    let Chat::Channel {
        creator,
        left,
        broadcast,
        megagroup,
        min,
        forum,
        monoforum,
        id,
        access_hash,
        username,
        usernames,
        admin_rights,
        ..
    } = chat
    else {
        return (None, false);
    };
    if *min {
        return (None, true);
    }
    let peer_id = ZERO_CHANNEL_ID.saturating_sub(*id);
    // Kurigram's order: direct, channel, forum, supergroup.
    let peer_type = if *monoforum {
        "direct"
    } else if *broadcast {
        "channel"
    } else if *forum {
        "forum"
    } else {
        "supergroup"
    };
    // Memberships follow the full peer's current flags both ways: a
    // flag that cleared removes the id, so filters never keep passing
    // on stale container facts.
    note_membership(&mut dispatcher.context.direct_chat_ids, peer_id, *monoforum);
    note_membership(&mut dispatcher.context.forum_chat_ids, peer_id, *forum);
    note_membership(
        &mut dispatcher.context.supergroup_chat_ids,
        peer_id,
        *megagroup,
    );
    note_admin(
        dispatcher,
        peer_id,
        *creator || admin_rights.is_some(),
        *left,
    );
    (
        Some(PeerRecord {
            id: peer_id,
            access_hash: access_hash.unwrap_or(0),
            peer_type: peer_type.to_owned(),
            phone_number: None,
            usernames: peer_usernames(username.as_deref(), usernames.as_deref()),
        }),
        false,
    )
}

fn group_record(id: i64) -> PeerRecord {
    PeerRecord {
        id,
        access_hash: 0,
        peer_type: "group".to_owned(),
        phone_number: None,
        usernames: Vec::new(),
    }
}

/// Records or clears "the account administers this chat" from what the
/// container itself proves: creator flag or admin rights, unless left.
fn note_admin(dispatcher: &mut Dispatcher, chat_id: i64, administers: bool, left: bool) {
    // A full peer reporting no rights clears membership too, not only
    // leaving: fresh container data wins over the cached fact.
    note_membership(
        &mut dispatcher.context.admin_chat_ids,
        chat_id,
        administers && !left,
    );
}

/// Inserts or removes `id` so the set always matches the latest full
/// peer the container carried.
fn note_membership(set: &mut BoundedIdSet, id: i64, member: bool) {
    if member {
        set.insert(id);
    } else {
        set.remove(&id);
    }
}

/// Lowercased usernames, Kurigram's rule: the single username when set,
/// else the usernames list.
fn peer_usernames(
    username: Option<&str>,
    usernames: Option<&[Box<mgngram_tl::generated::types::Username>]>,
) -> Vec<String> {
    if let Some(username) = username {
        return vec![username.to_lowercase()];
    }
    usernames
        .unwrap_or_default()
        .iter()
        .map(|entry| match &**entry {
            mgngram_tl::generated::types::Username::Username { username, .. } => {
                username.to_lowercase()
            }
        })
        .collect()
}

/// What one common-difference answer means: batches to process and the
/// next request position when the answer is a slice or too-long.
struct DifferenceStep {
    batches: Vec<DifferenceBatch>,
    next: Option<(i32, i32, i32)>,
    /// The answer made no progress while more was expected: the
    /// fetch stops, but recovery is unfinished, never complete.
    stalled: bool,
}

/// Converts an `updates.Difference` answer, mirroring Kurigram's
/// `recover_gaps` handling of each constructor. Pure, so the conversion
/// is tested offline with built answers; the live fetch only invokes.
fn common_difference_step(
    diff: updates_types::Difference,
    request: (i32, i32, i32),
) -> DifferenceStep {
    let (start_pts, confirmed_qts, start_date) = request;
    match diff {
        updates_types::Difference::DifferenceEmpty { date, seq } => DifferenceStep {
            batches: vec![DifferenceBatch::Advance {
                state: UpdateState {
                    id: 0,
                    pts: None,
                    qts: None,
                    date: Some(date),
                    seq: Some(seq),
                },
                updates: Vec::new(),
                users: Vec::new(),
                chats: Vec::new(),
            }],
            next: None,
            stalled: false,
        },
        updates_types::Difference::DifferenceTooLong { pts } => DifferenceStep {
            batches: vec![DifferenceBatch::Advance {
                state: UpdateState {
                    id: 0,
                    pts: Some(pts),
                    ..UpdateState::default()
                },
                updates: Vec::new(),
                users: Vec::new(),
                chats: Vec::new(),
            }],
            // Kurigram adopts the new pts and fetches again from it;
            // at or behind the start that fetch made no progress and
            // repeating it only burns redundant RPCs.
            next: (pts > start_pts).then_some((pts, confirmed_qts, start_date)),
            stalled: pts <= start_pts,
        },
        updates_types::Difference::Difference {
            new_messages,
            new_encrypted_messages,
            other_updates,
            chats,
            users,
            state,
            ..
        } => DifferenceStep {
            batches: vec![common_difference_batch(
                &state,
                new_messages,
                new_encrypted_messages,
                other_updates,
                users,
                chats,
            )],
            next: None,
            stalled: false,
        },
        updates_types::Difference::DifferenceSlice {
            new_messages,
            new_encrypted_messages,
            other_updates,
            chats,
            users,
            intermediate_state,
            ..
        } => {
            let updates_types::State::State { pts, qts, date, .. } = *intermediate_state;
            DifferenceStep {
                batches: vec![common_difference_batch(
                    &intermediate_state,
                    new_messages,
                    new_encrypted_messages,
                    other_updates,
                    users,
                    chats,
                )],
                // No progress on either counter: Kurigram breaks
                // instead of looping. A qts-only slice still advanced.
                next: (pts > start_pts || qts > confirmed_qts).then_some((pts, qts, date)),
                stalled: pts <= start_pts && qts <= confirmed_qts,
            }
        }
    }
}

/// One common-difference batch from the answer's confirmed state.
#[allow(clippy::vec_box)] // The generated TL types box vector elements.
fn common_difference_batch(
    state: &updates_types::State,
    new_messages: Vec<Box<mgngram_tl::generated::types::Message>>,
    new_encrypted_messages: Vec<Box<mgngram_tl::generated::types::EncryptedMessage>>,
    other_updates: Vec<Box<TlUpdate>>,
    users: Vec<Box<User>>,
    chats: Vec<Box<Chat>>,
) -> DifferenceBatch {
    let updates_types::State::State {
        pts,
        qts,
        date,
        seq,
        ..
    } = *state;
    difference_batch(
        UpdateState {
            id: 0,
            pts: Some(pts),
            qts: Some(qts),
            date: Some(date),
            seq: Some(seq),
        },
        new_messages,
        new_encrypted_messages,
        other_updates,
        users,
        chats,
        false,
    )
}

/// What one channel-difference answer means.
struct ChannelDifferenceStep {
    batches: Vec<DifferenceBatch>,
    next_pts: Option<i32>,
    /// The answer made no progress while more was expected: the
    /// fetch stops, but recovery is unfinished, never complete.
    stalled: bool,
}

/// Converts an `updates.ChannelDifference` answer for `channel_id`.
fn channel_difference_step(
    diff: updates_types::ChannelDifference,
    channel_id: i64,
    start_pts: i32,
) -> Result<ChannelDifferenceStep, ClientError> {
    let id = stream_id(channel_id);
    match diff {
        updates_types::ChannelDifference::ChannelDifferenceEmpty { pts, .. } => {
            Ok(ChannelDifferenceStep {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id,
                        pts: Some(pts),
                        ..UpdateState::default()
                    },
                    updates: Vec::new(),
                    users: Vec::new(),
                    chats: Vec::new(),
                }],
                next_pts: None,
                stalled: false,
            })
        }
        updates_types::ChannelDifference::ChannelDifferenceTooLong {
            dialog,
            messages,
            chats,
            users,
            ..
        } => {
            let pts = match *dialog {
                mgngram_tl::generated::types::Dialog::Dialog { pts, .. } => pts,
                mgngram_tl::generated::types::Dialog::DialogFolder { .. }
                | mgngram_tl::generated::types::Dialog::DialogCommunity { .. } => None,
            }
            .ok_or(ClientError::MalformedUpdates(
                "channel difference too long without dialog pts".to_owned(),
            ))?;
            Ok(ChannelDifferenceStep {
                batches: vec![difference_batch(
                    UpdateState {
                        id,
                        pts: Some(pts),
                        ..UpdateState::default()
                    },
                    messages,
                    Vec::new(),
                    Vec::new(),
                    users,
                    chats,
                    true,
                )],
                // Kurigram adopts the dialog pts and fetches again,
                // unless it made no progress past the request.
                next_pts: (pts > start_pts).then_some(pts),
                stalled: pts <= start_pts,
            })
        }
        updates_types::ChannelDifference::ChannelDifference {
            r#final,
            pts,
            new_messages,
            other_updates,
            chats,
            users,
            ..
        } => Ok(ChannelDifferenceStep {
            batches: vec![difference_batch(
                UpdateState {
                    id,
                    pts: Some(pts),
                    ..UpdateState::default()
                },
                new_messages,
                Vec::new(),
                other_updates,
                users,
                chats,
                true,
            )],
            next_pts: (!r#final && pts > start_pts).then_some(pts),
            stalled: !r#final && pts <= start_pts,
        }),
    }
}

/// Builds one Advance batch: new messages first, then other updates, in
/// Kurigram's `recover_gaps` order. Messages are wrapped as new-message
/// updates carrying the batch's confirmed pts with a zero count, so no
/// counter is invented per message.
#[allow(clippy::vec_box)] // The generated TL types box vector elements.
fn difference_batch(
    state: UpdateState,
    new_messages: Vec<Box<mgngram_tl::generated::types::Message>>,
    new_encrypted_messages: Vec<Box<mgngram_tl::generated::types::EncryptedMessage>>,
    other_updates: Vec<Box<TlUpdate>>,
    users: Vec<Box<User>>,
    chats: Vec<Box<Chat>>,
    channel: bool,
) -> DifferenceBatch {
    let pts = state.pts.unwrap_or(0);
    let mut updates: Vec<TlUpdate> = new_messages
        .into_iter()
        .map(|message| {
            if channel {
                TlUpdate::UpdateNewChannelMessage {
                    message,
                    pts,
                    pts_count: 0,
                }
            } else {
                TlUpdate::UpdateNewMessage {
                    message,
                    pts,
                    pts_count: 0,
                }
            }
        })
        .collect();
    // Encrypted messages ride with the new messages, wrapped with the
    // batch's confirmed qts exactly as new messages carry its pts:
    // dropping them while the batch commits that qts would lose them
    // silently past the confirmed cursor.
    let qts = state.qts.unwrap_or(0);
    updates.extend(
        new_encrypted_messages
            .into_iter()
            .map(|message| TlUpdate::UpdateNewEncryptedMessage { message, qts }),
    );
    updates.extend(other_updates.into_iter().map(|update| *update));
    DifferenceBatch::Advance {
        state,
        updates,
        users: users.into_iter().map(|user| *user).collect(),
        chats: chats.into_iter().map(|chat| *chat).collect(),
    }
}

/// The live difference fetcher over the client's session, mirroring
/// Kurigram's `recover_gaps` invokes. Holds the client weakly so the
/// installed fetcher never keeps a dropped client alive.
struct LiveDifferenceFetcher<S: Storage> {
    inner: Weak<Inner<S>>,
}

impl<S: Storage + Send + 'static> LiveDifferenceFetcher<S> {
    fn client(&self) -> Result<Client<S>, ClientError> {
        self.inner
            .upgrade()
            .map(|inner| Client { inner })
            .ok_or(ClientError::ConnectionState("Client has been dropped"))
    }

    async fn fetch_common(
        &self,
        mut pts: i32,
        mut qts: i32,
        mut date: i32,
    ) -> Result<Vec<DifferenceBatch>, ClientError> {
        let client = self.client()?;
        let mut batches = Vec::new();
        let mut timestamp_retries = 0;
        for _slice in 0..MAX_DIFFERENCE_SLICES {
            let diff = client
                .invoke(&updates_fn::GetDifference {
                    pts,
                    pts_limit: None,
                    pts_total_limit: None,
                    date,
                    qts,
                    qts_limit: None,
                })
                .await;
            let diff = match diff {
                Ok(diff) => diff,
                Err(ClientError::Session(SessionError::Rpc { message, .. }))
                    if is_persistent_timestamp(&message) && timestamp_retries < 3 =>
                {
                    // Kurigram retries the same position; bounded here.
                    timestamp_retries += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let step = common_difference_step(diff, (pts, qts, date));
            batches.extend(step.batches);
            if let Some((p, q, d)) = step.next {
                pts = p;
                qts = q;
                date = d;
            } else {
                if step.stalled {
                    batches.push(DifferenceBatch::Continue {
                        request: DifferenceRequest::Common { pts, qts, date },
                    });
                }
                return Ok(batches);
            }
        }
        // Slice bound reached with more to come: hand the confirmed
        // continuation back instead of claiming recovery complete.
        batches.push(DifferenceBatch::Continue {
            request: DifferenceRequest::Common { pts, qts, date },
        });
        Ok(batches)
    }

    async fn fetch_channel(
        &self,
        channel_id: i64,
        mut pts: i32,
    ) -> Result<Vec<DifferenceBatch>, ClientError> {
        let client = self.client()?;
        let peer_id = ZERO_CHANNEL_ID.saturating_sub(channel_id);
        let access_hash = {
            let storage = client.inner.storage.lock().await;
            storage
                .get_peer_by_id(peer_id)?
                .map(|record| record.access_hash)
                .filter(|hash| *hash != 0)
                .ok_or(ClientError::PeerNotCached(peer_id))?
        };
        let mut batches = Vec::new();
        let mut timestamp_retries = 0;
        for _slice in 0..MAX_DIFFERENCE_SLICES {
            let diff = client
                .invoke(&updates_fn::GetChannelDifference {
                    force: false,
                    channel: Box::new(InputChannel::InputChannel {
                        channel_id,
                        access_hash,
                    }),
                    filter: Box::new(ChannelMessagesFilter::ChannelMessagesFilterEmpty),
                    pts,
                    // Kurigram's recover_gaps limit.
                    limit: 10000,
                })
                .await;
            let diff = match diff {
                Ok(diff) => diff,
                Err(ClientError::Session(SessionError::Rpc { message, .. }))
                    if is_channel_gone(&message) =>
                {
                    // Kurigram deletes the stream state for a channel
                    // the account can no longer read, so later updates
                    // start a fresh stream instead of gapping forever.
                    // Deletion is a terminal batch after any successful
                    // slices: deleting here would let processing those
                    // slices recreate the stream.
                    batches.push(DifferenceBatch::DeleteStream {
                        id: stream_id(channel_id),
                    });
                    return Ok(batches);
                }
                Err(ClientError::Session(SessionError::Rpc { message, .. }))
                    if is_persistent_timestamp(&message) && timestamp_retries < 3 =>
                {
                    timestamp_retries += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let step = channel_difference_step(diff, channel_id, pts)?;
            batches.extend(step.batches);
            if let Some(next_pts) = step.next_pts {
                pts = next_pts;
            } else {
                if step.stalled {
                    batches.push(DifferenceBatch::Continue {
                        request: DifferenceRequest::Channel { channel_id, pts },
                    });
                }
                return Ok(batches);
            }
        }
        batches.push(DifferenceBatch::Continue {
            request: DifferenceRequest::Channel { channel_id, pts },
        });
        Ok(batches)
    }

    async fn fetch_too_long(&self) -> Result<Vec<DifferenceBatch>, ClientError> {
        let client = self.client()?;
        let stored = client
            .inner
            .storage
            .lock()
            .await
            .get_update_states(Some(&[0]))?;
        if let Some((pts, qts, date)) = stored.into_iter().next().and_then(|state| {
            state
                .pts
                .map(|pts| (pts, state.qts.unwrap_or(0), state.date.unwrap_or(0)))
        }) {
            self.fetch_common(pts, qts, date).await
        } else {
            // No confirmed position to diff from: seed it from
            // getState, exactly what start does, and report the
            // state as confirmed with nothing to dispatch.
            let state = client.invoke(&updates_fn::GetState {}).await?;
            let updates_types::State::State {
                pts,
                qts,
                date,
                seq,
                ..
            } = state;
            Ok(vec![DifferenceBatch::Advance {
                state: UpdateState {
                    id: 0,
                    pts: Some(pts),
                    qts: Some(qts),
                    date: Some(date),
                    seq: Some(seq),
                },
                updates: Vec::new(),
                users: Vec::new(),
                chats: Vec::new(),
            }])
        }
    }
}

impl<S: Storage + Send + 'static> DifferenceFetcher for LiveDifferenceFetcher<S> {
    fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
        Box::pin(async move {
            match request {
                DifferenceRequest::Common { pts, qts, date } => {
                    self.fetch_common(pts, qts, date).await
                }
                DifferenceRequest::Channel { channel_id, pts } => {
                    self.fetch_channel(channel_id, pts).await
                }
                DifferenceRequest::TooLong => self.fetch_too_long().await,
            }
        })
    }
}

fn is_persistent_timestamp(message: &str) -> bool {
    message.starts_with("PERSISTENT_TIMESTAMP_OUTDATED")
        || message.starts_with("PERSISTENT_TIMESTAMP_INVALID")
}

fn is_channel_gone(message: &str) -> bool {
    message.starts_with("CHANNEL_PRIVATE") || message.starts_with("CHANNEL_INVALID")
}

/// Whether an already-applied difference cursor covers a batch
/// cursor: every field the batch carries is present and no newer in
/// the applied cursor. A batch carrying a field the applied cursor
/// lacks is never covered.
fn advance_state_dominates(applied: &UpdateState, batch: &UpdateState) -> bool {
    let mut any = false;
    for (applied_field, batch_field) in [
        (applied.pts, batch.pts),
        (applied.qts, batch.qts),
        (applied.seq, batch.seq),
    ] {
        if let Some(batch_value) = batch_field {
            any = true;
            if applied_field.is_none_or(|applied_value| applied_value < batch_value) {
                return false;
            }
        }
    }
    any
}

/// Folds one pending outcome into the running total. Gaps are the
/// caller's to clear per round; everything else accumulates, including
/// member-cache invalidations and compensation.
fn merge_outcome(total: &mut UpdatesOutcome, outcome: UpdatesOutcome) {
    total.handlers_ran += outcome.handlers_ran;
    total.duplicates += outcome.duplicates;
    total.handler_panics += outcome.handler_panics;
    total.peer_cache_errors.extend(outcome.peer_cache_errors);
    total.too_long |= outcome.too_long;
    total.gaps.extend(outcome.gaps);
    total
        .member_cache_invalidations
        .extend(outcome.member_cache_invalidations);
    total.member_cache_compensated |= outcome.member_cache_compensated;
}

/// The stream a difference request recovers: 0 for the common
/// stream (a too-long signal is the same stream's full difference),
/// the offset channel id for a channel stream.
fn difference_request_stream(request: &DifferenceRequest) -> i64 {
    match request {
        DifferenceRequest::Common { .. } | DifferenceRequest::TooLong => 0,
        DifferenceRequest::Channel { channel_id, .. } => stream_id(*channel_id),
    }
}

/// Whether completing `candidate` also completes `held`: the same
/// stream fetched from an earlier or equal position covers the
/// later request, and a too-long full difference covers the common
/// stream. A narrower fetch never covers a wider held request, so
/// a cursorless channel recovery survives a later-cursor fetch.
fn difference_request_covers(candidate: &DifferenceRequest, held: &DifferenceRequest) -> bool {
    match (candidate, held) {
        (
            DifferenceRequest::TooLong,
            DifferenceRequest::Common { .. } | DifferenceRequest::TooLong,
        ) => true,
        (
            DifferenceRequest::Common { pts: candidate, .. },
            DifferenceRequest::Common { pts: held, .. },
        ) => candidate <= held,
        (
            DifferenceRequest::Channel {
                channel_id: candidate_id,
                pts: candidate,
            },
            DifferenceRequest::Channel {
                channel_id: held_id,
                pts: held,
            },
        ) => candidate_id == held_id && candidate <= held,
        _ => false,
    }
}

/// Merges difference requests into `into`, one per stream, keeping
/// the widest request for that stream: a second request adds no
/// work the wider one does not already cover.
fn merge_difference_requests(
    into: &mut Vec<DifferenceRequest>,
    requests: impl IntoIterator<Item = DifferenceRequest>,
) {
    for request in requests {
        let stream = difference_request_stream(&request);
        match into
            .iter_mut()
            .find(|held| difference_request_stream(held) == stream)
        {
            Some(existing) => {
                if difference_request_covers(&request, existing)
                    && !difference_request_covers(existing, &request)
                {
                    *existing = request;
                }
            }
            None => into.push(request),
        }
    }
}

/// Whether a difference fetch failure is a terminal authentication
/// failure: it propagates to the caller instead of reporting
/// retryable incomplete recovery (issue #26).
fn is_terminal_fetch_error(error: &ClientError) -> bool {
    matches!(error, ClientError::Session(session) if is_terminal_auth_error(session))
}

/// Ping failure accounting for the zombie-transport guard: an I/O
/// error ends the session at once, two consecutive timeouts end it,
/// and any success resets the count. Other errors (a malformed pong)
/// neither prove the transport dead nor reset the timeout count.
#[derive(Default)]
struct PingHealth {
    consecutive_timeouts: u32,
}

impl PingHealth {
    /// Records one ping result; true when the session must stop so
    /// the updates pump triggers Disconnect and reconnection.
    fn observe(&mut self, result: &Result<(), SessionError>) -> bool {
        match result {
            Ok(()) => {
                self.consecutive_timeouts = 0;
                false
            }
            Err(SessionError::Io(_)) => true,
            Err(SessionError::Timeout) => {
                self.consecutive_timeouts += 1;
                self.consecutive_timeouts >= 2
            }
            Err(_) => false,
        }
    }
}

/// Dispatches one update with handler-panic isolation: a panicking
/// callback is caught, counted, and routed to error handlers; it stops
/// only the remaining groups of this update, never the client.
fn dispatch_isolated(
    dispatcher: &mut Dispatcher,
    update: mgngram_tl::generated::types::Update,
    outcome: &mut UpdatesOutcome,
) {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        dispatcher.dispatch_update(update)
    })) {
        Ok(ran) => outcome.handlers_ran += ran,
        Err(_panic) => {
            outcome.handler_panics += 1;
            dispatcher.dispatch_error(&crate::handlers::Event::Lifecycle);
        }
    }
}

/// Applies one incoming update to its stream under the streams and
/// storage locks: persists the confirmed state before returning the
/// update for dispatch (Kurigram's order), holds it on a gap, and
/// counts duplicates. Returns the update to dispatch, if accepted.
#[allow(clippy::too_many_arguments)]
fn apply_incoming_update<S: Storage>(
    streams: &mut HashMap<i64, StreamState>,
    storage: &mut S,
    incoming: IncomingUpdate,
    staged_date: Option<i32>,
    held: &mut Vec<Pending>,
    requests: &mut Vec<DifferenceRequest>,
    recovering_channels: &mut Vec<i64>,
    common_touched: &mut bool,
    outcome: &mut UpdatesOutcome,
) -> Result<Option<TlUpdate>, ClientError> {
    let id = stream_id(incoming.channel_id);
    let stream = load_stream(streams, &*storage, id)?;
    let before = stream.state;
    let channel_too_long = channel_too_long_request(&incoming, &before);
    match stream.apply(&incoming) {
        GapCheck::Applied => {
            let state = stream.state;
            if let Err(error) = storage.set_update_states(&[state]) {
                stream.state = before;
                return Err(ClientError::Storage(error));
            }
            if id == 0 {
                *common_touched = true;
            }
            queue_too_long_recovery(
                channel_too_long,
                incoming.channel_id,
                recovering_channels,
                requests,
            );
            Ok(Some(incoming.update))
        }
        GapCheck::Duplicate => {
            outcome.duplicates += 1;
            Ok(None)
        }
        GapCheck::Gap { have, got } => {
            outcome.gaps.push((id, have, got));
            let request = gap_difference_request(incoming.channel_id, &before, staged_date);
            push_request(requests, request);
            mark_gap_recovery(&incoming, recovering_channels);
            held.push(Pending::Update(incoming));
            Ok(None)
        }
    }
}

/// Saved seq/date, staged date, and an early outcome when the
/// container is a duplicate or seq-gapped.
type ContainerSeqGate = (
    (Option<i32>, Option<i32>),
    Option<i32>,
    Option<PendingOutcome>,
);

/// Container seq gates the batch; kept only when it applies
/// cleanly, so held updates are not dropped on redelivery. The
/// gate runs before peer caching: a duplicate container's chats
/// predate later changes and must not flip filter facts back.
/// The container date is staged separately: per-update writes and
/// gap requests keep the confirmed pre-batch date, and
/// finalization persists the staged date once the outcome is
/// known. Dropping short-form dates stored pts with date=None and
/// restart recovery sent `date=0` (`DATE_EMPTY` live). Returns the
/// saved seq/date, the staged date, and an early outcome when the
/// container is a duplicate or seq-gapped.
#[allow(clippy::too_many_arguments)]
fn container_seq_gate<S: Storage>(
    streams: &mut HashMap<i64, StreamState>,
    storage: &mut S,
    seq_start: Option<i32>,
    seq: Option<i32>,
    date: Option<i32>,
    update_count: usize,
    whole_body: Option<Vec<u8>>,
    outcome: &mut UpdatesOutcome,
) -> Result<ContainerSeqGate, ClientError> {
    let saved_seq_date = {
        let stream = load_stream(streams, &*storage, 0)?;
        (stream.state.seq, stream.state.date)
    };
    let staged_date = max_date(saved_seq_date.1, date);
    if let Some(early) = seq_gate(
        streams,
        &*storage,
        seq_start,
        seq,
        date,
        update_count,
        whole_body,
        outcome,
    )? {
        // Duplicate or seq-gapped: seq/pts stay unmoved, but the
        // container date still lands for restart recovery.
        persist_staged_date(
            streams,
            storage,
            saved_seq_date.1,
            saved_seq_date.1.or(staged_date),
        )?;
        return Ok((saved_seq_date, staged_date, Some(early)));
    }
    // Undo seq_gate's staged date; finalization persists it.
    if let Some(stream) = streams.get_mut(&0) {
        stream.state.date = saved_seq_date.1;
    }
    Ok((saved_seq_date, staged_date, None))
}

/// The container seq gate: `Some` early outcome when the batch is a
/// duplicate or gaps on seq, `None` when it may proceed.
#[allow(clippy::too_many_arguments)]
fn seq_gate<S: Storage>(
    streams: &mut HashMap<i64, StreamState>,
    storage: &S,
    seq_start: Option<i32>,
    seq: Option<i32>,
    date: Option<i32>,
    update_count: usize,
    whole_body: Option<Vec<u8>>,
    outcome: &mut UpdatesOutcome,
) -> Result<Option<PendingOutcome>, ClientError> {
    let (Some(seq_start), Some(seq)) = (seq_start, seq) else {
        // Short forms carry a date and no seq; the caller stages the
        // date and finalization persists it.
        return Ok(None);
    };
    let stream = load_stream(streams, storage, 0)?;
    match stream.apply_seq_range(seq_start, seq, date) {
        GapCheck::Applied => Ok(None),
        GapCheck::Duplicate => {
            outcome.duplicates += update_count;
            Ok(Some((std::mem::take(outcome), Vec::new(), Vec::new())))
        }
        GapCheck::Gap { have, got } => {
            outcome.gaps.push((0, have, got));
            let held = whole_body.map(Pending::Body).into_iter().collect();
            let request = gap_difference_request(0, &stream.state, date);
            Ok(Some((std::mem::take(outcome), held, vec![request])))
        }
    }
}

/// Seeds the common cursor from `updates.getState` at start, filling
/// only what storage lacks. A date-only row (a channel container
/// landed while start awaited getState) must not suppress seeding:
/// without pts, recovery skips the common stream entirely. A legacy
/// row with pts but no date gets the date filled, so recovery never
/// sends date=0. A confirmed cursor is otherwise preserved exactly:
/// advancing qts/seq to the newer getState answer would make
/// recovery skip undelivered updates. The in-memory stream merges
/// the same way, or the pump would keep tracking unseeded.
fn seed_common_cursor<S: Storage>(
    storage: &mut S,
    streams: &mut HashMap<i64, StreamState>,
    pts: i32,
    qts: i32,
    date: i32,
    seq: i32,
) -> Result<(), ClientError> {
    let existing = storage
        .get_update_states(Some(&[0]))?
        .into_iter()
        .next()
        .unwrap_or(UpdateState {
            id: 0,
            ..UpdateState::default()
        });
    // Only a cursor without pts is seeded whole from getState. With
    // pts confirmed, qts/seq are never advanced to the newer getState
    // answer (recovery would skip undelivered updates) and missing
    // qts/seq stay missing; only a missing date is filled, so
    // recovery never sends date=0.
    let merged = if existing.pts.is_none() {
        UpdateState {
            id: 0,
            pts: Some(pts),
            qts: existing.qts.or(Some(qts)),
            date: Some(existing.date.map_or(date, |have| have.max(date))),
            seq: existing.seq.or(Some(seq)),
        }
    } else {
        UpdateState {
            date: existing.date.or(Some(date)),
            ..existing
        }
    };
    if merged != existing {
        storage.set_update_states(&[merged])?;
    }
    if let Some(stream) = streams.get_mut(&0) {
        if stream.state.pts.is_none() {
            stream.state = merged;
        } else {
            stream.state.date = stream.state.date.or(merged.date);
        }
    }
    Ok(())
}

/// `skip_updates` cursor reset: the fresh `updates.getState` answer
/// overwrites the common cursor in storage and memory, and every
/// channel cursor is dropped, so the first live update after a
/// restart or reconnect applies instead of gap-fetching and
/// replaying everything missed while offline (issue #26 item 3).
/// A channel's next update re-establishes its cursor from itself.
/// Confirmed progress past the snapshot is never rolled back: a
/// live update delivered after the snapshot was taken stays
/// confirmed, or recovery would replay it.
fn skip_offline_cursor<S: Storage>(
    storage: &mut S,
    streams: &mut HashMap<i64, StreamState>,
    pts: i32,
    qts: i32,
    date: i32,
    seq: i32,
) -> Result<(), ClientError> {
    let stored = storage.get_update_states(None)?;
    let channel_ids: Vec<i64> = stored
        .iter()
        .map(|state| state.id)
        .filter(|id| *id != 0)
        .collect();
    if !channel_ids.is_empty() {
        storage.delete_update_states(&channel_ids)?;
    }
    let confirmed = stored.into_iter().find(|state| state.id == 0);
    let in_memory = streams.get(&0).map(|stream| stream.state);
    let newest = |field: fn(&UpdateState) -> Option<i32>| {
        [confirmed.as_ref(), in_memory.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(field)
            .max()
    };
    streams.retain(|id, _| *id == 0);
    let fresh = UpdateState {
        id: 0,
        pts: Some(newest(|state| state.pts).map_or(pts, |have| have.max(pts))),
        qts: Some(newest(|state| state.qts).map_or(qts, |have| have.max(qts))),
        date: Some(newest(|state| state.date).map_or(date, |have| have.max(date))),
        seq: Some(newest(|state| state.seq).map_or(seq, |have| have.max(seq))),
    };
    storage.set_update_states(&[fresh])?;
    streams.insert(0, StreamState::new(fresh));
    Ok(())
}

/// Persists a staged container date beside the unmoved common cursor,
/// rolling the cached date back to the last persisted one when the
/// write fails, so an uncommitted date never leaks into later writes.
fn persist_staged_date<S: Storage>(
    streams: &mut HashMap<i64, StreamState>,
    storage: &mut S,
    saved_date: Option<i32>,
    staged_date: Option<i32>,
) -> Result<(), ClientError> {
    if staged_date == saved_date {
        return Ok(());
    }
    let stream = load_stream(streams, &*storage, 0)?;
    stream.state.date = staged_date;
    let state = stream.state;
    if let Err(error) = storage.set_update_states(&[state]) {
        stream.state.date = saved_date;
        return Err(ClientError::Storage(error));
    }
    Ok(())
}

/// Keeps or rolls back the container seq after a batch: a gapped batch
/// must not advance seq past held updates, in memory or in storage.
/// The staged container date is persisted either way (monotonic,
/// beside whatever pts is confirmed), so recovery after a restart
/// always has a date; a failed write rolls the cached date back to
/// the last persisted one.
fn finalize_seq<S: Storage>(
    streams: &mut HashMap<i64, StreamState>,
    storage: &mut S,
    outcome: &UpdatesOutcome,
    saved_seq_date: (Option<i32>, Option<i32>),
    staged_date: Option<i32>,
    had_seq_or_date: bool,
    common_touched: bool,
) -> Result<(), ClientError> {
    if !outcome.gaps.is_empty() {
        // Across a gap the confirmed date is retained (acceptance:
        // requests never start from unconfirmed state, retries
        // included); the container date only fills a missing one, so
        // restart recovery still never sends date=0.
        let staged_date = saved_seq_date.1.or(staged_date);
        if let Some(stream) = streams.get_mut(&0) {
            stream.state.seq = saved_seq_date.0;
        }
        if common_touched {
            // The seq rollback and the staged date must reach storage
            // together, or a restart would resume past the held
            // updates or without a date.
            let stream = load_stream(streams, &*storage, 0)?;
            stream.state.date = staged_date;
            let state = stream.state;
            if let Err(error) = storage.set_update_states(&[state]) {
                stream.state.date = saved_seq_date.1;
                return Err(ClientError::Storage(error));
            }
        } else {
            persist_staged_date(streams, storage, saved_seq_date.1, staged_date)?;
        }
    } else if had_seq_or_date && (!common_touched || staged_date != saved_seq_date.1) {
        // Seq/date advanced with no common update to carry them, or
        // the per-update writes carried the pre-batch date and the
        // container date still has to land.
        persist_staged_date(streams, storage, saved_seq_date.1, staged_date)?;
        if !common_touched && staged_date == saved_seq_date.1 {
            // Seq advanced alone; persist it.
            let stream = load_stream(streams, &*storage, 0)?;
            let state = stream.state;
            storage.set_update_states(&[state])?;
        }
    }
    Ok(())
}

/// Loads a stream's persisted state on first use, so gap tracking resumes
/// where the stored session left off instead of restarting from nothing.
fn load_stream<'a>(
    streams: &'a mut HashMap<i64, StreamState>,
    storage: &impl Storage,
    id: i64,
) -> Result<&'a mut StreamState, ClientError> {
    if let std::collections::hash_map::Entry::Vacant(entry) = streams.entry(id) {
        let stored = storage.get_update_states(Some(&[id]))?;
        let state = stored.into_iter().next().unwrap_or(UpdateState {
            id,
            ..UpdateState::default()
        });
        entry.insert(StreamState::new(state));
    }
    Ok(streams.get_mut(&id).expect("stream just inserted"))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex as StdMutex};

    use mgngram_tl::TlSerialize;
    use mgngram_tl::generated::types::{Message as TlMessage, Peer, Update, Updates};

    use super::*;
    use crate::handlers::Propagation;
    use crate::storage::MemoryStorage;

    fn config() -> ClientConfig {
        ClientConfig::new("test").with_api_credentials(12345, "hash")
    }

    fn authorized_storage() -> MemoryStorage {
        let mut storage = MemoryStorage::new();
        storage.open().unwrap();
        storage
            .set_session(&SessionData {
                dc_id: Some(2),
                api_id: Some(12345),
                server_address: Some("149.154.167.51".to_owned()),
                port: Some(443),
                test_mode: Some(false),
                auth_key: Some(vec![7; 256]),
                date: Some(0),
                user_id: Some(42),
                is_bot: Some(false),
            })
            .unwrap();
        storage
    }

    fn message_container(pts: i32, seq: i32, text: &str) -> Vec<u8> {
        message_container_with_users(pts, seq, text, vec![])
    }

    fn message_container_with_users(pts: i32, seq: i32, text: &str, users: Vec<User>) -> Vec<u8> {
        let container = Updates::Updates {
            updates: vec![Box::new(Update::UpdateNewMessage {
                message: Box::new(TlMessage::Message {
                    out: false,
                    mentioned: false,
                    media_unread: false,
                    silent: false,
                    post: false,
                    from_scheduled: false,
                    legacy: false,
                    edit_hide: false,
                    pinned: false,
                    noforwards: false,
                    invert_media: false,
                    offline: false,
                    video_processing_pending: false,
                    paid_suggested_post_stars: false,
                    paid_suggested_post_ton: false,
                    id: pts,
                    from_id: Some(Box::new(Peer::PeerUser { user_id: 7 })),
                    from_boosts_applied: None,
                    from_rank: None,
                    peer_id: Box::new(Peer::PeerUser { user_id: 7 }),
                    saved_peer_id: None,
                    fwd_from: None,
                    via_bot_id: None,
                    via_business_bot_id: None,
                    guestchat_via_from: None,
                    reply_to: None,
                    date: 1_700_000_000,
                    message: text.to_owned(),
                    media: None,
                    reply_markup: None,
                    entities: None,
                    views: None,
                    forwards: None,
                    replies: None,
                    edit_date: None,
                    post_author: None,
                    grouped_id: None,
                    reactions: None,
                    restriction_reason: None,
                    ttl_period: None,
                    quick_reply_shortcut_id: None,
                    effect: None,
                    factcheck: None,
                    report_delivery_until_date: None,
                    paid_message_stars: None,
                    suggested_post: None,
                    schedule_repeat_period: None,
                    summary_from_language: None,
                    rich_message: None,
                }),
                pts,
                pts_count: 1,
            })],
            users: users.into_iter().map(Box::new).collect(),
            chats: vec![],
            date: 1_700_000_000,
            seq,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        body
    }

    #[tokio::test]
    async fn container_date_persists_without_seq_for_recover_gaps() {
        // Live failure 2026-12-22: a seq=0 container stored pts with no
        // date, so the restart's getDifference sent date=0 and Telegram
        // answered DATE_EMPTY. Kurigram stores updates.date for every
        // container, seq or not.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .process_updates_body(&message_container(101, 0, "hello"))
            .await
            .unwrap();
        let states = client
            .inner
            .storage
            .lock()
            .await
            .get_update_states(Some(&[0]))
            .unwrap();
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].pts, Some(101));
        assert_eq!(states[0].date, Some(1_700_000_000));

        // Short messages carry a date and no seq at all; same rule.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let container = Updates::UpdateShortMessage {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            id: 55,
            user_id: 7,
            message: "short".to_owned(),
            pts: 201,
            pts_count: 1,
            date: 1_700_000_500,
            fwd_from: None,
            via_bot_id: None,
            reply_to: None,
            entities: None,
            ttl_period: None,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        client.process_updates_body(&body).await.unwrap();
        let states = client
            .inner
            .storage
            .lock()
            .await
            .get_update_states(Some(&[0]))
            .unwrap();
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].pts, Some(201));
        assert_eq!(states[0].date, Some(1_700_000_500));
    }

    fn short_message(pts: i32, date: i32) -> Vec<u8> {
        let container = Updates::UpdateShortMessage {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            id: pts,
            user_id: 7,
            message: "short".to_owned(),
            pts,
            pts_count: 1,
            date,
            fwd_from: None,
            via_bot_id: None,
            reply_to: None,
            entities: None,
            ttl_period: None,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        body
    }

    fn seeded_storage(state: UpdateState) -> MemoryStorage {
        let mut storage = authorized_storage();
        storage.set_update_states(&[state]).unwrap();
        storage
    }

    async fn stored_common<S: Storage>(client: &Client<S>) -> UpdateState {
        client
            .inner
            .storage
            .lock()
            .await
            .get_update_states(Some(&[0]))
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
    }

    #[tokio::test]
    async fn gap_request_uses_confirmed_date_across_retries() {
        // Stored cursor pts=100/date=100; a short message at pts=103
        // dated 200 gaps. The difference request must carry the
        // confirmed date 100, while the container date 200 is persisted
        // beside the unmoved pts so a restart's recover_gaps never
        // sends date=0.
        let client = Client::new(
            config(),
            seeded_storage(UpdateState {
                id: 0,
                pts: Some(100),
                qts: Some(0),
                date: Some(100),
                seq: Some(1),
            }),
        );
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![],
                requests: Arc::clone(&requests),
            }))
            .await;
        // The empty fetch leaves the gap open across bounded rounds;
        // every round's request must carry the confirmed date, and
        // the confirmed date is retained in storage across the gap.
        let outcome = client
            .process_updates_body(&short_message(103, 200))
            .await
            .unwrap();
        assert_eq!(outcome.gaps, vec![(0, 100, 103)]);
        assert!(
            requests.lock().unwrap().iter().all(|request| *request
                == DifferenceRequest::Common {
                    pts: 100,
                    qts: 0,
                    date: 100,
                }),
            "requests: {:?}",
            requests.lock().unwrap()
        );
        let stored = stored_common(&client).await;
        assert_eq!(stored.pts, Some(100));
        assert_eq!(stored.date, Some(100));
    }

    #[tokio::test]
    async fn gap_without_stored_date_uses_and_persists_container_date() {
        // Legacy row: pts stored, date never stored. The gap request
        // fills the missing date from the container (Kurigram's short
        // message path sends updates.date with an older pts), and the
        // date is persisted so recover_gaps after a restart uses it
        // instead of date=0 (DATE_EMPTY live, 2026-12-22).
        let client = Client::new(
            config(),
            seeded_storage(UpdateState {
                id: 0,
                pts: Some(100),
                ..UpdateState::default()
            }),
        );
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![],
                requests: Arc::clone(&requests),
            }))
            .await;
        client
            .process_updates_body(&short_message(103, 200))
            .await
            .unwrap();
        assert!(
            requests.lock().unwrap().iter().all(|request| *request
                == DifferenceRequest::Common {
                    pts: 100,
                    qts: -1,
                    date: 200,
                }),
            "requests: {:?}",
            requests.lock().unwrap()
        );
        let stored = stored_common(&client).await;
        assert_eq!(stored.pts, Some(100));
        assert_eq!(stored.date, Some(200));
        // Restart recovery reads the persisted date, never 0.
        requests.lock().unwrap().clear();
        client.recover_gaps(None).await.unwrap();
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 100,
                qts: 0,
                date: 200,
            }]
        );
    }

    /// Storage wrapper recording update-state writes and failing them
    /// on demand, to prove staged container dates stay out of storage
    /// until finalization and roll back on a failed write.
    struct StateWriteStorage {
        inner: MemoryStorage,
        fail: Arc<std::sync::atomic::AtomicBool>,
        writes: Arc<StdMutex<Vec<UpdateState>>>,
    }

    impl Storage for StateWriteStorage {
        fn open(&mut self) -> Result<(), StorageError> {
            self.inner.open()
        }
        fn save(&mut self) -> Result<(), StorageError> {
            self.inner.save()
        }
        fn close(&mut self) -> Result<(), StorageError> {
            self.inner.close()
        }
        fn delete(&mut self) -> Result<(), StorageError> {
            self.inner.delete()
        }
        fn session(&self) -> Result<SessionData, StorageError> {
            self.inner.session()
        }
        fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
            self.inner.set_session(data)
        }
        fn update_peers(
            &mut self,
            peers: &[crate::storage::PeerRecord],
        ) -> Result<(), StorageError> {
            self.inner.update_peers(peers)
        }
        fn get_peer_by_id(
            &self,
            peer_id: i64,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_id(peer_id)
        }
        fn get_peer_by_username(
            &self,
            username: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_username(username)
        }
        fn get_peer_by_phone_number(
            &self,
            phone_number: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_phone_number(phone_number)
        }
        fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
            self.inner.get_update_states(ids)
        }
        fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
            if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(StorageError::Engine("state write failed".to_owned()));
            }
            self.writes.lock().unwrap().extend_from_slice(states);
            self.inner.set_update_states(states)
        }
        fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
            self.inner.delete_update_states(ids)
        }
    }

    fn state_write_client(
        state: UpdateState,
    ) -> (
        Client<StateWriteStorage>,
        Arc<std::sync::atomic::AtomicBool>,
        Arc<StdMutex<Vec<UpdateState>>>,
    ) {
        let fail = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let writes = Arc::new(StdMutex::new(Vec::new()));
        let client = Client::new(
            config(),
            StateWriteStorage {
                inner: seeded_storage(state),
                fail: Arc::clone(&fail),
                writes: Arc::clone(&writes),
            },
        );
        (client, fail, writes)
    }

    #[tokio::test]
    async fn staged_container_date_reaches_storage_only_at_finalization() {
        let (client, _fail, writes) = state_write_client(UpdateState {
            id: 0,
            pts: Some(100),
            date: Some(100),
            seq: Some(1),
            ..UpdateState::default()
        });
        client.load_session().await.unwrap();
        // seq=0 container dated 1_700_000_000 carrying pts=101: the
        // per-update write keeps the pre-batch date, finalization
        // writes the container date.
        client
            .process_updates_body(&message_container(101, 0, "hello"))
            .await
            .unwrap();
        let dates: Vec<Option<i32>> = writes
            .lock()
            .unwrap()
            .iter()
            .filter(|state| state.id == 0)
            .map(|state| state.date)
            .collect();
        assert_eq!(dates, [Some(100), Some(1_700_000_000)]);
        assert_eq!(stored_common(&client).await.date, Some(1_700_000_000));
    }

    #[tokio::test]
    async fn failed_state_write_rolls_back_staged_date() {
        // Short-message branch: pts=101/date=200 over stored
        // pts=100/date=100, write fails, cache keeps date=100.
        let (client, fail, _writes) = state_write_client(UpdateState {
            id: 0,
            pts: Some(100),
            date: Some(100),
            ..UpdateState::default()
        });
        client.load_session().await.unwrap();
        fail.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(
            client
                .process_updates_body(&short_message(101, 200))
                .await
                .is_err()
        );
        let streams = client.inner.streams.lock().await;
        assert_eq!(streams[&0].state.pts, Some(100));
        assert_eq!(streams[&0].state.date, Some(100));
        drop(streams);

        // seq=0 container branch: same rollback.
        let (client, fail, _writes) = state_write_client(UpdateState {
            id: 0,
            pts: Some(100),
            date: Some(100),
            seq: Some(1),
            ..UpdateState::default()
        });
        client.load_session().await.unwrap();
        fail.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(
            client
                .process_updates_body(&message_container(101, 0, "hello"))
                .await
                .is_err()
        );
        let streams = client.inner.streams.lock().await;
        assert_eq!(streams[&0].state.pts, Some(100));
        assert_eq!(streams[&0].state.date, Some(100));
        drop(streams);

        // Date-only finalization write: an empty seq=0 container dated
        // 200 over stored date=100, write fails, cache keeps date=100.
        let (client, fail, _writes) = state_write_client(UpdateState {
            id: 0,
            pts: Some(100),
            date: Some(100),
            seq: Some(1),
            ..UpdateState::default()
        });
        client.load_session().await.unwrap();
        fail.store(true, std::sync::atomic::Ordering::SeqCst);
        let container = Updates::Updates {
            updates: vec![],
            users: vec![],
            chats: vec![],
            date: 200,
            seq: 0,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        assert!(client.process_updates_body(&body).await.is_err());
        let streams = client.inner.streams.lock().await;
        assert_eq!(streams[&0].state.date, Some(100));
    }

    #[test]
    fn start_seeding_fills_missing_cursor_fields_without_overwriting_pts() {
        // Date-only row (a channel container landed while start awaited
        // getState): seeding must still establish the common cursor.
        let mut storage = seeded_storage(UpdateState {
            id: 0,
            date: Some(200),
            ..UpdateState::default()
        });
        let mut streams: HashMap<i64, StreamState> = HashMap::new();
        streams.insert(
            0,
            StreamState::new(UpdateState {
                id: 0,
                date: Some(200),
                ..UpdateState::default()
            }),
        );
        seed_common_cursor(&mut storage, &mut streams, 100, 7, 150, 3).unwrap();
        let stored = storage.get_update_states(Some(&[0])).unwrap()[0];
        assert_eq!(stored.pts, Some(100));
        assert_eq!(stored.qts, Some(7));
        // The newer container date survives seeding.
        assert_eq!(stored.date, Some(200));
        assert_eq!(stored.seq, Some(3));
        assert_eq!(streams[&0].state.pts, Some(100));
        assert_eq!(streams[&0].state.date, Some(200));

        // Legacy row with pts but no date: seeding fills the date and
        // never moves pts backwards to the getState answer.
        let mut storage = seeded_storage(UpdateState {
            id: 0,
            pts: Some(120),
            ..UpdateState::default()
        });
        let mut streams: HashMap<i64, StreamState> = HashMap::new();
        seed_common_cursor(&mut storage, &mut streams, 100, 7, 150, 3).unwrap();
        let stored = storage.get_update_states(Some(&[0])).unwrap()[0];
        assert_eq!(stored.pts, Some(120));
        assert_eq!(stored.date, Some(150));
        // Missing qts/seq are not filled from a newer getState: that
        // would skip undelivered updates during recovery.
        assert_eq!(stored.qts, None);
        assert_eq!(stored.seq, None);

        // A complete cursor is preserved exactly: seeding must not
        // advance qts/seq/date to the newer getState answer, or
        // recovery would skip undelivered updates.
        let complete = UpdateState {
            id: 0,
            pts: Some(100),
            qts: Some(5),
            date: Some(100),
            seq: Some(2),
        };
        let mut storage = seeded_storage(complete);
        let mut streams: HashMap<i64, StreamState> = HashMap::new();
        streams.insert(0, StreamState::new(complete));
        seed_common_cursor(&mut storage, &mut streams, 130, 9, 200, 4).unwrap();
        assert_eq!(storage.get_update_states(Some(&[0])).unwrap()[0], complete);
        assert_eq!(streams[&0].state, complete);
    }

    #[test]
    fn ping_health_stops_zombie_transport() {
        let mut health = PingHealth::default();
        // One timeout is not proof; a success resets the count.
        assert!(!health.observe(&Err(SessionError::Timeout)));
        assert!(!health.observe(&Ok(())));
        assert!(!health.observe(&Err(SessionError::Timeout)));
        // The second consecutive timeout ends the session so the
        // pump reconnects instead of waiting on a zombie socket.
        assert!(health.observe(&Err(SessionError::Timeout)));
        // An I/O error ends it at once.
        let mut health = PingHealth::default();
        assert!(health.observe(&Err(SessionError::Io(std::io::Error::new(
            std::io::ErrorKind::ConnectionReset,
            "reset",
        )))));
        // A malformed pong proves nothing either way.
        let mut health = PingHealth::default();
        assert!(!health.observe(&Err(SessionError::Malformed("pong".to_owned()))));
        assert!(!health.observe(&Err(SessionError::Timeout)));
        assert!(health.observe(&Err(SessionError::Timeout)));
    }

    #[test]
    fn skip_updates_overwrites_stale_cursor_and_drops_channels() {
        // Issue #26 item 3: with skip_updates the pre-restart cursor
        // must not survive, or the first live update gap-fetches and
        // replays everything missed while offline.
        let channel_stream = ZERO_CHANNEL_ID - 55;
        let mut storage = seeded_storage(UpdateState {
            id: 0,
            pts: Some(100),
            qts: Some(5),
            date: Some(100),
            seq: Some(2),
        });
        storage
            .set_update_states(&[UpdateState {
                id: channel_stream,
                pts: Some(50),
                ..UpdateState::default()
            }])
            .unwrap();
        let mut streams: HashMap<i64, StreamState> = HashMap::new();
        streams.insert(
            0,
            StreamState::new(UpdateState {
                id: 0,
                pts: Some(100),
                qts: Some(5),
                date: Some(100),
                seq: Some(2),
            }),
        );
        streams.insert(
            channel_stream,
            StreamState::new(UpdateState {
                id: channel_stream,
                pts: Some(50),
                ..UpdateState::default()
            }),
        );
        skip_offline_cursor(&mut storage, &mut streams, 130, 9, 200, 4).unwrap();
        let stored = storage.get_update_states(None).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(
            stored[0],
            UpdateState {
                id: 0,
                pts: Some(130),
                qts: Some(9),
                date: Some(200),
                seq: Some(4),
            }
        );
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[&0].state.pts, Some(130));
    }

    #[tokio::test]
    async fn recovery_after_seeding_uses_stored_qts_not_get_state() {
        // Combined regression: seeding with a newer getState answer
        // must not move the recovery request past undelivered
        // updates; the stored qts/pts/date travel, not getState's.
        let complete = UpdateState {
            id: 0,
            pts: Some(100),
            qts: Some(5),
            date: Some(100),
            seq: Some(2),
        };
        let client = Client::new(config(), seeded_storage(complete));
        client.load_session().await.unwrap();
        {
            let mut streams = client.inner.streams.lock().await;
            let mut storage = client.inner.storage.lock().await;
            seed_common_cursor(&mut *storage, &mut streams, 130, 9, 200, 4).unwrap();
        }
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![],
                requests: Arc::clone(&requests),
            }))
            .await;
        client.recover_gaps(None).await.unwrap();
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 100,
                qts: 5,
                date: 100,
            }]
        );
    }

    #[tokio::test]
    async fn fresh_session_requires_api_credentials() {
        let client = Client::new(ClientConfig::new("test"), MemoryStorage::new());
        assert!(matches!(
            client.load_session().await,
            Err(ClientError::ApiCredentialsRequired)
        ));
    }

    #[tokio::test]
    async fn fresh_session_resets_to_dc2_like_kurigram() {
        let client = Client::new(config(), MemoryStorage::new());
        let data = client.load_session().await.unwrap();
        assert_eq!(data.dc_id, Some(2));
        assert_eq!(data.server_address.as_deref(), Some("149.154.167.51"));
        assert_eq!(data.port, Some(443));
        assert_eq!(data.api_id, Some(12345));
        assert_eq!(data.test_mode, Some(false));
        assert_eq!(data.date, Some(0));
        assert_eq!(data.user_id, None);
        assert_eq!(data.is_bot, None);

        let mut test_config = config();
        test_config.test_mode = true;
        let client = Client::new(test_config, MemoryStorage::new());
        let data = client.load_session().await.unwrap();
        assert_eq!(data.server_address.as_deref(), Some("149.154.167.40"));
        assert_eq!(data.port, Some(80));
        assert_eq!(data.test_mode, Some(true));
    }

    #[tokio::test]
    async fn stored_session_is_kept_and_identity_fills_filter_context() {
        let client = Client::new(ClientConfig::new("test"), authorized_storage());
        let data = client.load_session().await.unwrap();
        assert_eq!(data.user_id, Some(42));
        assert_eq!(data.auth_key.as_ref().map(Vec::len), Some(256));
        let dispatcher = client.inner.dispatcher.lock().await;
        assert_eq!(dispatcher.context.me_id, Some(42));
    }

    #[tokio::test]
    async fn invoke_and_lifecycle_guards_refuse_wrong_state() {
        let client = Client::new(config(), MemoryStorage::new());
        assert!(matches!(
            client.invoke(&updates_fn::GetState {}).await,
            Err(ClientError::ConnectionState(_))
        ));
        assert!(matches!(
            client.initialize().await,
            Err(ClientError::ConnectionState(_))
        ));
        assert!(matches!(
            client.disconnect().await,
            Err(ClientError::ConnectionState(_))
        ));
        assert!(matches!(
            client.terminate().await,
            Err(ClientError::ConnectionState(_))
        ));
        assert!(!client.is_connected().await);
        assert!(!client.is_initialized().await);
    }

    #[tokio::test]
    async fn updates_dispatch_persist_state_and_drop_duplicates() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;

        let outcome = client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 1);
        assert_eq!(seen.lock().unwrap().as_slice(), ["hello"]);

        // Same container again: seq duplicate, nothing re-dispatched.
        let outcome = client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 0);
        assert_eq!(outcome.duplicates, 1);

        // Persisted state carries pts and seq for the next process.
        let storage = client.inner.storage.lock().await;
        let states = storage.get_update_states(Some(&[0])).unwrap();
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].pts, Some(101));
        assert_eq!(states[0].seq, Some(1));
    }

    #[tokio::test]
    async fn gap_holds_update_back_without_advancing() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .process_updates_body(&message_container(101, 1, "first"))
            .await
            .unwrap();
        // pts jumps 101 -> 105: a hole. The update is reported as a gap,
        // not dispatched, and the stream stays at 101.
        let outcome = client
            .process_updates_body(&message_container(105, 2, "gapped"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 0);
        assert_eq!(outcome.gaps, vec![(0, 101, 105)]);
        let storage = client.inner.storage.lock().await;
        let states = storage.get_update_states(Some(&[0])).unwrap();
        assert_eq!(states[0].pts, Some(101));
        // The gapped container's seq was not kept either.
        assert_eq!(states[0].seq, Some(1));
    }

    #[tokio::test]
    async fn too_long_and_malformed_bodies_are_reported_not_dispatched() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let mut body = Vec::new();
        Updates::UpdatesTooLong.serialize(&mut body);
        let outcome = client.process_updates_body(&body).await.unwrap();
        assert!(outcome.too_long);
        assert_eq!(outcome.handlers_ran, 0);
        assert!(matches!(
            client.process_updates_body(&[0xff, 0xff]).await,
            Err(ClientError::MalformedUpdates(_))
        ));
    }

    #[test]
    fn flood_wait_and_migrate_errors_parse() {
        assert_eq!(flood_wait_seconds("FLOOD_WAIT_10"), Some(10));
        assert_eq!(flood_wait_seconds("FLOOD_PREMIUM_WAIT_3"), Some(3));
        assert_eq!(flood_wait_seconds("FLOOD_WAIT_X"), None);
        assert_eq!(flood_wait_seconds("PEER_FLOOD"), None);
        assert_eq!(migrate_dc(303, "USER_MIGRATE_4"), Some(4));
        assert_eq!(migrate_dc(303, "PHONE_MIGRATE_2"), Some(2));
        assert_eq!(migrate_dc(400, "USER_MIGRATE_4"), None);
    }

    #[tokio::test]
    async fn me_username_restores_from_peers_cache_on_load() {
        let mut storage = authorized_storage();
        storage
            .update_peers(&[PeerRecord {
                id: 42,
                access_hash: 0,
                peer_type: "bot".to_owned(),
                phone_number: None,
                usernames: vec!["some_bot".to_owned()],
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let dispatcher = client.inner.dispatcher.lock().await;
        assert_eq!(dispatcher.context.me_username.as_deref(), Some("some_bot"));
    }

    #[tokio::test]
    async fn channel_forbidden_supergroup_stays_supergroup() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .fetch_peers(
                &[],
                &[Chat::ChannelForbidden {
                    broadcast: false,
                    megagroup: true,
                    monoforum: false,
                    id: 55,
                    access_hash: 5500,
                    title: "Group".to_owned(),
                    until_date: None,
                }],
            )
            .await
            .unwrap();
        let dispatcher = client.inner.dispatcher.lock().await;
        assert!(
            dispatcher
                .context
                .supergroup_chat_ids
                .contains(&(ZERO_CHANNEL_ID - 55))
        );
    }

    #[tokio::test]
    async fn record_authorization_stores_server_identity() {
        let client = Client::new(config(), MemoryStorage::new());
        client.load_session().await.unwrap();
        let authorization = auth_types::Authorization::Authorization {
            setup_password_required: false,
            otherwise_relogin_days: None,
            tmp_sessions: None,
            future_auth_token: None,
            user: Box::new(mgngram_tl::generated::types::User::User {
                self_: true,
                contact: false,
                mutual_contact: false,
                deleted: false,
                bot: true,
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
                id: 99,
                access_hash: Some(5),
                first_name: Some("Bot".to_owned()),
                last_name: None,
                username: Some("some_bot".to_owned()),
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
            }),
        };
        client.inner.flags.lock().await.phase = Phase::ReauthRequired;
        assert_eq!(
            client.record_authorization(&authorization).await.unwrap(),
            99
        );
        // A successful explicit re-authorization is the exit from the
        // terminal state.
        assert_eq!(
            client.connection_state().await,
            ConnectionState::Disconnected
        );
        let storage = client.inner.storage.lock().await;
        let data = storage.session().unwrap();
        assert_eq!(data.user_id, Some(99));
        assert_eq!(data.is_bot, Some(true));
        drop(storage);
        let dispatcher = client.inner.dispatcher.lock().await;
        assert_eq!(dispatcher.context.me_id, Some(99));
        assert_eq!(dispatcher.context.me_username.as_deref(), Some("some_bot"));
        assert!(dispatcher.context.bot_ids.contains(&99));
    }
    fn short_container(pts: i32, text: &str) -> Vec<u8> {
        let container = Updates::UpdateShortMessage {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            id: pts,
            user_id: 7,
            message: text.to_owned(),
            pts,
            pts_count: 1,
            date: 1_700_000_000,
            fwd_from: None,
            via_bot_id: None,
            reply_to: None,
            entities: None,
            ttl_period: None,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        body
    }

    struct RecordedFetcher {
        batches: Vec<DifferenceBatch>,
        requests: Arc<StdMutex<Vec<DifferenceRequest>>>,
    }

    impl DifferenceFetcher for RecordedFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            self.requests.lock().unwrap().push(request);
            let batches = self.batches.clone();
            Box::pin(async move { Ok(batches) })
        }
    }

    #[tokio::test]
    async fn difference_fetcher_closes_gap_in_order() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .process_updates_body(&message_container(101, 1, "first"))
            .await
            .unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![
                    DifferenceBatch::Container(short_container(102, "second")),
                    DifferenceBatch::Container(short_container(103, "third")),
                    DifferenceBatch::Container(short_container(104, "fourth")),
                ],
                requests: Arc::clone(&requests),
            }))
            .await;
        let outcome = client
            .process_updates_body(&message_container(105, 2, "fifth"))
            .await
            .unwrap();
        assert!(outcome.gaps.is_empty(), "gaps: {:?}", outcome.gaps);
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["first", "second", "third", "fourth", "fifth"]
        );
        // The request carried the confirmed state, nothing invented.
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 101,
                qts: -1,
                date: 1_700_000_000,
            }]
        );
    }

    #[tokio::test]
    async fn handler_panic_is_isolated_and_counted() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .add_handler(
                Handler::new(HandlerKind::Message, |_event| panic!("handler boom")),
                0,
            )
            .await;
        let outcome = client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        assert_eq!(outcome.handler_panics, 1);
        // The client keeps processing later containers.
        let outcome = client
            .process_updates_body(&message_container(102, 2, "again"))
            .await
            .unwrap();
        assert_eq!(outcome.handler_panics, 1);
        let storage = client.inner.storage.lock().await;
        let states = storage.get_update_states(Some(&[0])).unwrap();
        assert_eq!(states[0].pts, Some(102));
    }

    /// Storage wrapper recording the order of state writes against
    /// handler runs, to prove persist-before-dispatch.
    struct RecordingStorage {
        inner: MemoryStorage,
        log: Arc<StdMutex<Vec<&'static str>>>,
    }

    impl Storage for RecordingStorage {
        fn open(&mut self) -> Result<(), StorageError> {
            self.inner.open()
        }
        fn save(&mut self) -> Result<(), StorageError> {
            self.inner.save()
        }
        fn close(&mut self) -> Result<(), StorageError> {
            self.inner.close()
        }
        fn delete(&mut self) -> Result<(), StorageError> {
            self.inner.delete()
        }
        fn session(&self) -> Result<SessionData, StorageError> {
            self.inner.session()
        }
        fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
            self.inner.set_session(data)
        }
        fn update_peers(
            &mut self,
            peers: &[crate::storage::PeerRecord],
        ) -> Result<(), StorageError> {
            self.inner.update_peers(peers)
        }
        fn get_peer_by_id(
            &self,
            peer_id: i64,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_id(peer_id)
        }
        fn get_peer_by_username(
            &self,
            username: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_username(username)
        }
        fn get_peer_by_phone_number(
            &self,
            phone_number: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_phone_number(phone_number)
        }
        fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
            self.inner.get_update_states(ids)
        }
        fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
            self.log.lock().unwrap().push("state");
            self.inner.set_update_states(states)
        }
        fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
            self.inner.delete_update_states(ids)
        }
    }

    #[tokio::test]
    async fn state_is_persisted_before_handlers_run() {
        let log = Arc::new(StdMutex::new(Vec::new()));
        let client = Client::new(
            config(),
            RecordingStorage {
                inner: authorized_storage(),
                log: Arc::clone(&log),
            },
        );
        client.load_session().await.unwrap();
        let sink = Arc::clone(&log);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |_event| {
                    sink.lock().unwrap().push("handler");
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        // The update state lands before the handler; the staged
        // container date lands at finalization, after it.
        assert_eq!(
            log.lock().unwrap().as_slice(),
            ["state", "handler", "state"]
        );
    }

    /// Storage wrapper whose peer-cache writes always fail, to prove a
    /// peer-cache failure is reported in the outcome while delivery
    /// continues in order (phase 4 catch-up acceptance criteria).
    struct PeerCacheFailingStorage {
        inner: MemoryStorage,
    }

    impl Storage for PeerCacheFailingStorage {
        fn open(&mut self) -> Result<(), StorageError> {
            self.inner.open()
        }
        fn save(&mut self) -> Result<(), StorageError> {
            self.inner.save()
        }
        fn close(&mut self) -> Result<(), StorageError> {
            self.inner.close()
        }
        fn delete(&mut self) -> Result<(), StorageError> {
            self.inner.delete()
        }
        fn session(&self) -> Result<SessionData, StorageError> {
            self.inner.session()
        }
        fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
            self.inner.set_session(data)
        }
        fn update_peers(
            &mut self,
            _peers: &[crate::storage::PeerRecord],
        ) -> Result<(), StorageError> {
            Err(StorageError::Engine("peer cache write failed".to_owned()))
        }
        fn get_peer_by_id(
            &self,
            peer_id: i64,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_id(peer_id)
        }
        fn get_peer_by_username(
            &self,
            username: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_username(username)
        }
        fn get_peer_by_phone_number(
            &self,
            phone_number: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_phone_number(phone_number)
        }
        fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
            self.inner.get_update_states(ids)
        }
        fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
            self.inner.set_update_states(states)
        }
        fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
            self.inner.delete_update_states(ids)
        }
    }

    #[tokio::test]
    async fn peer_cache_failure_is_reported_and_delivery_continues() {
        let client = Client::new(
            config(),
            PeerCacheFailingStorage {
                inner: authorized_storage(),
            },
        );
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        let body = message_container_with_users(
            101,
            1,
            "hello",
            vec![tl_user(7, false, false, Some("Alice"))],
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        assert_eq!(outcome.handlers_ran, 1);
        assert_eq!(outcome.peer_cache_errors.len(), 1);
        assert!(
            outcome.peer_cache_errors[0].contains("peer cache write failed"),
            "peer cache errors: {:?}",
            outcome.peer_cache_errors
        );
        assert_eq!(seen.lock().unwrap().as_slice(), ["hello"]);
        // Stream state advanced only for the delivered update.
        let storage = client.inner.storage.lock().await;
        let states = storage.get_update_states(Some(&[0])).unwrap();
        assert_eq!(states[0].pts, Some(101));
    }

    fn tl_user(id: i64, bot: bool, min: bool, username: Option<&str>) -> User {
        User::User {
            self_: false,
            contact: false,
            mutual_contact: false,
            deleted: false,
            bot,
            bot_chat_history: false,
            bot_nochats: false,
            verified: false,
            restricted: false,
            min,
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
            access_hash: Some(id * 10),
            first_name: Some("Name".to_owned()),
            last_name: None,
            username: username.map(str::to_owned),
            phone: Some("201000000000".to_owned()),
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
        }
    }

    fn tl_channel(id: i64, broadcast: bool, forum: bool, min: bool) -> Chat {
        Chat::Channel {
            creator: true,
            left: false,
            broadcast,
            verified: false,
            megagroup: !broadcast,
            restricted: false,
            signatures: false,
            min,
            scam: false,
            has_link: false,
            has_geo: false,
            slowmode_enabled: false,
            call_active: false,
            call_not_empty: false,
            fake: false,
            gigagroup: false,
            noforwards: false,
            join_to_send: false,
            join_request: false,
            forum,
            stories_hidden: false,
            stories_hidden_min: false,
            stories_unavailable: false,
            signature_profiles: false,
            autotranslation: false,
            broadcast_messages_allowed: false,
            monoforum: false,
            forum_tabs: false,
            in_news: false,
            forum_sidebar: false,
            id,
            access_hash: Some(id * 100),
            title: "Chat".to_owned(),
            username: Some("SomeChat".to_owned()),
            photo: Box::new(mgngram_tl::generated::types::ChatPhoto::ChatPhotoEmpty),
            date: 1_700_000_000,
            restriction_reason: None,
            admin_rights: None,
            banned_rights: None,
            default_banned_rights: None,
            participants_count: None,
            usernames: None,
            stories_max_id: None,
            color: None,
            profile_color: None,
            emoji_status: None,
            level: None,
            subscription_until_date: None,
            bot_verification_icon: None,
            send_paid_messages_stars: None,
            linked_monoforum_id: None,
            linked_community_id: None,
            pinned_msg_id: None,
        }
    }

    #[tokio::test]
    async fn fetch_peers_caches_like_kurigram_and_skips_min() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let is_min = client
            .fetch_peers(
                &[
                    tl_user(7, false, false, Some("Alice")),
                    tl_user(8, true, false, Some("helper_bot")),
                    tl_user(9, false, true, Some("min_user")),
                ],
                &[
                    tl_channel(55, false, true, false),
                    tl_channel(56, true, false, true),
                    Chat::ChatForbidden {
                        id: 77,
                        title: "Group".to_owned(),
                    },
                ],
            )
            .await
            .unwrap();
        assert!(is_min);
        let storage = client.inner.storage.lock().await;
        let alice = storage.get_peer_by_username("alice").unwrap().unwrap();
        assert_eq!(alice.id, 7);
        assert_eq!(alice.access_hash, 70);
        assert_eq!(alice.peer_type, "user");
        assert_eq!(alice.phone_number.as_deref(), Some("201000000000"));
        assert_eq!(storage.get_peer_by_id(8).unwrap().unwrap().peer_type, "bot");
        // Min peers are not cached: their hashes are not trustworthy.
        assert!(storage.get_peer_by_id(9).unwrap().is_none());
        let forum = storage
            .get_peer_by_id(ZERO_CHANNEL_ID - 55)
            .unwrap()
            .unwrap();
        assert_eq!(forum.peer_type, "forum");
        assert_eq!(forum.access_hash, 5500);
        assert!(
            storage
                .get_peer_by_id(ZERO_CHANNEL_ID - 56)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            storage.get_peer_by_id(-77).unwrap().unwrap().peer_type,
            "group"
        );
        drop(storage);
        let dispatcher = client.inner.dispatcher.lock().await;
        assert!(dispatcher.context.bot_ids.contains(&8));
        assert!(
            dispatcher
                .context
                .forum_chat_ids
                .contains(&(ZERO_CHANNEL_ID - 55))
        );
        assert!(
            dispatcher
                .context
                .supergroup_chat_ids
                .contains(&(ZERO_CHANNEL_ID - 55))
        );
        assert!(
            dispatcher
                .context
                .admin_chat_ids
                .contains(&(ZERO_CHANNEL_ID - 55))
        );
    }

    #[tokio::test]
    async fn container_peers_are_cached_before_dispatch() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let container = Updates::Updates {
            updates: vec![],
            users: vec![Box::new(tl_user(7, false, false, Some("Alice")))],
            chats: vec![Box::new(tl_channel(55, true, false, false))],
            date: 1_700_000_000,
            seq: 1,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        client.process_updates_body(&body).await.unwrap();
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_peer_by_username("alice").unwrap().unwrap().id,
            7
        );
        assert_eq!(
            storage
                .get_peer_by_id(ZERO_CHANNEL_ID - 55)
                .unwrap()
                .unwrap()
                .peer_type,
            "channel"
        );
    }

    fn tl_message(id: i32, text: &str) -> Box<TlMessage> {
        Box::new(TlMessage::Message {
            out: false,
            mentioned: false,
            media_unread: false,
            silent: false,
            post: false,
            from_scheduled: false,
            legacy: false,
            edit_hide: false,
            pinned: false,
            noforwards: false,
            invert_media: false,
            offline: false,
            video_processing_pending: false,
            paid_suggested_post_stars: false,
            paid_suggested_post_ton: false,
            id,
            from_id: Some(Box::new(Peer::PeerUser { user_id: 7 })),
            from_boosts_applied: None,
            from_rank: None,
            peer_id: Box::new(Peer::PeerUser { user_id: 7 }),
            saved_peer_id: None,
            fwd_from: None,
            via_bot_id: None,
            via_business_bot_id: None,
            guestchat_via_from: None,
            reply_to: None,
            date: 1_700_000_000,
            message: text.to_owned(),
            media: None,
            reply_markup: None,
            entities: None,
            views: None,
            forwards: None,
            replies: None,
            edit_date: None,
            post_author: None,
            grouped_id: None,
            reactions: None,
            restriction_reason: None,
            ttl_period: None,
            quick_reply_shortcut_id: None,
            effect: None,
            factcheck: None,
            report_delivery_until_date: None,
            paid_message_stars: None,
            suggested_post: None,
            schedule_repeat_period: None,
            summary_from_language: None,
            rich_message: None,
        })
    }

    #[test]
    fn common_difference_conversion_matches_kurigram() {
        let empty = common_difference_step(
            updates_types::Difference::DifferenceEmpty { date: 10, seq: 3 },
            (101, 0, 9),
        );
        assert!(empty.next.is_none());
        let too_long = common_difference_step(
            updates_types::Difference::DifferenceTooLong { pts: 500 },
            (101, 6, 9),
        );
        // The confirmed qts survives the pts jump.
        assert_eq!(too_long.next, Some((500, 6, 9)));
        let slice = common_difference_step(
            updates_types::Difference::DifferenceSlice {
                topics: None,
                new_messages: vec![tl_message(1, "a")],
                new_encrypted_messages: vec![],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
                intermediate_state: Box::new(updates_types::State::State {
                    pts: 104,
                    qts: 2,
                    date: 11,
                    seq: 4,
                    unread_count: 0,
                }),
            },
            (101, 0, 9),
        );
        assert_eq!(slice.next, Some((104, 2, 11)));
        // A slice that does not advance ends the loop, as Kurigram breaks.
        let stuck = common_difference_step(
            updates_types::Difference::DifferenceSlice {
                topics: None,
                new_messages: vec![],
                new_encrypted_messages: vec![],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
                intermediate_state: Box::new(updates_types::State::State {
                    pts: 101,
                    qts: 0,
                    date: 9,
                    seq: 1,
                    unread_count: 0,
                }),
            },
            (101, 0, 9),
        );
        assert!(stuck.next.is_none());
    }

    #[test]
    fn channel_difference_conversion_matches_kurigram() {
        let step = channel_difference_step(
            updates_types::ChannelDifference::ChannelDifference {
                r#final: false,
                pts: 20,
                timeout: None,
                topics: None,
                new_messages: vec![tl_message(1, "a")],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
            },
            55,
            10,
        )
        .unwrap();
        assert_eq!(step.next_pts, Some(20));
        let step = channel_difference_step(
            updates_types::ChannelDifference::ChannelDifferenceEmpty {
                r#final: true,
                pts: 21,
                timeout: None,
            },
            55,
            10,
        )
        .unwrap();
        assert!(step.next_pts.is_none());
    }

    #[test]
    fn difference_progress_checks() {
        // A slice advancing only qts still made progress: aborting
        // here lost the rest of the catch-up.
        let qts_only = common_difference_step(
            updates_types::Difference::DifferenceSlice {
                topics: None,
                new_messages: vec![],
                new_encrypted_messages: vec![],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
                intermediate_state: Box::new(updates_types::State::State {
                    pts: 101,
                    qts: 7,
                    date: 11,
                    seq: 4,
                    unread_count: 0,
                }),
            },
            (101, 6, 9),
        );
        assert_eq!(qts_only.next, Some((101, 7, 11)));
        assert!(!qts_only.stalled);
        // Too-long at or behind the start made no progress: fetching
        // again from the same position loops on redundant RPCs.
        let stuck = common_difference_step(
            updates_types::Difference::DifferenceTooLong { pts: 101 },
            (101, 6, 9),
        );
        assert!(stuck.next.is_none());
        assert!(stuck.stalled);
        // A non-final channel difference that does not advance pts
        // ends the loop the same way.
        let channel_stuck = channel_difference_step(
            updates_types::ChannelDifference::ChannelDifference {
                r#final: false,
                pts: 20,
                timeout: None,
                topics: None,
                new_messages: vec![],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
            },
            55,
            20,
        )
        .unwrap();
        assert!(channel_stuck.next_pts.is_none());
        assert!(channel_stuck.stalled);
    }

    #[test]
    fn stream_id_extremes_do_not_overflow() {
        assert_eq!(stream_id(0), 0);
        assert_eq!(stream_id(55), ZERO_CHANNEL_ID - 55);
        assert_eq!(stream_id(i64::MIN), 9_223_371_036_854_775_808);
        assert_eq!(stream_id(i64::MAX), i64::MIN);
    }

    #[tokio::test]
    async fn channel_too_long_without_pts_requests_channel_difference() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: ZERO_CHANNEL_ID - 55,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let body = updates_container(
            vec![Update::UpdateChannelTooLong {
                channel_id: 55,
                pts: None,
                last_msg_id: None,
                last_msg_date: None,
            }],
            1,
        );
        client.process_updates_body(&body).await.unwrap();
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
    }

    #[tokio::test]
    async fn channel_too_long_holds_later_channel_updates() {
        // The requested difference overlaps later updates in the same
        // container: dispatching them live and again from the
        // difference would break at-most-once delivery.
        let channel_stream = ZERO_CHANNEL_ID - 55;
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: channel_stream,
                pts: Some(100),
                ..UpdateState::default()
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        let channel_message = |pts_count: i32| {
            let mut message = tl_message(101, "overlap");
            if let TlMessage::Message { peer_id, .. } = &mut *message {
                **peer_id = Peer::PeerChannel { channel_id: 55 };
            }
            TlUpdate::UpdateNewChannelMessage {
                message,
                pts: 101,
                pts_count,
            }
        };
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: channel_stream,
                        pts: Some(101),
                        ..UpdateState::default()
                    },
                    updates: vec![channel_message(0)],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let body = updates_container(
            vec![
                TlUpdate::UpdateChannelTooLong {
                    channel_id: 55,
                    pts: None,
                    last_msg_id: None,
                    last_msg_date: None,
                },
                channel_message(1),
            ],
            1,
        );
        client.process_updates_body(&body).await.unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["overlap"]);
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 100,
            }]
        );
    }

    #[tokio::test]
    async fn channel_participant_qts_gap_requests_common_difference() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .process_updates_body(&updates_container(vec![restricted_channel_update(5)], 1))
            .await
            .unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        qts: Some(8),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let outcome = client
            .process_updates_body(&updates_container(vec![restricted_channel_update(9)], 2))
            .await
            .unwrap();
        assert!(outcome.gaps.is_empty(), "gaps: {:?}", outcome.gaps);
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 0,
                qts: 5,
                date: 1_700_000_100,
            }]
        );
    }

    #[tokio::test]
    async fn advance_batch_closes_gap_and_held_update_dispatches_after() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .process_updates_body(&message_container(101, 1, "first"))
            .await
            .unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(104),
                        qts: Some(0),
                        date: Some(1_700_000_000),
                        seq: Some(1),
                    },
                    updates: vec![
                        TlUpdate::UpdateNewMessage {
                            message: tl_message(102, "second"),
                            pts: 104,
                            pts_count: 0,
                        },
                        TlUpdate::UpdateNewMessage {
                            message: tl_message(103, "third"),
                            pts: 104,
                            pts_count: 0,
                        },
                    ],
                    users: vec![tl_user(7, false, false, Some("Alice"))],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let outcome = client
            .process_updates_body(&message_container(105, 2, "fifth"))
            .await
            .unwrap();
        assert!(outcome.gaps.is_empty(), "gaps: {:?}", outcome.gaps);
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["first", "second", "third", "fifth"]
        );
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_update_states(Some(&[0])).unwrap()[0].pts,
            Some(105)
        );
        assert_eq!(
            storage.get_peer_by_username("alice").unwrap().unwrap().id,
            7
        );
    }

    #[tokio::test]
    async fn too_long_fetches_difference_without_retrying_the_signal() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let mut body = Vec::new();
        Updates::UpdatesTooLong.serialize(&mut body);
        let outcome = client.process_updates_body(&body).await.unwrap();
        assert!(outcome.too_long);
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::TooLong]
        );
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_update_states(Some(&[0])).unwrap()[0].pts,
            Some(200)
        );
    }

    #[tokio::test]
    async fn recover_gaps_fetches_each_stored_stream() {
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[
                UpdateState {
                    id: 0,
                    pts: Some(101),
                    qts: Some(17),
                    date: Some(1_700_000_000),
                    seq: Some(1),
                },
                UpdateState {
                    id: ZERO_CHANNEL_ID - 55,
                    pts: Some(10),
                    ..UpdateState::default()
                },
                // No pts: skipped, as Kurigram skips secret chats.
                UpdateState {
                    id: -2_000_000_000_001,
                    ..UpdateState::default()
                },
            ])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![],
                requests: Arc::clone(&requests),
            }))
            .await;
        client.recover_gaps(None).await.unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        // The confirmed stored qts travels with the request, per the
        // catch-up acceptance criteria; it is never reset to 0.
        assert!(requests.contains(&DifferenceRequest::Common {
            pts: 101,
            qts: 17,
            date: 1_700_000_000,
        }));
        assert!(requests.contains(&DifferenceRequest::Channel {
            channel_id: 55,
            pts: 10,
        }));
    }
    struct FailingFetcher;
    impl DifferenceFetcher for FailingFetcher {
        fn fetch(&self, _request: DifferenceRequest) -> FetchFuture<'_> {
            Box::pin(async { Err(ClientError::ConnectionState("difference fetch failed")) })
        }
    }

    #[tokio::test]
    async fn round_bound_leaves_gap_reported_and_update_held() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .process_updates_body(&message_container(101, 1, "first"))
            .await
            .unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![],
                requests: Arc::clone(&requests),
            }))
            .await;
        let outcome = client
            .process_updates_body(&message_container(105, 2, "fifth"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 0);
        assert_eq!(outcome.gaps, vec![(0, 101, 105)]);
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_update_states(Some(&[0])).unwrap()[0].pts,
            Some(101)
        );
    }

    #[tokio::test]
    async fn fetcher_error_leaves_confirmed_state_unchanged() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .process_updates_body(&message_container(101, 1, "first"))
            .await
            .unwrap();
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        // A failed fetch is retryable work, not a lost request: the
        // outcome reports it unfinished so recovery re-issues it.
        let outcome = client
            .process_updates_body(&message_container(105, 2, "fifth"))
            .await
            .unwrap();
        assert_eq!(
            outcome.incomplete_recovery,
            vec![DifferenceRequest::Common {
                pts: 101,
                qts: -1,
                date: 1_700_000_000,
            }]
        );
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_update_states(Some(&[0])).unwrap()[0].pts,
            Some(101)
        );
    }

    #[tokio::test]
    async fn failed_cursorless_channel_fetch_is_reissued_by_resume() {
        // CodeRabbit's deferred #26 finding: a channel with no stored
        // cursor is invisible to recover_gaps' stored-state scan, so
        // resume must re-issue the exact failed request.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        let body = updates_container(
            vec![Update::UpdateChannelTooLong {
                channel_id: 55,
                pts: None,
                last_msg_id: None,
                last_msg_date: None,
            }],
            1,
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        assert_eq!(
            outcome.incomplete_recovery,
            vec![DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: ZERO_CHANNEL_ID - 55,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client.resume_incomplete_recovery(outcome).await.unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
    }

    struct ChannelSelectiveFetcher {
        fail_channel: i64,
        requests: Arc<StdMutex<Vec<DifferenceRequest>>>,
    }

    impl DifferenceFetcher for ChannelSelectiveFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            self.requests.lock().unwrap().push(request);
            let fail_channel = self.fail_channel;
            Box::pin(async move {
                match request {
                    DifferenceRequest::Channel { channel_id, .. } if channel_id == fail_channel => {
                        Err(ClientError::ConnectionState("difference fetch failed"))
                    }
                    DifferenceRequest::Channel { channel_id, .. } => {
                        Ok(vec![DifferenceBatch::Advance {
                            state: UpdateState {
                                id: ZERO_CHANNEL_ID - channel_id,
                                pts: Some(200),
                                ..UpdateState::default()
                            },
                            updates: vec![],
                            users: vec![],
                            chats: vec![],
                        }])
                    }
                    _ => Ok(vec![]),
                }
            })
        }
    }

    #[tokio::test]
    async fn earlier_fetched_batch_survives_a_later_fetch_failure() {
        // CodeRabbit on PR #32: channel 55 fetches fine and channel
        // 56 fails in the same container; the unapplied 55 batch must
        // stay unfinished work, not vanish with the failed request.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(ChannelSelectiveFetcher {
                fail_channel: 56,
                requests: Arc::clone(&requests),
            }))
            .await;
        let body = updates_container(
            vec![
                Update::UpdateChannelTooLong {
                    channel_id: 55,
                    pts: None,
                    last_msg_id: None,
                    last_msg_date: None,
                },
                Update::UpdateChannelTooLong {
                    channel_id: 56,
                    pts: None,
                    last_msg_id: None,
                    last_msg_date: None,
                },
            ],
            1,
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        assert_eq!(
            outcome.incomplete_recovery,
            vec![
                DifferenceRequest::Channel {
                    channel_id: 55,
                    pts: 0,
                },
                DifferenceRequest::Channel {
                    channel_id: 56,
                    pts: 0,
                },
            ]
        );
        // Resume re-issues both, so channel 55 receives its state.
        let resumed_requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(ChannelSelectiveFetcher {
                fail_channel: -1,
                requests: Arc::clone(&resumed_requests),
            }))
            .await;
        let resumed = client.resume_incomplete_recovery(outcome).await.unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            resumed_requests.lock().unwrap().as_slice(),
            [
                DifferenceRequest::Channel {
                    channel_id: 55,
                    pts: 0,
                },
                DifferenceRequest::Channel {
                    channel_id: 56,
                    pts: 0,
                },
            ]
        );
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage
                .get_update_states(Some(&[ZERO_CHANNEL_ID - 55]))
                .unwrap()[0]
                .pts,
            Some(200)
        );
    }

    struct TerminalAuthFetcher;

    impl DifferenceFetcher for TerminalAuthFetcher {
        fn fetch(&self, _request: DifferenceRequest) -> FetchFuture<'_> {
            Box::pin(async {
                Err(ClientError::Session(SessionError::Rpc {
                    code: 401,
                    message: "AUTH_KEY_UNREGISTERED".to_owned(),
                }))
            })
        }
    }

    #[tokio::test]
    async fn terminal_auth_fetch_failure_propagates_and_stays_retained() {
        // CodeRabbit on PR #32: a terminal auth failure during
        // catch-up must reach the caller (the reconnect loop turns
        // it into ReauthRequired), never report as retryable success;
        // the unfinished request is still retained for after re-auth.
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(TerminalAuthFetcher))
            .await;
        let error = client.recover_gaps(None).await.unwrap_err();
        assert!(matches!(
            error,
            ClientError::Session(SessionError::Rpc { code: 401, .. })
        ));
        // Retained client-side: resume with no outcome in hand (the
        // start/reconnect caller dropped it) still re-issues it.
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(102),
                        qts: Some(0),
                        date: Some(1_700_000_000),
                        seq: Some(1),
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client
            .resume_incomplete_recovery(UpdatesOutcome::default())
            .await
            .unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 101,
                qts: 0,
                date: 1_700_000_000,
            }]
        );
    }

    #[tokio::test]
    async fn batch_apply_failure_keeps_the_request_for_resume() {
        // CodeRabbit on PR #32: a batch that fails to apply (state
        // write error) must not lose its request; resume re-issues
        // it from the pre-fetch cursor once storage recovers.
        let (client, fail, _writes) = state_write_client(UpdateState {
            id: 0,
            pts: Some(101),
            qts: Some(0),
            date: Some(1_700_000_000),
            seq: Some(1),
        });
        client.load_session().await.unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(102),
                        qts: Some(0),
                        date: Some(1_700_000_000),
                        seq: Some(1),
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        fail.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(client.recover_gaps(None).await.is_err());
        fail.store(false, std::sync::atomic::Ordering::SeqCst);
        let resumed = client
            .resume_incomplete_recovery(UpdatesOutcome::default())
            .await
            .unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(requests.lock().unwrap().len(), 2);
        assert_eq!(stored_common(&client).await.pts, Some(102));
    }

    #[tokio::test]
    async fn resume_reconciles_a_stale_request_with_confirmed_state() {
        // CodeRabbit on PR #32: recovery leaves a request from
        // pts=101, live pts=102 then delivers; resume must fetch
        // from the confirmed 102, not replay 102 from 101.
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        let outcome = client.recover_gaps(None).await.unwrap();
        assert_eq!(
            outcome.incomplete_recovery,
            vec![DifferenceRequest::Common {
                pts: 101,
                qts: 0,
                date: 1_700_000_000,
            }]
        );
        client
            .process_updates_body(&message_container(102, 2, "live"))
            .await
            .unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(103),
                        qts: Some(0),
                        date: Some(1_700_000_000),
                        seq: Some(2),
                    },
                    updates: vec![TlUpdate::UpdateNewMessage {
                        message: tl_message(103, "recovered"),
                        pts: 103,
                        pts_count: 0,
                    }],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client.resume_incomplete_recovery(outcome).await.unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 102,
                qts: 0,
                date: 1_700_000_000,
            }]
        );
        assert_eq!(seen.lock().unwrap().as_slice(), ["live", "recovered"]);
    }

    #[tokio::test]
    async fn leftover_recovery_survives_dropped_outcomes() {
        // CodeRabbit on PR #32: when every resume pass fails, the
        // leftover cursorless request must live in client state, so
        // a later resume with no outcome in hand still re-issues it.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        let body = updates_container(
            vec![Update::UpdateChannelTooLong {
                channel_id: 55,
                pts: None,
                last_msg_id: None,
                last_msg_date: None,
            }],
            1,
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        let outcome = client.resume_incomplete_recovery(outcome).await.unwrap();
        assert_eq!(
            outcome.incomplete_recovery,
            vec![DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
        drop(outcome);
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: ZERO_CHANNEL_ID - 55,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client
            .resume_incomplete_recovery(UpdatesOutcome::default())
            .await
            .unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
    }

    struct RetryableThenTerminalFetcher {
        calls: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl DifferenceFetcher for RetryableThenTerminalFetcher {
        fn fetch(&self, _request: DifferenceRequest) -> FetchFuture<'_> {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async move {
                if call == 0 {
                    Err(ClientError::ConnectionState("difference fetch failed"))
                } else {
                    Err(ClientError::Session(SessionError::Rpc {
                        code: 401,
                        message: "AUTH_KEY_UNREGISTERED".to_owned(),
                    }))
                }
            })
        }
    }

    #[tokio::test]
    async fn terminal_error_in_resume_propagates_to_the_caller() {
        // CodeRabbit on PR #32: startup's resume pass discarded a
        // terminal auth failure and start reported success.
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(RetryableThenTerminalFetcher {
                calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            }))
            .await;
        let outcome = client.recover_gaps(None).await.unwrap();
        assert_eq!(outcome.incomplete_recovery.len(), 1);
        let error = client
            .resume_incomplete_recovery(outcome)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            ClientError::Session(SessionError::Rpc { code: 401, .. })
        ));
        // The unfinished request stayed retained for after re-auth.
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: 0,
                        pts: Some(102),
                        qts: Some(0),
                        date: Some(1_700_000_000),
                        seq: Some(1),
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client
            .resume_incomplete_recovery(UpdatesOutcome::default())
            .await
            .unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(requests.lock().unwrap().len(), 1);
    }

    struct HangingFetcher {
        started: Arc<std::sync::atomic::AtomicBool>,
    }

    impl DifferenceFetcher for HangingFetcher {
        fn fetch(&self, _request: DifferenceRequest) -> FetchFuture<'_> {
            self.started
                .store(true, std::sync::atomic::Ordering::SeqCst);
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test]
    async fn cancelled_resume_keeps_the_client_owned_request() {
        // CodeRabbit on PR #32: resume emptied the client-owned
        // queue before awaiting the fetch, so aborting the pump
        // mid-fetch dropped the only copy of a cursorless request.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        let body = updates_container(
            vec![Update::UpdateChannelTooLong {
                channel_id: 55,
                pts: None,
                last_msg_id: None,
                last_msg_date: None,
            }],
            1,
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        drop(outcome);
        let started = Arc::new(std::sync::atomic::AtomicBool::new(false));
        client
            .set_difference_fetcher(Arc::new(HangingFetcher {
                started: Arc::clone(&started),
            }))
            .await;
        let resume_client = client.clone();
        let resume = tokio::spawn(async move {
            resume_client
                .resume_incomplete_recovery(UpdatesOutcome::default())
                .await
        });
        for _ in 0..100 {
            if started.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(started.load(std::sync::atomic::Ordering::SeqCst));
        resume.abort();
        assert!(resume.await.unwrap_err().is_cancelled());
        // The request survived the abort in client-owned state.
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: ZERO_CHANNEL_ID - 55,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let resumed = client
            .resume_incomplete_recovery(UpdatesOutcome::default())
            .await
            .unwrap();
        assert_eq!(resumed.incomplete_recovery, Vec::new());
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
    }

    #[tokio::test]
    async fn pump_resumes_client_owned_leftover_on_next_container() {
        // CodeRabbit on PR #32: the pump dropped the resume outcome,
        // losing cursorless requests; the next live container must
        // re-issue the client-owned leftover.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(FailingFetcher))
            .await;
        let body = updates_container(
            vec![Update::UpdateChannelTooLong {
                channel_id: 55,
                pts: None,
                last_msg_id: None,
                last_msg_date: None,
            }],
            1,
        );
        let outcome = client.process_updates_body(&body).await.unwrap();
        drop(client.resume_incomplete_recovery(outcome).await.unwrap());
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Advance {
                    state: UpdateState {
                        id: ZERO_CHANNEL_ID - 55,
                        pts: Some(200),
                        ..UpdateState::default()
                    },
                    updates: vec![],
                    users: vec![],
                    chats: vec![],
                }],
                requests: Arc::clone(&requests),
            }))
            .await;
        let generation = client.inner.flags.lock().await.generation;
        let (updates_tx, updates_rx) =
            mpsc::channel::<Vec<u8>>(crate::session::session::UPDATES_CHANNEL_CAPACITY);
        client.spawn_updates_pump(generation, updates_rx);
        updates_tx.send(short_container(101, "next")).await.unwrap();
        let mut issued = false;
        for _ in 0..100 {
            if !requests.lock().unwrap().is_empty() {
                issued = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        client.stop_session().await;
        drop(updates_tx);
        assert!(issued, "next container must re-issue the leftover");
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Channel {
                channel_id: 55,
                pts: 0,
            }]
        );
    }

    #[test]
    fn skip_updates_reset_never_rolls_back_confirmed_progress() {
        // CodeRabbit on PR #32: a live update confirmed after the
        // getState snapshot (pts=131 over the snapshot's 130) must
        // survive the skip_updates reset, or recovery replays it.
        let mut storage = seeded_storage(UpdateState {
            id: 0,
            pts: Some(131),
            qts: Some(10),
            date: Some(300),
            seq: Some(5),
        });
        let mut streams = HashMap::new();
        skip_offline_cursor(&mut storage, &mut streams, 130, 9, 200, 4).unwrap();
        let stored = storage.get_update_states(Some(&[0])).unwrap();
        assert_eq!(stored[0].pts, Some(131));
        assert_eq!(stored[0].qts, Some(10));
        assert_eq!(stored[0].date, Some(300));
        assert_eq!(stored[0].seq, Some(5));
        assert_eq!(streams[&0].state.pts, Some(131));
    }

    struct CursorFetcher {
        requests: Arc<StdMutex<Vec<DifferenceRequest>>>,
    }

    impl DifferenceFetcher for CursorFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            self.requests.lock().unwrap().push(request);
            Box::pin(async move {
                // Slow enough that an unserialized second recovery reads
                // the same confirmed cursor before this fetch returns.
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                let batches = match request {
                    DifferenceRequest::Common { pts: 101, .. } => {
                        vec![DifferenceBatch::Advance {
                            state: UpdateState {
                                id: 0,
                                pts: Some(102),
                                qts: Some(0),
                                date: Some(1_700_000_000),
                                seq: Some(1),
                            },
                            updates: vec![TlUpdate::UpdateNewMessage {
                                message: tl_message(102, "recovered"),
                                pts: 102,
                                pts_count: 0,
                            }],
                            users: vec![],
                            chats: vec![],
                        }]
                    }
                    _ => vec![],
                };
                Ok(batches)
            })
        }
    }

    #[tokio::test]
    async fn concurrent_recovery_delivers_at_most_once() {
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(CursorFetcher {
                requests: Arc::clone(&requests),
            }))
            .await;
        let (first, second) = tokio::join!(client.recover_gaps(None), client.recover_gaps(None));
        first.unwrap();
        second.unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), ["recovered"]);
        // The second recovery started from the advanced cursor.
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(matches!(
            requests[1],
            DifferenceRequest::Common { pts: 102, .. }
        ));
    }

    #[tokio::test]
    async fn memberships_refresh_when_flags_clear() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let mut channel = tl_channel(55, false, true, false);
        if let Chat::Channel { monoforum, .. } = &mut channel {
            *monoforum = true;
        }
        client.fetch_peers(&[], &[channel.clone()]).await.unwrap();
        let peer_id = ZERO_CHANNEL_ID - 55;
        {
            let dispatcher = client.inner.dispatcher.lock().await;
            assert!(dispatcher.context.forum_chat_ids.contains(&peer_id));
            assert!(dispatcher.context.direct_chat_ids.contains(&peer_id));
            assert!(dispatcher.context.supergroup_chat_ids.contains(&peer_id));
            assert!(dispatcher.context.admin_chat_ids.contains(&peer_id));
        }
        // The same full peer now reports every flag cleared and no
        // admin rights: memberships must follow the fresh container.
        if let Chat::Channel {
            creator,
            megagroup,
            forum,
            monoforum,
            admin_rights,
            ..
        } = &mut channel
        {
            *creator = false;
            *megagroup = false;
            *forum = false;
            *monoforum = false;
            *admin_rights = None;
        }
        client.fetch_peers(&[], &[channel]).await.unwrap();
        let dispatcher = client.inner.dispatcher.lock().await;
        assert!(!dispatcher.context.forum_chat_ids.contains(&peer_id));
        assert!(!dispatcher.context.direct_chat_ids.contains(&peer_id));
        assert!(!dispatcher.context.supergroup_chat_ids.contains(&peer_id));
        assert!(!dispatcher.context.admin_chat_ids.contains(&peer_id));
    }

    #[test]
    fn difference_encrypted_messages_are_dispatched_not_dropped() {
        let step = common_difference_step(
            updates_types::Difference::Difference {
                topics: None,
                new_messages: vec![tl_message(1, "plain")],
                new_encrypted_messages: vec![Box::new(
                    mgngram_tl::generated::types::EncryptedMessage::EncryptedMessage {
                        random_id: 9,
                        chat_id: 3,
                        date: 1_700_000_000,
                        bytes: vec![1, 2, 3],
                        file: Box::new(
                            mgngram_tl::generated::types::EncryptedFile::EncryptedFileEmpty,
                        ),
                    },
                )],
                other_updates: vec![],
                chats: vec![],
                users: vec![],
                state: Box::new(updates_types::State::State {
                    pts: 104,
                    qts: 7,
                    date: 11,
                    seq: 4,
                    unread_count: 0,
                }),
            },
            (101, 6, 9),
        );
        let DifferenceBatch::Advance { updates, .. } = &step.batches[0] else {
            panic!("expected an Advance batch");
        };
        assert_eq!(updates.len(), 2);
        assert!(matches!(
            updates[1],
            TlUpdate::UpdateNewEncryptedMessage { qts: 7, .. }
        ));
    }

    struct ContinuationFetcher {
        always: bool,
    }

    impl DifferenceFetcher for ContinuationFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            let always = self.always;
            Box::pin(async move {
                let batches = match request {
                    DifferenceRequest::Common { pts: 101, .. } => vec![
                        DifferenceBatch::Advance {
                            state: UpdateState {
                                id: 0,
                                pts: Some(102),
                                ..UpdateState::default()
                            },
                            updates: vec![],
                            users: vec![],
                            chats: vec![],
                        },
                        DifferenceBatch::Continue {
                            request: DifferenceRequest::Common {
                                pts: 102,
                                qts: 0,
                                date: 1_700_000_000,
                            },
                        },
                    ],
                    DifferenceRequest::Common { pts, .. } if always => {
                        vec![DifferenceBatch::Continue {
                            request: DifferenceRequest::Common {
                                pts: pts + 1,
                                qts: 0,
                                date: 1_700_000_000,
                            },
                        }]
                    }
                    DifferenceRequest::Common { .. } => vec![DifferenceBatch::Advance {
                        state: UpdateState {
                            id: 0,
                            pts: Some(103),
                            ..UpdateState::default()
                        },
                        updates: vec![],
                        users: vec![],
                        chats: vec![],
                    }],
                    _ => vec![],
                };
                Ok(batches)
            })
        }
    }

    #[tokio::test]
    async fn recovery_follows_continuation_and_reports_bound() {
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        client
            .set_difference_fetcher(Arc::new(ContinuationFetcher { always: false }))
            .await;
        let outcome = client.recover_gaps(None).await.unwrap();
        assert_eq!(outcome.incomplete_recovery.len(), 0);
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage.get_update_states(Some(&[0])).unwrap()[0].pts,
            Some(103)
        );
        drop(storage);

        // A fetcher that always continues hits the declared bound and
        // the unfinished request is reported, not claimed recovered.
        client
            .set_difference_fetcher(Arc::new(ContinuationFetcher { always: true }))
            .await;
        let outcome = client.recover_gaps(None).await.unwrap();
        assert_eq!(outcome.incomplete_recovery.len(), 1);
    }

    #[tokio::test]
    async fn channel_deletion_applies_after_successful_batches() {
        let channel_stream = ZERO_CHANNEL_ID - 55;
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: channel_stream,
                pts: Some(10),
                ..UpdateState::default()
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![
                    DifferenceBatch::Advance {
                        state: UpdateState {
                            id: channel_stream,
                            pts: Some(11),
                            ..UpdateState::default()
                        },
                        updates: vec![TlUpdate::UpdateNewChannelMessage {
                            message: tl_message(11, "last slice"),
                            pts: 11,
                            pts_count: 0,
                        }],
                        users: vec![],
                        chats: vec![],
                    },
                    DifferenceBatch::DeleteStream { id: channel_stream },
                ],
                requests,
            }))
            .await;
        client.recover_gaps(None).await.unwrap();
        // The successful slice was delivered, and processing it did
        // not recreate the deleted stream.
        assert_eq!(seen.lock().unwrap().as_slice(), ["last slice"]);
        let storage = client.inner.storage.lock().await;
        assert_eq!(
            storage
                .get_update_states(Some(&[channel_stream]))
                .unwrap()
                .len(),
            0
        );
    }

    fn fast_policy(max_attempts: u32) -> ReconnectPolicy {
        ReconnectPolicy {
            max_attempts,
            initial_delay: std::time::Duration::ZERO,
            max_delay: std::time::Duration::ZERO,
        }
    }

    #[tokio::test]
    async fn reconnect_loop_retries_then_succeeds_within_limit() {
        let stopping = Mutex::new(false);
        let notify = Notify::new();
        let calls = Arc::new(StdMutex::new(0u32));
        let counter = Arc::clone(&calls);
        let (attempts, _) = run_reconnect_loop(fast_policy(10), &stopping, &notify, move || {
            let counter = Arc::clone(&counter);
            async move {
                let mut calls = counter.lock().unwrap();
                *calls += 1;
                if *calls < 3 {
                    Err(ClientError::Session(SessionError::Timeout))
                } else {
                    Ok(UpdatesOutcome::default())
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(attempts, 3);
        assert_eq!(*calls.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn reconnect_loop_exhausts_declared_limit() {
        let stopping = Mutex::new(false);
        let notify = Notify::new();
        let calls = Arc::new(StdMutex::new(0u32));
        let counter = Arc::clone(&calls);
        let result = run_reconnect_loop(fast_policy(4), &stopping, &notify, move || {
            let counter = Arc::clone(&counter);
            async move {
                *counter.lock().unwrap() += 1;
                Err(ClientError::Session(SessionError::Timeout))
            }
        })
        .await;
        assert!(matches!(
            result,
            Err(ClientError::ReconnectExhausted { attempts: 4 })
        ));
        assert_eq!(*calls.lock().unwrap(), 4);
    }

    #[tokio::test]
    async fn terminal_auth_failure_never_enters_backoff_loop() {
        let stopping = Mutex::new(false);
        let notify = Notify::new();
        let calls = Arc::new(StdMutex::new(0u32));
        let counter = Arc::clone(&calls);
        let result = run_reconnect_loop(fast_policy(10), &stopping, &notify, move || {
            let counter = Arc::clone(&counter);
            async move {
                *counter.lock().unwrap() += 1;
                Err(ClientError::Session(SessionError::Rpc {
                    code: 401,
                    message: "AUTH_KEY_UNREGISTERED".to_owned(),
                }))
            }
        })
        .await;
        assert!(matches!(result, Err(ClientError::ReauthRequired(_))));
        // One attempt only: no backoff loop on a final auth failure.
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn stop_during_backoff_ends_loop_cleanly() {
        let stopping = Arc::new(Mutex::new(false));
        let notify = Arc::new(Notify::new());
        let policy = ReconnectPolicy {
            max_attempts: 10,
            initial_delay: std::time::Duration::from_secs(60),
            max_delay: std::time::Duration::from_secs(60),
        };
        let loop_stopping = Arc::clone(&stopping);
        let loop_notify = Arc::clone(&notify);
        let task = tokio::spawn(async move {
            run_reconnect_loop(policy, &loop_stopping, &loop_notify, || async {
                Ok(UpdatesOutcome::default())
            })
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        *stopping.lock().await = true;
        notify.notify_waiters();
        let result = tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(result, Err(ClientError::ReconnectStopped)));
    }

    #[tokio::test]
    async fn stop_before_backoff_wait_never_sleeps_through_it() {
        // A stop that landed while an attempt was in flight notified
        // waiters that did not exist yet; the next backoff wait must
        // observe the stopping flag instead of sleeping the full
        // declared delay with the reconnect owner still claimed.
        let stopping = Mutex::new(true);
        let notify = Notify::new();
        let policy = ReconnectPolicy {
            max_attempts: 10,
            initial_delay: std::time::Duration::from_secs(60),
            max_delay: std::time::Duration::from_secs(60),
        };
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            run_reconnect_loop(policy, &stopping, &notify, || async {
                Ok(UpdatesOutcome::default())
            }),
        )
        .await
        .expect("a stopped loop must not sleep through the backoff");
        assert!(matches!(result, Err(ClientError::ReconnectStopped)));
    }

    #[tokio::test]
    async fn stop_session_ends_tasks_and_names_state() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client.inner.flags.lock().await.phase = Phase::Connected;
        let dummy = |client: &Client<MemoryStorage>| {
            let _ = client;
            tokio::spawn(async {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            })
        };
        *client
            .inner
            .pump
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy(&client));
        *client
            .inner
            .ping
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy(&client));
        *client
            .inner
            .reconnect_task
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy(&client));
        client.stop_session().await;
        assert_eq!(
            client.connection_state().await,
            ConnectionState::Disconnected
        );
        assert!(
            client
                .inner
                .pump
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
        assert!(
            client
                .inner
                .ping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
        assert!(
            client
                .inner
                .reconnect_task
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
        assert!(*client.inner.stopping.lock().await);
    }

    #[tokio::test]
    async fn resume_from_persisted_state_never_redelivers_confirmed() {
        let mut cfg = config();
        cfg.skip_updates = false;
        let client = Client::new(cfg, authorized_storage());
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .process_updates_body(&message_container(101, 1, "before drop"))
            .await
            .unwrap();
        // Reconnect recovery resumes from the persisted cursor: the
        // request carries pts 101, missed 102 arrives through the
        // difference, then newer 103 delivers after it.
        let requests = Arc::new(StdMutex::new(Vec::new()));
        client
            .set_difference_fetcher(Arc::new(RecordedFetcher {
                batches: vec![DifferenceBatch::Container(short_container(102, "missed"))],
                requests: Arc::clone(&requests),
            }))
            .await;
        client.recover_gaps(None).await.unwrap();
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            [DifferenceRequest::Common {
                pts: 101,
                qts: 0,
                date: 1_700_000_000,
            }]
        );
        client
            .process_updates_body(&message_container(103, 2, "newer"))
            .await
            .unwrap();
        // The confirmed pre-drop event is not redelivered.
        let outcome = client
            .process_updates_body(&message_container(101, 1, "before drop"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 0);
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            ["before drop", "missed", "newer"]
        );
    }

    fn install_dummy_saver(client: &Client<MemoryStorage>) {
        *client
            .inner
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(tokio::spawn(async {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }));
    }

    #[tokio::test]
    async fn stop_after_reconnect_exhaustion_closes_storage_and_saver() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        install_dummy_saver(&client);
        // Exhaustion leaves the client Disconnected with storage open
        // and the saver still running.
        client.inner.flags.lock().await.phase = Phase::Disconnected;
        client.stop().await.unwrap();
        assert!(!client.inner.flags.lock().await.storage_open);
        assert!(
            client
                .inner
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
    }

    #[tokio::test]
    async fn stop_and_disconnect_close_storage_from_reauth_required() {
        for use_stop in [true, false] {
            let client = Client::new(config(), authorized_storage());
            client.load_session().await.unwrap();
            install_dummy_saver(&client);
            client.inner.flags.lock().await.phase = Phase::ReauthRequired;
            if use_stop {
                client.stop().await.unwrap();
            } else {
                client.disconnect().await.unwrap();
            }
            assert!(!client.inner.flags.lock().await.storage_open);
            assert!(
                client
                    .inner
                    .saver
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .is_none()
            );
            assert_eq!(
                client.connection_state().await,
                ConnectionState::Disconnected
            );
        }
    }

    #[tokio::test]
    async fn stop_session_then_stop_closes_storage() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        install_dummy_saver(&client);
        client.inner.flags.lock().await.phase = Phase::Initialized;
        client.stop_session().await;
        client.stop().await.unwrap();
        assert!(!client.inner.flags.lock().await.storage_open);
        assert!(
            client
                .inner
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
    }

    /// Storage whose first save fails, to prove a failed shutdown
    /// stays retryable instead of recording a closure that never
    /// happened.
    struct FailFirstSaveStorage {
        inner: MemoryStorage,
        fail_save: Arc<std::sync::atomic::AtomicBool>,
    }

    impl Storage for FailFirstSaveStorage {
        fn open(&mut self) -> Result<(), StorageError> {
            self.inner.open()
        }
        fn save(&mut self) -> Result<(), StorageError> {
            if self
                .fail_save
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(StorageError::Engine("save failed".to_owned()));
            }
            self.inner.save()
        }
        fn close(&mut self) -> Result<(), StorageError> {
            self.inner.close()
        }
        fn delete(&mut self) -> Result<(), StorageError> {
            self.inner.delete()
        }
        fn session(&self) -> Result<SessionData, StorageError> {
            self.inner.session()
        }
        fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
            self.inner.set_session(data)
        }
        fn update_peers(
            &mut self,
            peers: &[crate::storage::PeerRecord],
        ) -> Result<(), StorageError> {
            self.inner.update_peers(peers)
        }
        fn get_peer_by_id(
            &self,
            peer_id: i64,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_id(peer_id)
        }
        fn get_peer_by_username(
            &self,
            username: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_username(username)
        }
        fn get_peer_by_phone_number(
            &self,
            phone_number: &str,
        ) -> Result<Option<crate::storage::PeerRecord>, StorageError> {
            self.inner.get_peer_by_phone_number(phone_number)
        }
        fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
            self.inner.get_update_states(ids)
        }
        fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
            self.inner.set_update_states(states)
        }
        fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
            self.inner.delete_update_states(ids)
        }
    }

    #[tokio::test]
    async fn failed_storage_shutdown_stays_open_and_retryable() {
        let fail_save = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let client = Client::new(
            config(),
            FailFirstSaveStorage {
                inner: authorized_storage(),
                fail_save,
            },
        );
        client.load_session().await.unwrap();
        assert!(client.stop().await.is_err());
        // The save failed, so the storage is still recorded open and
        // a later stop retries the save and close instead of
        // reporting a closure that never happened.
        assert!(client.inner.flags.lock().await.storage_open);
        client.stop().await.unwrap();
        assert!(!client.inner.flags.lock().await.storage_open);
    }

    #[tokio::test]
    async fn initialize_installs_saver_that_stop_session_ends() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        client.inner.flags.lock().await.phase = Phase::Connected;
        client.initialize().await.unwrap();
        assert!(
            client
                .inner
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_some()
        );
        client.stop_session().await;
        assert!(
            client
                .inner
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
    }

    #[tokio::test]
    async fn second_reconnect_loop_is_rejected() {
        let mut cfg = config();
        cfg.reconnect = ReconnectPolicy {
            max_attempts: 10,
            initial_delay: std::time::Duration::from_secs(60),
            max_delay: std::time::Duration::from_secs(60),
        };
        let client = Client::new(cfg, authorized_storage());
        client.load_session().await.unwrap();
        let first_client = client.clone();
        let first = tokio::spawn(async move { first_client.reconnect().await });
        // Wait until the first loop owns the Reconnecting phase.
        for _ in 0..100 {
            if client.connection_state().await == ConnectionState::Reconnecting {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(
            client.connection_state().await,
            ConnectionState::Reconnecting
        );
        let second = tokio::time::timeout(std::time::Duration::from_secs(2), client.reconnect())
            .await
            .expect("second reconnect must not start a second loop");
        assert!(matches!(second, Err(ClientError::ConnectionState(_))));
        client.stop_session().await;
        let first_result = tokio::time::timeout(std::time::Duration::from_secs(2), first)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(first_result, Err(ClientError::ReconnectStopped)));
    }

    #[tokio::test]
    async fn stop_invalidates_a_pending_operation_generation() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let generation = {
            let mut flags = client.inner.flags.lock().await;
            flags.generation += 1;
            flags.generation
        };
        client.stop_session().await;
        // The pending completion's generation no longer owns the
        // client, so its install and commit checks reject it.
        assert_ne!(client.inner.flags.lock().await.generation, generation);
    }

    #[tokio::test]
    async fn stale_failed_attempt_cleanup_never_takes_new_connection_resources() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let dummy = || {
            tokio::spawn(async {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            })
        };
        // A reconnect attempt claims its generation and installs the
        // resources its failed connect left behind.
        let generation = {
            let mut flags = client.inner.flags.lock().await;
            flags.phase = Phase::Reconnecting;
            flags.generation += 1;
            flags.generation
        };
        *client
            .inner
            .pump
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy());
        *client
            .inner
            .ping
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy());
        // The failed attempt pauses before its cleanup runs. The
        // ownership decision must be made when the resources are
        // removed, not carried over from before the pause.
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let cleanup_client = client.clone();
        let cleanup = tokio::spawn(async move {
            let _ = released.await;
            cleanup_client.cleanup_failed_attempt(generation).await;
        });
        // While it is paused, the client stops and a new connection
        // claims a fresh generation and installs its own resources.
        client.stop_session().await;
        {
            let mut flags = client.inner.flags.lock().await;
            flags.phase = Phase::Connected;
            flags.generation += 1;
        }
        *client
            .inner
            .pump
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy());
        *client
            .inner
            .ping
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(dummy());
        // Only now does the stale cleanup run: the new connection's
        // pump and ping are not its to take or stop.
        release.send(()).unwrap();
        cleanup.await.unwrap();
        {
            let pump = client
                .inner
                .pump
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert!(pump.as_ref().is_some_and(|handle| !handle.is_finished()));
        }
        {
            let ping = client
                .inner
                .ping
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert!(ping.as_ref().is_some_and(|handle| !handle.is_finished()));
        }
        client.stop_session().await;
    }

    #[tokio::test]
    async fn pump_scheduled_reconnect_cannot_resurrect_a_stopped_client() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        // The pump schedules reconnection bound to the generation of
        // the connection whose transport dropped.
        let scheduled = {
            let mut flags = client.inner.flags.lock().await;
            flags.phase = Phase::Reconnecting;
            flags.generation += 1;
            flags.generation
        };
        // The stop lands before the scheduled task runs, however the
        // task handle was stored; the task must not claim ownership.
        client.stop_session().await;
        let result = client.reconnect_scheduled(scheduled).await;
        assert!(matches!(result, Err(ClientError::ReconnectStopped)));
        assert_eq!(
            client.connection_state().await,
            ConnectionState::Disconnected
        );
        assert!(
            client
                .inner
                .reconnect_owner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_none()
        );
    }

    #[tokio::test]
    async fn transport_close_before_commit_is_recorded_against_the_generation() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        // A reconnect attempt installed its session and pump, but has
        // not committed the connected phase yet.
        let generation = {
            let mut flags = client.inner.flags.lock().await;
            flags.phase = Phase::Reconnecting;
            flags.generation += 1;
            flags.generation
        };
        let (updates_tx, updates_rx) =
            mpsc::channel::<Vec<u8>>(crate::session::session::UPDATES_CHANNEL_CAPACITY);
        client.spawn_updates_pump(generation, updates_rx);
        // The transport terminates before the commit: the pump
        // records it against the attempt generation instead of
        // discarding it, so the commit check refuses the dead
        // transport.
        drop(updates_tx);
        let mut recorded = false;
        for _ in 0..100 {
            if client.inner.flags.lock().await.transport_dead_generation == Some(generation) {
                recorded = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(recorded, "transport death must be recorded, not discarded");
        client.stop_session().await;
    }

    struct ContinueThenDeliverFetcher {
        fetches: Arc<StdMutex<u32>>,
    }

    impl DifferenceFetcher for ContinueThenDeliverFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            let mut fetches = self.fetches.lock().unwrap();
            *fetches += 1;
            let batches = if *fetches <= 6 {
                vec![DifferenceBatch::Continue { request }]
            } else {
                vec![DifferenceBatch::Container(short_container(102, "missed"))]
            };
            Box::pin(async move { Ok(batches) })
        }
    }

    #[tokio::test]
    async fn resume_incomplete_recovery_delivers_without_new_traffic() {
        let mut cfg = config();
        cfg.skip_updates = false;
        let client = Client::new(cfg, authorized_storage());
        client.load_session().await.unwrap();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |event| {
                    if let crate::handlers::Event::Message(view) = event {
                        sink.lock().unwrap().push(view.text.clone());
                    }
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        client
            .process_updates_body(&message_container(101, 1, "before drop"))
            .await
            .unwrap();
        let fetches = Arc::new(StdMutex::new(0u32));
        client
            .set_difference_fetcher(Arc::new(ContinueThenDeliverFetcher {
                fetches: Arc::clone(&fetches),
            }))
            .await;
        // One recovery pass stops at its round bound, unfinished.
        let outcome = client.recover_gaps(None).await.unwrap();
        assert_eq!(outcome.incomplete_recovery.len(), 1);
        assert_eq!(seen.lock().unwrap().as_slice(), ["before drop"]);
        // The pump's resume passes finish it with no live traffic.
        let resumed = client.resume_incomplete_recovery(outcome).await.unwrap();
        assert_eq!(resumed.incomplete_recovery.len(), 0);
        assert_eq!(seen.lock().unwrap().as_slice(), ["before drop", "missed"]);
    }
    fn banned_rights(
        view_messages: bool,
        send_messages: bool,
        until_date: i32,
    ) -> mgngram_tl::generated::types::ChatBannedRights {
        mgngram_tl::generated::types::ChatBannedRights::ChatBannedRights {
            view_messages,
            send_messages,
            send_media: false,
            send_stickers: false,
            send_gifs: false,
            send_games: false,
            send_inline: false,
            embed_links: false,
            send_polls: false,
            change_info: false,
            invite_users: false,
            pin_messages: false,
            manage_topics: false,
            send_photos: false,
            send_videos: false,
            send_roundvideos: false,
            send_audios: false,
            send_voices: false,
            send_docs: false,
            send_plain: false,
            edit_rank: false,
            send_reactions: false,
            manage_linked_peers: false,
            until_date,
        }
    }

    fn restricted_channel_update(qts: i32) -> Update {
        use mgngram_tl::generated::types::{ChannelParticipant, Peer as TlPeer};
        Update::UpdateChannelParticipant {
            via_chatlist: false,
            channel_id: 55,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 7,
            prev_participant: Some(Box::new(ChannelParticipant::ChannelParticipant {
                user_id: 7,
                date: 1_700_000_000,
                subscription_until_date: None,
                rank: Some("member-rank".to_owned()),
            })),
            new_participant: Some(Box::new(ChannelParticipant::ChannelParticipantBanned {
                left: false,
                peer: Box::new(TlPeer::PeerUser { user_id: 7 }),
                kicked_by: 99,
                date: 1_700_000_100,
                banned_rights: Box::new(banned_rights(false, true, 1_700_100_000)),
                rank: None,
            })),
            invite: None,
            qts,
        }
    }

    fn updates_container(updates: Vec<Update>, seq: i32) -> Vec<u8> {
        let container = Updates::Updates {
            updates: updates.into_iter().map(Box::new).collect(),
            users: vec![],
            chats: vec![],
            date: 1_700_000_100,
            seq,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        body
    }

    async fn cache_all_decisions(client: &Client<MemoryStorage>, chat_id: i64, user_id: i64) {
        assert!(
            client
                .cache_member_decision(
                    MemberCacheScope::Rank,
                    Some(chat_id),
                    user_id,
                    MemberCacheDecision::Rank(Some("admin".to_owned())),
                    None,
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .cache_member_decision(
                    MemberCacheScope::Mute,
                    Some(chat_id),
                    user_id,
                    MemberCacheDecision::Muted(false),
                    None,
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .cache_member_decision(
                    MemberCacheScope::GlobalBan,
                    None,
                    user_id,
                    MemberCacheDecision::GlobalBanned(false),
                    None,
                )
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn chat_member_event_invalidates_rank_mute_and_gban_before_handlers() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let chat_id = ZERO_CHANNEL_ID - 55;
        cache_all_decisions(&client, chat_id, 7).await;
        // An unrelated message must not invalidate anything.
        client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        assert!(
            client
                .member_decision(MemberCacheScope::Rank, Some(chat_id), 7)
                .await
                .unwrap()
                .is_some()
        );
        // A panicking chat-member handler cannot leave stale decisions:
        // invalidation already ran before delivery.
        client
            .add_handler(
                Handler::new(HandlerKind::ChatMemberUpdated, |_| {
                    panic!("handler failure")
                }),
                0,
            )
            .await;
        let outcome = client
            .process_updates_body(&updates_container(vec![restricted_channel_update(1)], 2))
            .await
            .unwrap();
        assert_eq!(outcome.handler_panics, 1);
        assert_eq!(outcome.member_cache_invalidations.len(), 1);
        let invalidation = &outcome.member_cache_invalidations[0];
        assert_eq!(invalidation.chat_id, chat_id);
        assert_eq!(invalidation.user_id, Some(7));
        assert_eq!(invalidation.actor_id, Some(99));
        assert_eq!(invalidation.qts, Some(1));
        assert_eq!(invalidation.old_status, Some("member"));
        assert_eq!(invalidation.new_status, Some("restricted"));
        for (scope, chat) in [
            (MemberCacheScope::Rank, Some(chat_id)),
            (MemberCacheScope::Mute, Some(chat_id)),
            (MemberCacheScope::GlobalBan, None),
        ] {
            assert_eq!(
                client.member_decision(scope, chat, 7).await.unwrap(),
                None,
                "{scope:?} decision must be invalidated"
            );
        }
        // A decision known to predate the confirmed change is refused,
        // with or without a claimed qts; one observed at the change is
        // stored.
        assert!(
            !client
                .cache_member_decision(
                    MemberCacheScope::Mute,
                    Some(chat_id),
                    7,
                    MemberCacheDecision::Muted(false),
                    None,
                )
                .await
                .unwrap()
        );
        assert!(
            !client
                .cache_member_decision(
                    MemberCacheScope::Mute,
                    Some(chat_id),
                    7,
                    MemberCacheDecision::Muted(false),
                    Some(0),
                )
                .await
                .unwrap()
        );
        assert!(
            client
                .cache_member_decision(
                    MemberCacheScope::Mute,
                    Some(chat_id),
                    7,
                    MemberCacheDecision::Muted(true),
                    Some(1),
                )
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn self_demotion_clears_admin_fact_and_redelivery_keeps_newer_state() {
        use mgngram_tl::generated::types::ChatParticipant;
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        // Account id 42 administers basic group -77.
        {
            let mut dispatcher = client.inner.dispatcher.lock().await;
            dispatcher.context.admin_chat_ids.insert(-77);
        }
        let demotion = Update::UpdateChatParticipant {
            chat_id: 77,
            date: 1_700_000_100,
            actor_id: 99,
            user_id: 42,
            prev_participant: Some(Box::new(ChatParticipant::ChatParticipantAdmin {
                user_id: 42,
                inviter_id: 99,
                date: 1_700_000_000,
                rank: Some("boss".to_owned()),
            })),
            new_participant: Some(Box::new(ChatParticipant::ChatParticipant {
                user_id: 42,
                inviter_id: 99,
                date: 1_700_000_000,
                rank: None,
            })),
            invite: None,
            qts: 5,
        };
        let batch = |update: Update| DifferenceBatch::Advance {
            state: UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(5),
                date: Some(1_700_000_100),
                seq: Some(1),
            },
            updates: vec![update],
            users: vec![],
            chats: vec![],
        };
        let (outcome, _, _) = client
            .process_pending(Pending::Batch(batch(demotion.clone())))
            .await
            .unwrap();
        assert_eq!(outcome.member_cache_invalidations.len(), 1);
        assert!(
            !client
                .inner
                .dispatcher
                .lock()
                .await
                .context
                .admin_chat_ids
                .contains(&-77)
        );
        // Refresh after the event, then redeliver the same difference:
        // neither the refreshed decision nor a fresher admin fact may
        // flip back to the older state.
        assert!(
            client
                .cache_member_decision(
                    MemberCacheScope::Rank,
                    Some(-77),
                    42,
                    MemberCacheDecision::Rank(None),
                    Some(5),
                )
                .await
                .unwrap()
        );
        {
            let mut dispatcher = client.inner.dispatcher.lock().await;
            dispatcher.context.admin_chat_ids.insert(-77);
        }
        client
            .process_pending(Pending::Batch(batch(demotion)))
            .await
            .unwrap();
        assert_eq!(
            client
                .member_decision(MemberCacheScope::Rank, Some(-77), 42)
                .await
                .unwrap(),
            Some(MemberCacheDecision::Rank(None))
        );
        assert!(
            client
                .inner
                .dispatcher
                .lock()
                .await
                .context
                .admin_chat_ids
                .contains(&-77)
        );
    }

    struct AdvanceFetcher {
        update: Update,
    }

    impl DifferenceFetcher for AdvanceFetcher {
        fn fetch(&self, _request: DifferenceRequest) -> FetchFuture<'_> {
            let batches = vec![DifferenceBatch::Advance {
                state: UpdateState {
                    id: 0,
                    pts: Some(101),
                    qts: Some(1),
                    date: Some(1_700_000_100),
                    seq: Some(2),
                },
                updates: vec![self.update.clone()],
                users: vec![],
                chats: vec![],
            }];
            Box::pin(async move { Ok(batches) })
        }
    }

    #[tokio::test]
    async fn catchup_compensation_drops_cache_after_lost_delivery() {
        // Simulate the crash window: stream state already confirms the
        // participant change, but no handler ever ran in this client
        // and decisions cached before it are still held.
        let mut storage = authorized_storage();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(101),
                qts: Some(0),
                date: Some(1_700_000_000),
                seq: Some(1),
            }])
            .unwrap();
        let client = Client::new(config(), storage);
        client.load_session().await.unwrap();
        let chat_id = ZERO_CHANNEL_ID - 55;
        cache_all_decisions(&client, chat_id, 7).await;
        {
            let mut dispatcher = client.inner.dispatcher.lock().await;
            dispatcher.context.admin_chat_ids.insert(chat_id);
        }
        client
            .set_difference_fetcher(Arc::new(AdvanceFetcher {
                update: restricted_channel_update(1),
            }))
            .await;
        let outcome = client.recover_gaps(None).await.unwrap();
        assert!(outcome.member_cache_compensated);
        assert_eq!(outcome.member_cache_invalidations.len(), 1);
        for (scope, chat) in [
            (MemberCacheScope::Rank, Some(chat_id)),
            (MemberCacheScope::Mute, Some(chat_id)),
            (MemberCacheScope::GlobalBan, None),
        ] {
            assert_eq!(client.member_decision(scope, chat, 7).await.unwrap(), None);
        }
        assert!(
            !client
                .inner
                .dispatcher
                .lock()
                .await
                .context
                .admin_chat_ids
                .contains(&chat_id)
        );
        // Compensation is idempotent with nothing refreshed between.
        assert_eq!(client.compensate_member_cache().await, 0);
        assert_eq!(client.compensate_member_cache().await, 0);
    }

    #[tokio::test]
    async fn restart_load_session_compensates_member_cache() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        cache_all_decisions(&client, -77, 7).await;
        {
            let mut dispatcher = client.inner.dispatcher.lock().await;
            dispatcher.context.admin_chat_ids.insert(-77);
        }
        client.load_session().await.unwrap();
        assert_eq!(
            client
                .member_decision(MemberCacheScope::Rank, Some(-77), 7)
                .await
                .unwrap(),
            None
        );
        assert!(
            !client
                .inner
                .dispatcher
                .lock()
                .await
                .context
                .admin_chat_ids
                .contains(&-77)
        );
    }

    #[tokio::test]
    async fn legacy_rank_and_default_banned_rights_invalidate() {
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        cache_all_decisions(&client, -77, 7).await;
        let outcome = client
            .process_updates_body(&updates_container(
                vec![Update::UpdateChatParticipantRank {
                    chat_id: 77,
                    user_id: 7,
                    rank: "new-rank".to_owned(),
                    version: 2,
                }],
                1,
            ))
            .await
            .unwrap();
        assert_eq!(outcome.member_cache_invalidations.len(), 1);
        assert_eq!(
            client
                .member_decision(MemberCacheScope::Rank, Some(-77), 7)
                .await
                .unwrap(),
            None
        );
        assert!(
            client
                .member_decision(MemberCacheScope::Mute, Some(-77), 7)
                .await
                .unwrap()
                .is_some()
        );
        let outcome = client
            .process_updates_body(&updates_container(
                vec![Update::UpdateChatDefaultBannedRights {
                    peer: Box::new(Peer::PeerChat { chat_id: 77 }),
                    default_banned_rights: Box::new(banned_rights(false, true, 0)),
                    version: 3,
                }],
                2,
            ))
            .await
            .unwrap();
        assert_eq!(outcome.member_cache_invalidations.len(), 1);
        assert_eq!(outcome.member_cache_invalidations[0].user_id, None);
        assert_eq!(
            client
                .member_decision(MemberCacheScope::Mute, Some(-77), 7)
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn member_cache_key_validation_is_named() {
        let client = Client::new(config(), authorized_storage());
        assert!(matches!(
            client
                .cache_member_decision(
                    MemberCacheScope::GlobalBan,
                    Some(-77),
                    7,
                    MemberCacheDecision::GlobalBanned(true),
                    None,
                )
                .await,
            Err(ClientError::InvalidMemberCacheKey(_))
        ));
        assert!(matches!(
            client
                .cache_member_decision(
                    MemberCacheScope::Rank,
                    Some(-77),
                    7,
                    MemberCacheDecision::Muted(true),
                    None,
                )
                .await,
            Err(ClientError::InvalidMemberCacheKey(_))
        ));
    }

    #[tokio::test]
    async fn handler_runs_without_streams_or_storage_locks() {
        // Issue #26 item 10: a synchronous callback must be able to
        // take the streams/storage locks instead of deadlocking
        // against the pump holding them across dispatch.
        let client = Client::new(config(), authorized_storage());
        client.load_session().await.unwrap();
        let probe = client.clone();
        let locks_free = Arc::new(StdMutex::new(false));
        let sink = Arc::clone(&locks_free);
        client
            .add_handler(
                Handler::new(HandlerKind::Message, move |_event| {
                    let streams_free = probe.inner.streams.try_lock().is_ok();
                    let storage_free = probe.inner.storage.try_lock().is_ok();
                    *sink.lock().unwrap() = streams_free && storage_free;
                    Propagation::NextGroup
                }),
                0,
            )
            .await;
        let outcome = client
            .process_updates_body(&message_container(101, 1, "hello"))
            .await
            .unwrap();
        assert_eq!(outcome.handlers_ran, 1);
        assert!(*locks_free.lock().unwrap());
    }

    #[test]
    #[allow(clippy::cast_possible_wrap)]
    fn member_cache_bounds_evict_decisions_and_floor_guards() {
        // Issue #26 item 9: decisions evict oldest-first at the
        // declared capacity and read as unknown afterwards.
        let mut cache = MemberCache::default();
        for user in 1..=(MEMBER_CACHE_CAPACITY as i64 + 3) {
            cache.insert_entry(
                (MemberCacheScope::GlobalBan, None, user),
                MemberCacheEntry {
                    decision: MemberCacheDecision::GlobalBanned(false),
                    observed_qts: None,
                },
            );
        }
        assert_eq!(cache.entries.len(), MEMBER_CACHE_CAPACITY);
        assert!(
            !cache
                .entries
                .contains_key(&(MemberCacheScope::GlobalBan, None, 1))
        );
        assert!(cache.entries.contains_key(&(
            MemberCacheScope::GlobalBan,
            None,
            MEMBER_CACHE_CAPACITY as i64 + 3
        )));

        // Participant guards reset behind a floor at capacity: the
        // map stays bounded, cached decisions drop, and a pre-reset
        // observation is refused for any member (known_qts floor),
        // so eviction never reopens a stale-decision window.
        let mut cache = MemberCache::default();
        cache.insert_entry(
            (MemberCacheScope::GlobalBan, None, 7),
            MemberCacheEntry {
                decision: MemberCacheDecision::GlobalBanned(false),
                observed_qts: Some(1),
            },
        );
        for user in 1..=(PARTICIPANT_QTS_CAPACITY as i64) {
            cache.note_participant_qts(-100, user, 500);
        }
        assert_eq!(cache.last_participant_qts.len(), PARTICIPANT_QTS_CAPACITY);
        assert_eq!(
            cache.known_qts(MemberCacheScope::GlobalBan, None, 7),
            Some(500)
        );
        cache.note_participant_qts(-100, PARTICIPANT_QTS_CAPACITY as i64 + 1, 501);
        assert!(cache.last_participant_qts.len() <= PARTICIPANT_QTS_CAPACITY);
        assert!(cache.entries.is_empty());
        assert_eq!(
            cache.known_qts(MemberCacheScope::GlobalBan, None, 7),
            Some(500)
        );
        assert_eq!(
            cache.known_qts(MemberCacheScope::Rank, Some(-100), 7),
            Some(500)
        );

        // Legacy version guards reset behind a floor the same way.
        let mut cache = MemberCache::default();
        let mut dispatcher = Dispatcher::new();
        for chat in 1..=(LEGACY_VERSION_CAPACITY as i64) {
            cache.note_legacy_version(&mut dispatcher, -chat, 40);
        }
        cache.note_legacy_version(&mut dispatcher, -(LEGACY_VERSION_CAPACITY as i64 + 1), 41);
        assert!(cache.last_legacy_version.len() <= LEGACY_VERSION_CAPACITY);
        assert_eq!(cache.legacy_version(-1), Some(40));
    }

    #[test]
    #[allow(clippy::cast_possible_wrap)]
    fn legacy_reset_clears_admin_facts_so_low_version_demotion_is_not_stale() {
        // Legacy versions are per-chat counters: a reset floor raised
        // by other chats must not leave a stale admin positive behind
        // when a genuine demotion arrives at a low version.
        use mgngram_tl::generated::types::Update as TlUpdate;
        let mut dispatcher = Dispatcher::new();
        dispatcher.context.me_id = Some(42);
        dispatcher.context.admin_chat_ids.insert(-77);
        let mut cache = MemberCache::default();
        cache.note_legacy_version(&mut dispatcher, -77, 3);
        for chat in 1..(LEGACY_VERSION_CAPACITY as i64) {
            cache.note_legacy_version(&mut dispatcher, -1000 - chat, 40);
        }
        // One more distinct chat triggers the capacity reset.
        cache.note_legacy_version(&mut dispatcher, -9999, 41);
        let mut outcome = UpdatesOutcome::default();
        apply_legacy_member_update(
            &mut dispatcher,
            &mut cache,
            &TlUpdate::UpdateChatParticipantAdmin {
                chat_id: 77,
                user_id: 42,
                is_admin: false,
                version: 4,
            },
            &mut outcome,
        );
        assert!(!dispatcher.context.admin_chat_ids.contains(&-77));
    }

    #[test]
    #[allow(clippy::cast_possible_wrap)]
    fn participant_floor_blocks_stale_redelivery_after_reset() {
        // After a participant-qts reset, a redelivered pre-reset
        // update must not flip a refreshed admin fact: the floor
        // counts as the last qts even when the guard was evicted.
        use mgngram_tl::generated::types::{ChatParticipant, Update as TlUpdate};
        let mut dispatcher = Dispatcher::new();
        dispatcher.context.me_id = Some(42);
        let mut cache = MemberCache::default();
        for user in 1..=(PARTICIPANT_QTS_CAPACITY as i64) {
            cache.note_participant_qts(-100, user, 500);
        }
        cache.note_participant_qts(-100, PARTICIPANT_QTS_CAPACITY as i64 + 1, 501);
        dispatcher.context.admin_chat_ids.insert(-77);
        let mut outcome = UpdatesOutcome::default();
        apply_participant_member_update(
            &mut dispatcher,
            &mut cache,
            &TlUpdate::UpdateChatParticipant {
                chat_id: 77,
                date: 1_700_000_100,
                actor_id: 99,
                user_id: 42,
                prev_participant: Some(Box::new(ChatParticipant::ChatParticipantAdmin {
                    user_id: 42,
                    inviter_id: 99,
                    date: 1_700_000_000,
                    rank: None,
                })),
                new_participant: Some(Box::new(ChatParticipant::ChatParticipant {
                    user_id: 42,
                    inviter_id: 99,
                    date: 1_700_000_000,
                    rank: None,
                })),
                invite: None,
                qts: 5,
            },
            &mut outcome,
        );
        assert!(dispatcher.context.admin_chat_ids.contains(&-77));
    }
}
