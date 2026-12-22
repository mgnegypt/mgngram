// The client, mirroring Kurigram's `pyrogram.Client` wiring: it owns the
// storage, the dispatcher and the live session, loads or prepares the
// stored session exactly like `load_session`, connects with
// `initConnection`/`invokeWithLayer`, and pumps session updates through
// per-stream gap tracking into the dispatcher, persisting update states.
//
// Boundaries of this slice, by the agreed file split (only this module and
// the `lib.rs` export): container `users`/`chats` peer caching
// (Kurigram's `fetch_peers`) needs `updates::unpack` to expose them, and a
// session stop needs a `Session` stop API; both land in a later slice.
// The live `getDifference` fetcher is the catch-up slice: here the
// injectable `DifferenceFetcher` seam, gap hold-back, bounded rounds and
// retry order are wired and tested offline, and without a fetcher a gap
// is reported with the update held back, never dispatched out of order
// or dropped silently. Reconnection with backoff needs a session stop
// API and lands with that slice.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{Mutex, mpsc};

use mgngram_tl::TlFunction;
use mgngram_tl::generated::functions::{
    InitConnection, InvokeWithLayer, help, updates as updates_fn,
};
use mgngram_tl::generated::types::{auth as auth_types, updates as updates_types};

use crate::connection::proxy::Proxy;
use crate::dispatcher::Dispatcher;
use crate::handlers::{Handler, HandlerKind};
use crate::session::auth::{AuthKey, create_auth_key};
use crate::session::{Session, SessionError};
use crate::storage::{SessionData, Storage, StorageError, UpdateState, ZERO_CHANNEL_ID};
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
    /// The server answered an authorization this client cannot record
    /// (for example sign-up required where a signed-in user was expected).
    UnexpectedAuthorization(&'static str),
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
            ClientError::UnexpectedAuthorization(what) => {
                write!(f, "unexpected authorization: {what}")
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
}

/// Most difference rounds one container may trigger before its remaining
/// gaps are reported as final. Declared bound: catch-up never loops
/// forever on a server that keeps answering with holes.
pub const MAX_DIFFERENCE_ROUNDS: usize = 3;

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

/// Fetches difference containers for a gap. Returns raw `Updates`
/// container bodies in delivery order; the client processes them through
/// the same gap tracking before retrying the held update. The live
/// implementation over `getDifference` lands with the catch-up slice.
pub trait DifferenceFetcher: Send + Sync {
    /// Fetches the containers that close `request`'s gap.
    ///
    /// # Errors
    /// Returns the fetch failure; the gap stays reported, not hidden.
    fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_>;
}

/// The boxed future a [`DifferenceFetcher`] returns.
pub type FetchFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Vec<Vec<u8>>, ClientError>> + Send + 'a>,
>;

/// Work waiting on a difference fetch: a whole container (seq gap or
/// too-long) or one held update (pts/qts gap).
enum Pending {
    Body(Vec<u8>),
    Update(IncomingUpdate),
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
}

#[derive(Default)]
struct Flags {
    phase: Phase,
    storage_open: bool,
}

struct Inner<S: Storage> {
    config: ClientConfig,
    storage: Mutex<S>,
    dispatcher: Mutex<Dispatcher>,
    session: Mutex<Option<Session>>,
    streams: Mutex<HashMap<i64, StreamState>>,
    flags: Mutex<Flags>,
    saver: Mutex<Option<tokio::task::JoinHandle<()>>>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    difference_fetcher: Mutex<Option<Arc<dyn DifferenceFetcher>>>,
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
        ZERO_CHANNEL_ID - channel_id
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
                saver: Mutex::new(None),
                pump: Mutex::new(None),
                difference_fetcher: Mutex::new(None),
            }),
        }
    }

    /// The client configuration.
    #[must_use]
    pub fn config(&self) -> &ClientConfig {
        &self.inner.config
    }

    /// Whether the client is connected, Kurigram's `is_connected`.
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
    /// group 0). Returns the handler's index inside the group.
    pub async fn add_handler(&self, handler: Handler, group: i32) -> usize {
        self.inner
            .dispatcher
            .lock()
            .await
            .add_handler(handler, group)
    }

    /// Removes the handler at `index` in `group` (Kurigram's
    /// `remove_handler`). Returns false when there is no such handler.
    pub async fn remove_handler(&self, group: i32, index: usize) -> bool {
        self.inner
            .dispatcher
            .lock()
            .await
            .remove_handler(group, index)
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
        let mut storage = self.inner.storage.lock().await;
        let mut flags = self.inner.flags.lock().await;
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
        // no username, so me_username is only filled by
        // record_authorization until a get_me slice lands.
        let mut dispatcher = self.inner.dispatcher.lock().await;
        dispatcher.context.me_id = data.user_id;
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
        {
            let mut flags = self.inner.flags.lock().await;
            if flags.phase != Phase::Disconnected {
                return Err(ClientError::ConnectionState("Client is already connected"));
            }
            flags.phase = Phase::Connecting;
        }
        let result = self.connect_inner().await;
        let mut flags = self.inner.flags.lock().await;
        flags.phase = if result.is_ok() {
            Phase::Connected
        } else {
            Phase::Disconnected
        };
        result
    }

    async fn connect_inner(&self) -> Result<bool, ClientError> {
        let data = self.load_session().await?;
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
                // recovery, exactly the path Session::invoke retries.
                server_salt: 0,
                time_offset: 0.0,
            }
        } else {
            let auth = create_auth_key((&address, port), dc_id, self.inner.config.proxy.as_ref())
                .await
                .map_err(SessionError::Io)?;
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
            return Err(ClientError::Session(error));
        }
        session.start_ping_worker();

        *self.inner.session.lock().await = Some(session);
        self.spawn_updates_pump(updates_rx).await;
        self.inner
            .dispatcher
            .lock()
            .await
            .dispatch_lifecycle(HandlerKind::Connect);
        Ok(data.user_id.is_some())
    }

    /// Initializes a connected client, mirroring Kurigram's `initialize`:
    /// starts the storage saver. The updates pump already runs from
    /// [`Client::connect`]; the watchdog joins with catch-up.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when disconnected or already
    /// initialized.
    pub async fn initialize(&self) -> Result<(), ClientError> {
        {
            let mut flags = self.inner.flags.lock().await;
            match flags.phase {
                Phase::Disconnected | Phase::Connecting => {
                    return Err(ClientError::ConnectionState(
                        "Can't initialize a disconnected client",
                    ));
                }
                Phase::Initialized => {
                    return Err(ClientError::ConnectionState(
                        "Client is already initialized",
                    ));
                }
                Phase::Connected => flags.phase = Phase::Initialized,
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
        *self.inner.saver.lock().await = Some(saver);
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
            let mut storage = self.inner.storage.lock().await;
            if storage.get_update_states(Some(&[0]))?.is_empty() {
                storage.set_update_states(&[UpdateState {
                    id: 0,
                    pts: Some(pts),
                    qts: Some(qts),
                    date: Some(date),
                    seq: Some(seq),
                }])?;
                storage.save()?;
            }
        }
        self.initialize().await?;
        self.inner
            .dispatcher
            .lock()
            .await
            .dispatch_lifecycle(HandlerKind::Start);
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
            storage.save()?;
        }
        let mut dispatcher = self.inner.dispatcher.lock().await;
        dispatcher.context.me_id = Some(user_id);
        dispatcher.context.me_username = username;
        if is_bot {
            dispatcher.context.bot_ids.insert(user_id);
        }
        Ok(user_id)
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
        Ok(session.invoke(query).await?)
    }

    /// Installs the difference fetcher used to close gaps. Without one, a
    /// gap is reported in the outcome and the update held back; with one,
    /// the client requests the difference, processes the returned
    /// containers in order, then retries the held update, for at most
    /// [`MAX_DIFFERENCE_ROUNDS`] rounds per container. The live
    /// `getDifference` implementation lands with the catch-up slice; this
    /// seam is its declared boundary, and tests inject recorded
    /// containers through it.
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
    /// `Updates` container, or the storage/fetcher error. A failed state
    /// write rolls the in-memory stream back and the update is not
    /// dispatched, so no half-updated state survives.
    pub async fn process_updates_body(&self, body: &[u8]) -> Result<UpdatesOutcome, ClientError> {
        let mut total = UpdatesOutcome::default();
        let mut pending: Vec<Pending> = vec![Pending::Body(body.to_vec())];
        for _round in 0..=MAX_DIFFERENCE_ROUNDS {
            let mut held: Vec<Pending> = Vec::new();
            let mut requests: Vec<DifferenceRequest> = Vec::new();
            for item in pending {
                let (outcome, item_held, item_requests) = self.process_pending(item).await?;
                total.handlers_ran += outcome.handlers_ran;
                total.duplicates += outcome.duplicates;
                total.handler_panics += outcome.handler_panics;
                total.too_long |= outcome.too_long;
                held.extend(item_held);
                for request in item_requests {
                    if !requests.contains(&request) {
                        requests.push(request);
                    }
                }
                // Gaps are only final once no fetcher can close them.
                if requests.is_empty() {
                    total.gaps.extend(outcome.gaps);
                } else {
                    total.gaps = outcome.gaps;
                }
            }
            if held.is_empty() || requests.is_empty() {
                return Ok(total);
            }
            let fetcher = self.inner.difference_fetcher.lock().await.clone();
            let Some(fetcher) = fetcher else {
                return Ok(total);
            };
            let mut next: Vec<Pending> = Vec::new();
            for request in requests {
                for container in fetcher.fetch(request).await? {
                    next.push(Pending::Body(container));
                }
            }
            // Difference first, then the held updates in their order.
            next.extend(held);
            pending = next;
            total.gaps.clear();
        }
        Ok(total)
    }

    /// One pass over a container or a held update, without fetching.
    /// Returns the outcome plus what a difference fetch could unblock.
    async fn process_pending(
        &self,
        pending: Pending,
    ) -> Result<(UpdatesOutcome, Vec<Pending>, Vec<DifferenceRequest>), ClientError> {
        let (updates, seq_start, seq, date, too_long, whole_body) = match pending {
            Pending::Body(body) => {
                let unpacked = unpack(&body)
                    .map_err(|error| ClientError::MalformedUpdates(error.to_string()))?;
                (
                    unpacked.updates,
                    unpacked.seq_start,
                    unpacked.seq,
                    unpacked.date,
                    unpacked.too_long,
                    Some(body),
                )
            }
            Pending::Update(incoming) => (vec![incoming], None, None, None, false, None),
        };
        let mut outcome = UpdatesOutcome {
            too_long,
            ..UpdatesOutcome::default()
        };
        if too_long {
            let held = whole_body.map(Pending::Body).into_iter().collect();
            return Ok((outcome, held, vec![DifferenceRequest::TooLong]));
        }

        let mut streams = self.inner.streams.lock().await;
        let mut storage = self.inner.storage.lock().await;
        let mut dispatcher = self.inner.dispatcher.lock().await;

        // The container seq gates the whole batch on the common stream.
        // It is only kept when the batch applies cleanly: a gapped batch
        // must not advance seq past updates that were held back, or their
        // redelivery after catch-up would drop as a duplicate.
        let saved_seq_date = {
            let stream = load_stream(&mut streams, &*storage, 0)?;
            (stream.state.seq, stream.state.date)
        };
        if let (Some(seq_start), Some(seq)) = (seq_start, seq) {
            let stream = load_stream(&mut streams, &*storage, 0)?;
            match stream.apply_seq_range(seq_start, seq, date) {
                GapCheck::Applied => {}
                GapCheck::Duplicate => {
                    outcome.duplicates += updates.len();
                    return Ok((outcome, Vec::new(), Vec::new()));
                }
                GapCheck::Gap { have, got } => {
                    outcome.gaps.push((0, have, got));
                    let held = whole_body.map(Pending::Body).into_iter().collect();
                    let request = difference_request(0, &stream.state);
                    return Ok((outcome, held, vec![request]));
                }
            }
        }

        let mut held: Vec<Pending> = Vec::new();
        let mut requests: Vec<DifferenceRequest> = Vec::new();
        let mut common_touched = false;
        for incoming in updates {
            let id = stream_id(incoming.channel_id);
            let stream = load_stream(&mut streams, &*storage, id)?;
            let before = stream.state;
            match stream.apply(&incoming) {
                GapCheck::Applied => {
                    // Persist before dispatch: the confirmed state is
                    // written first, exactly Kurigram's order, so a
                    // crash cannot deliver this update to a handler
                    // twice. A failed write rolls the stream back and
                    // nothing is dispatched.
                    let state = stream.state;
                    if let Err(error) = storage.set_update_states(&[state]) {
                        stream.state = before;
                        return Err(ClientError::Storage(error));
                    }
                    if id == 0 {
                        common_touched = true;
                    }
                    if !self.inner.config.no_updates {
                        dispatch_isolated(&mut dispatcher, incoming.update, &mut outcome);
                    }
                }
                GapCheck::Duplicate => outcome.duplicates += 1,
                GapCheck::Gap { have, got } => {
                    outcome.gaps.push((id, have, got));
                    let request = difference_request(incoming.channel_id, &before);
                    if !requests.contains(&request) {
                        requests.push(request);
                    }
                    held.push(Pending::Update(incoming));
                }
            }
        }
        if !outcome.gaps.is_empty()
            && let Some(stream) = streams.get_mut(&0)
        {
            stream.state.seq = saved_seq_date.0;
            stream.state.date = saved_seq_date.1;
            if common_touched {
                // The seq rollback must reach storage too, or a restart
                // would resume past the held updates.
                let state = stream.state;
                storage.set_update_states(&[state])?;
            }
        } else if seq.is_some() && !common_touched {
            // Seq/date advanced with no common update to carry them.
            let stream = load_stream(&mut streams, &*storage, 0)?;
            let state = stream.state;
            storage.set_update_states(&[state])?;
        }
        Ok((outcome, held, requests))
    }

    /// Terminates an initialized client, mirroring Kurigram's
    /// `terminate`: stops the storage saver and saves. Handler clearing
    /// and media sessions join with their phases.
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
        }
        if let Some(saver) = self.inner.saver.lock().await.take() {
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

    /// Disconnects, mirroring Kurigram's `disconnect`: refuses while
    /// initialized, drops the live session, stops the updates pump,
    /// saves and closes the storage, and runs Disconnect handlers. The
    /// session's receive task ends when its transport closes; a session
    /// stop API lands with the reconnection slice.
    ///
    /// # Errors
    /// [`ClientError::ConnectionState`] when already disconnected or
    /// still initialized, or the storage error.
    pub async fn disconnect(&self) -> Result<(), ClientError> {
        {
            let mut flags = self.inner.flags.lock().await;
            match flags.phase {
                Phase::Connecting => {
                    return Err(ClientError::ConnectionState("Client is connecting"));
                }
                Phase::Disconnected => {
                    return Err(ClientError::ConnectionState(
                        "Client is already disconnected",
                    ));
                }
                Phase::Initialized => {
                    return Err(ClientError::ConnectionState(
                        "Can't disconnect an initialized client",
                    ));
                }
                Phase::Connected => {}
            }
            flags.phase = Phase::Disconnected;
            flags.storage_open = false;
        }
        if let Some(pump) = self.inner.pump.lock().await.take() {
            pump.abort();
        }
        *self.inner.session.lock().await = None;
        {
            let mut storage = self.inner.storage.lock().await;
            storage.save()?;
            storage.close()?;
        }
        self.inner
            .dispatcher
            .lock()
            .await
            .dispatch_lifecycle(HandlerKind::Disconnect);
        Ok(())
    }

    /// Stops the client, mirroring Kurigram's `stop`: terminate, then
    /// disconnect.
    ///
    /// # Errors
    /// The terminate/disconnect error.
    pub async fn stop(&self) -> Result<(), ClientError> {
        self.terminate().await?;
        self.disconnect().await
    }

    async fn spawn_updates_pump(&self, mut updates_rx: mpsc::UnboundedReceiver<Vec<u8>>) {
        let client = self.clone();
        let pump = tokio::spawn(async move {
            while let Some(body) = updates_rx.recv().await {
                // A malformed or gapped container must not kill the pump;
                // gaps are recorded by the outcome for the catch-up slice.
                let _ = client.process_updates_body(&body).await;
            }
        });
        *self.inner.pump.lock().await = Some(pump);
    }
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
            users: vec![],
            chats: vec![],
            date: 1_700_000_000,
            seq,
        };
        let mut body = Vec::new();
        container.serialize(&mut body);
        body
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
        assert_eq!(
            client.record_authorization(&authorization).await.unwrap(),
            99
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
        containers: Vec<Vec<u8>>,
        requests: Arc<StdMutex<Vec<DifferenceRequest>>>,
    }

    impl DifferenceFetcher for RecordedFetcher {
        fn fetch(&self, request: DifferenceRequest) -> FetchFuture<'_> {
            self.requests.lock().unwrap().push(request);
            let containers = self.containers.clone();
            Box::pin(async move { Ok(containers) })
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
                containers: vec![
                    short_container(102, "second"),
                    short_container(103, "third"),
                    short_container(104, "fourth"),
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
        assert_eq!(log.lock().unwrap().as_slice(), ["state", "handler"]);
    }
}
