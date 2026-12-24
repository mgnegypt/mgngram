// An MTProto session, mirroring Kurigram's `pyrogram.session.session.Session`
// core: invoke with rpc_result routing, acks, bad-salt recovery, future
// salts, ping, and an updates channel for everything that is not a reply.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{Mutex, Notify, mpsc, oneshot};

use mgngram_tl::core::{Message, MsgContainer};
use mgngram_tl::generated::functions::{GetFutureSalts, Ping, PingDelayDisconnect};
use mgngram_tl::generated::types::{BadMsgNotification, MsgsAck, Pong, RpcError, RpcResult};
use mgngram_tl::{RawObject, TlDeserialize, TlFunction, TlSerialize};

use super::auth::{AuthKey, create_auth_key};
use crate::connection::proxy::Proxy;
use crate::connection::transport::{
    TcpTransport, TcpTransportReceiver, TcpTransportSender, TransportKind,
};
use crate::crypto::mtproto;

/// What can go wrong invoking a query on a session.
#[derive(Debug)]
pub enum SessionError {
    /// The connection failed or closed.
    Io(io::Error),
    /// The server returned an RPC error.
    Rpc {
        /// RPC error code.
        code: i32,
        /// RPC error message, e.g. `FLOOD_WAIT_10`.
        message: String,
    },
    /// The reply did not parse.
    Malformed(String),
    /// No reply arrived in time.
    Timeout,
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionError::Io(error) => write!(f, "session I/O error: {error}"),
            SessionError::Rpc { code, message } => write!(f, "RPC error {code}: {message}"),
            SessionError::Malformed(what) => write!(f, "malformed reply: {what}"),
            SessionError::Timeout => write!(f, "session invoke timed out"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<io::Error> for SessionError {
    fn from(error: io::Error) -> Self {
        SessionError::Io(error)
    }
}

type Pending = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Vec<u8>, SessionError>>>>>;

/// Capacity of the bounded updates channel between the session
/// receive loop and the client's updates pump (issue #26 item 9).
///
/// Reply progress is separated from update consumption
/// (`CodeRabbit` Major on PR #45): routing an update never waits
/// for channel room, so a full channel cannot block the receive
/// loop from dispatching `rpc_result`, `pong`, or
/// `bad_server_salt` bodies the pump itself may be awaiting.
/// Updates that do not fit the channel wait in a bounded spill
/// queue ([`UPDATES_SPILL_CAPACITY`]) owned by the receive loop
/// and move into the channel in wire order as the pump drains;
/// the declared memory bound is the sum of both capacities,
/// 1024 bodies. Nothing is confirmed to the client (state
/// persisted, handler run) before the pump actually takes an
/// update, which keeps at-most-once, persist-before-delivery,
/// and the rank-cache invalidation order intact.
///
/// Overflow past the spill bound ends the session loudly
/// instead of dropping silently or wedging: pending RPC
/// waiters fail at once, updates already in the channel are
/// still delivered before the pump observes the close, and the
/// undelivered remainder is recovered per configuration (the
/// default `skip_updates=true` writes a fresh `getState`
/// cursor and skips it, `skip_updates=false` resumes
/// difference catch-up from the last persisted cursor, which
/// never advanced past undelivered updates). A direct
/// `Session` consumer that keeps the receiver but stops
/// draining does not end the session by itself until the spill
/// bound is reached; such a caller must call `stop` or drop
/// the receiver to end it sooner. The `Client` path also has
/// its ping watchdog, which calls `stop` after repeated ping
/// timeouts.
pub const UPDATES_CHANNEL_CAPACITY: usize = 512;

/// Capacity of the receive loop's bounded spill queue for
/// updates that arrive while the updates channel is full; see
/// [`UPDATES_CHANNEL_CAPACITY`] for the total declared bound.
pub const UPDATES_SPILL_CAPACITY: usize = 512;

/// The receive loop's update outlet: a bounded channel to the
/// pump plus a bounded spill queue, so routing an update never
/// waits and reply/control bodies in later packets (or later
/// in the same container) always progress.
struct UpdatesSink {
    tx: mpsc::Sender<Vec<u8>>,
    spill: VecDeque<Vec<u8>>,
    spill_capacity: usize,
}

impl UpdatesSink {
    fn new(tx: mpsc::Sender<Vec<u8>>) -> Self {
        Self::with_spill_capacity(tx, UPDATES_SPILL_CAPACITY)
    }

    fn with_spill_capacity(tx: mpsc::Sender<Vec<u8>>, spill_capacity: usize) -> Self {
        Self {
            tx,
            spill: VecDeque::new(),
            spill_capacity,
        }
    }

    /// Queues one update body without waiting. Returns `false`
    /// when the receiver is gone or the spill bound is reached;
    /// the caller then ends the session loudly (see
    /// [`UPDATES_CHANNEL_CAPACITY`]).
    fn push(&mut self, body: Vec<u8>) -> bool {
        if self.spill.is_empty() {
            match self.tx.try_send(body) {
                Ok(()) => return true,
                Err(mpsc::error::TrySendError::Full(body)) => {
                    if self.spill_capacity == 0 {
                        return false;
                    }
                    self.spill.push_back(body);
                    return true;
                }
                Err(mpsc::error::TrySendError::Closed(_)) => return false,
            }
        }
        if self.spill.len() >= self.spill_capacity {
            return false;
        }
        self.spill.push_back(body);
        true
    }

    /// Moves spilled updates into the channel in wire order as
    /// room allows. Returns `false` when the receiver is gone.
    fn flush(&mut self) -> bool {
        while let Some(body) = self.spill.pop_front() {
            match self.tx.try_send(body) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(body)) => {
                    self.spill.push_front(body);
                    return true;
                }
                Err(mpsc::error::TrySendError::Closed(_)) => return false,
            }
        }
        true
    }
}

struct Inner {
    sender: Mutex<TcpTransportSender>,
    receiver: Mutex<TcpTransportReceiver>,
    auth_key: [u8; 256],
    auth_key_id: [u8; 8],
    session_id: [u8; 8],
    salt: Mutex<i64>,
    seq_counter: Mutex<i32>,
    last_msg_id: Mutex<i64>,
    /// Server time minus local time; `None` for a restored auth
    /// key until the first authenticated outer packet bootstraps
    /// it (see `accept_server_msg_id`).
    time_offset: Mutex<Option<f64>>,
    pending: Pending,
    pending_acks: Mutex<Vec<i64>>,
    /// Server `msg_id`s already accepted on this session (issue
    /// #23 item 6): a replayed packet or container child is
    /// dropped before routing instead of resolving a waiter or
    /// delivering an update twice.
    replay_guard: Mutex<mtproto::ReplayGuard>,
    /// Set by [`Session::stop`]; the receive loop ends on it even
    /// while the transport stays open.
    stopped: std::sync::atomic::AtomicBool,
    stop_notify: Notify,
}

/// A connected `MTProto` session.
#[derive(Clone)]
pub struct Session {
    inner: Arc<Inner>,
}

fn session_closed() -> SessionError {
    SessionError::Io(io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "session closed",
    ))
}

fn now_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |duration| duration.as_secs_f64())
}

impl Session {
    /// Connects to a DC, creating a fresh auth key, and starts the receive
    /// loop. Updates that are not replies arrive on the returned receiver as
    /// raw TL bodies.
    ///
    /// # Errors
    ///
    /// Returns an error when connecting or creating the auth key fails.
    pub async fn connect(
        address: (&str, u16),
        dc_id: i16,
        proxy: Option<&Proxy>,
    ) -> Result<(Self, mpsc::Receiver<Vec<u8>>), SessionError> {
        let auth = create_auth_key(address, dc_id, proxy).await?;
        Self::connect_with_auth_key(address, dc_id, proxy, auth).await
    }

    /// Connects with an existing auth key.
    ///
    /// # Errors
    ///
    /// Returns an error when connecting fails.
    ///
    /// # Panics
    ///
    /// Panics if the operating system random source fails.
    pub async fn connect_with_auth_key(
        address: (&str, u16),
        dc_id: i16,
        proxy: Option<&Proxy>,
        auth: AuthKey,
    ) -> Result<(Self, mpsc::Receiver<Vec<u8>>), SessionError> {
        let transport =
            TcpTransport::connect(address, TransportKind::Abridged, proxy, dc_id).await?;
        let (sender, receiver) = transport.split();
        let (updates_tx, updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut session_id = [0u8; 8];
        getrandom::fill(&mut session_id).expect("OS random source");
        let inner = Arc::new(Inner {
            sender: Mutex::new(sender),
            receiver: Mutex::new(receiver),
            auth_key_id: mtproto::auth_key_id(&auth.key),
            auth_key: auth.key,
            session_id,
            salt: Mutex::new(auth.server_salt),
            seq_counter: Mutex::new(0),
            last_msg_id: Mutex::new(0),
            time_offset: Mutex::new(auth.time_offset),
            pending: Arc::new(Mutex::new(HashMap::new())),
            pending_acks: Mutex::new(Vec::new()),
            replay_guard: Mutex::new(mtproto::ReplayGuard::new()),
            stopped: std::sync::atomic::AtomicBool::new(false),
            stop_notify: Notify::new(),
        });
        let session = Session { inner };
        let recv_session = session.clone();
        // The updates sender lives only in the receive task: when
        // the loop ends, the channel closes and the client's pump
        // observes the drop, even while session clones stay alive.
        tokio::spawn(async move {
            recv_session.recv_loop(updates_tx).await;
        });
        Ok((session, updates_rx))
    }

    async fn next_msg_id(&self) -> i64 {
        // Before the offset is bootstrapped, outgoing ids use local
        // time; the server's past-time window is wide, and a
        // bad_msg_notification re-synchronizes the offset.
        let offset = self.inner.time_offset.lock().await.unwrap_or(0.0);
        #[allow(clippy::cast_possible_truncation)]
        let base = ((now_seconds() + offset) * 4_294_967_296.0) as i64 & !0b11;
        let mut last = self.inner.last_msg_id.lock().await;
        let id = if base <= *last { *last + 4 } else { base };
        *last = id;
        id
    }

    async fn next_seq_no(&self, content_related: bool) -> i32 {
        let mut counter = self.inner.seq_counter.lock().await;
        let seq_no = *counter * 2 + i32::from(content_related);
        if content_related {
            *counter += 1;
        }
        seq_no
    }

    fn is_stopped(&self) -> bool {
        self.inner.stopped.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Sends one TL body and, when `wait_response`, registers a pending
    /// result keyed by the message id. Returns the message id so the
    /// waiter can drop its pending entry when it stops waiting.
    ///
    /// Allocation of `(msg_id, seq_no)`, pending registration, and the
    /// wire write all happen under the sender lock: concurrent sends
    /// cannot overtake each other between allocating their ids and
    /// reaching the wire, which is the order the server checks.
    /// Lock order is sender first, then the id/seq/pending/salt locks;
    /// no other path takes those locks and then the sender.
    async fn send_body(
        &self,
        body: Vec<u8>,
        content_related: bool,
        wait_response: bool,
    ) -> Result<
        (
            i64,
            Option<oneshot::Receiver<Result<Vec<u8>, SessionError>>>,
        ),
        SessionError,
    > {
        // Wait for the sender lock and the stop signal together: an
        // earlier write can hold the sender while blocked, and stop()
        // returns without taking it, so waiting on the lock alone
        // would hang this caller past the stop with no timeout (the
        // reply timeout only starts after send_body returns).
        // Register for the stop signal before checking the flag, so a
        // stop landing between the check and the wait is not lost.
        let notified = self.inner.stop_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_stopped() {
            return Err(session_closed());
        }
        let mut sender = tokio::select! {
            sender = self.inner.sender.lock() => sender,
            () = &mut notified => return Err(session_closed()),
        };
        if self.is_stopped() {
            return Err(session_closed());
        }
        let msg_id = self.next_msg_id().await;
        let seq_no = self.next_seq_no(content_related).await;
        let message = Message {
            msg_id,
            seq_no,
            body: RawObject(body),
        };
        let receiver = if wait_response {
            let (pending_sender, receiver) = oneshot::channel();
            let mut pending = self.inner.pending.lock().await;
            // Recheck under the pending lock, closing the race with
            // stop(): either this entry lands before fail_pending
            // drains the map (and is failed by it), or stop already
            // landed and nothing is registered on a dead session.
            // The seq_no allocated above is simply never sent; a
            // stopped session never sends again, so no gap matters.
            if self.is_stopped() {
                return Err(session_closed());
            }
            pending.insert(msg_id, pending_sender);
            Some(receiver)
        } else {
            None
        };
        let salt = *self.inner.salt.lock().await;
        let packet = mtproto::pack(
            &message,
            salt,
            &self.inner.session_id,
            &self.inner.auth_key,
            &self.inner.auth_key_id,
        );
        // Race the write itself against the stop signal, not only
        // the lock wait above: a blocked transport write must not
        // retain the session (and its auth key) past stop() with no
        // bound, which is how a ping write could leak the worker.
        // Cancelling may leave a partial frame, but a stopped
        // session is dead and never sends again.
        let write = sender.send(&packet);
        tokio::pin!(write);
        let written = tokio::select! {
            result = &mut write => result,
            () = &mut notified => {
                self.inner.pending.lock().await.remove(&msg_id);
                return Err(session_closed());
            }
        };
        if let Err(error) = written {
            self.inner.pending.lock().await.remove(&msg_id);
            return Err(SessionError::Io(error));
        }
        Ok((msg_id, receiver))
    }

    /// Waits for the reply registered under `msg_id`. On timeout the
    /// pending entry is removed, so a late reply resolves nothing
    /// and the map does not leak an entry per timed-out call.
    async fn await_reply(
        &self,
        msg_id: i64,
        receiver: oneshot::Receiver<Result<Vec<u8>, SessionError>>,
        wait: Duration,
    ) -> Result<Vec<u8>, SessionError> {
        match tokio::time::timeout(wait, receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(session_closed()),
            Err(_) => {
                self.inner.pending.lock().await.remove(&msg_id);
                Err(SessionError::Timeout)
            }
        }
    }

    /// Invokes a TL function and waits for its typed response, retrying once
    /// on a bad server salt with the salt the server offered.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] on I/O failure, RPC error, or timeout.
    pub async fn invoke<T: TlFunction>(&self, query: &T) -> Result<T::Response, SessionError> {
        let bytes = self.invoke_raw(query.to_bytes()).await?;
        T::Response::from_bytes(&bytes)
            .map_err(|_| SessionError::Malformed("response did not parse".to_owned()))
    }

    /// Invokes a raw TL body and returns the raw result bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] on I/O failure, RPC error, or timeout.
    pub async fn invoke_raw(&self, body: Vec<u8>) -> Result<Vec<u8>, SessionError> {
        for attempt in 0..2 {
            let (msg_id, receiver) = self.send_body(body.clone(), true, true).await?;
            let receiver = receiver
                .ok_or_else(|| SessionError::Malformed("no pending receiver".to_owned()))?;
            match self
                .await_reply(msg_id, receiver, Duration::from_secs(15))
                .await
            {
                Ok(bytes) => return Ok(bytes),
                Err(SessionError::Malformed(message))
                    if message == "bad_server_salt" && attempt == 0 => {}
                Err(error) => return Err(error),
            }
        }
        Err(SessionError::Timeout)
    }

    /// Sends a ping and waits for the pong.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the ping fails.
    pub async fn ping(&self) -> Result<(), SessionError> {
        let ping_id = self.next_msg_id().await;
        let (msg_id, receiver) = self
            .send_body(Ping { ping_id }.to_bytes(), false, true)
            .await?;
        let receiver =
            receiver.ok_or_else(|| SessionError::Malformed("no pending receiver".to_owned()))?;
        self.await_reply(msg_id, receiver, Duration::from_secs(10))
            .await
            .map(|_| ())
    }

    /// Stops the receive loop and fails every pending waiter, even
    /// while the transport stays open. Idempotent; a stopped session
    /// never restarts (a reconnect builds a fresh one).
    pub async fn stop(&self) {
        self.inner
            .stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.inner.stop_notify.notify_waiters();
        self.fail_pending().await;
    }

    async fn fail_pending(&self) {
        let mut pending = self.inner.pending.lock().await;
        for (_, sender) in pending.drain() {
            let _ = sender.send(Err(session_closed()));
        }
    }

    /// Fetches future salts and adopts the currently valid one.
    ///
    /// # Errors
    ///
    /// Returns [`SessionError`] when the request fails.
    pub async fn update_future_salts(&self) -> Result<(), SessionError> {
        let salts = self.invoke(&GetFutureSalts { num: 64 }).await?;
        let offset = self.inner.time_offset.lock().await.unwrap_or(0.0);
        let server_now = now_seconds() + offset;
        let mut current = None;
        for salt in &salts.salts {
            if f64::from(salt.valid_since) <= server_now {
                current = Some(salt.salt);
            }
        }
        if let Some(salt) = current {
            *self.inner.salt.lock().await = salt;
        }
        Ok(())
    }

    /// Starts the ping worker: `ping_delay_disconnect` every 5 seconds,
    /// as Kurigram's `ping_worker` does. The worker holds only a weak
    /// reference and ends on stop or on a send error, so it never
    /// keeps the session (and its auth key) alive past its lifetime.
    pub fn start_ping_worker(&self) {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            loop {
                let Some(inner) = weak.upgrade() else {
                    break;
                };
                let session = Session { inner };
                // Register for the stop signal before checking the
                // flag, so a stop landing between the check and the
                // sleep is not lost.
                let stopped_during_sleep = {
                    let notified = session.inner.stop_notify.notified();
                    tokio::pin!(notified);
                    notified.as_mut().enable();
                    if session.is_stopped() {
                        true
                    } else {
                        tokio::select! {
                            () = tokio::time::sleep(Duration::from_secs(5)) => false,
                            () = &mut notified => true,
                        }
                    }
                };
                if stopped_during_sleep {
                    break;
                }
                if session.is_stopped() {
                    break;
                }
                let ping_id = session.next_msg_id().await;
                if session
                    .send_body(
                        PingDelayDisconnect {
                            ping_id,
                            disconnect_delay: 25,
                        }
                        .to_bytes(),
                        false,
                        false,
                    )
                    .await
                    .is_err()
                {
                    break;
                }
                // Drop the strong reference before sleeping again so
                // the worker alone never extends the session lifetime.
                drop(session);
            }
        });
    }

    async fn recv_loop(&self, updates: mpsc::Sender<Vec<u8>>) {
        let mut sink = UpdatesSink::new(updates);
        loop {
            let packet = {
                // Register for the stop signal before checking the
                // flag, so a stop landing between the check and the
                // wait is not lost.
                let notified = self.inner.stop_notify.notified();
                tokio::pin!(notified);
                notified.as_mut().enable();
                if self.is_stopped() {
                    break;
                }
                let mut receiver = self.inner.receiver.lock().await;
                if sink.spill.is_empty() {
                    tokio::select! {
                        packet = receiver.recv() => match packet {
                            Ok(Some(packet)) => packet,
                            _ => break,
                        },
                        () = &mut notified => break,
                    }
                } else {
                    // Spilled updates wait for channel room while
                    // the next packet is still read and routed, so
                    // replies progress even when the pump is busy.
                    tokio::select! {
                        biased;
                        permit = sink.tx.reserve() => {
                            match permit {
                                Ok(permit) => {
                                    if let Some(body) = sink.spill.pop_front() {
                                        permit.send(body);
                                    }
                                    continue;
                                }
                                Err(_) => break,
                            }
                        }
                        packet = receiver.recv() => match packet {
                            Ok(Some(packet)) => packet,
                            _ => break,
                        },
                        () = &mut notified => break,
                    }
                }
            };
            if packet.len() == 4 {
                // Transport error code; Kurigram restarts the session here.
                break;
            }
            let Ok(message) = mtproto::unpack(
                &packet,
                &self.inner.session_id,
                &self.inner.auth_key,
                &self.inner.auth_key_id,
            ) else {
                continue;
            };
            if !self.handle_message(message, &mut sink).await {
                break;
            }
            if !sink.flush() {
                break;
            }
            self.flush_acks().await;
        }
        // The session is dead however the loop ended (stop, transport
        // close, or a transport error code): mark it stopped and wake
        // any send_body waiting on the sender lock before failing the
        // waiters, so a later send is rejected as session closed
        // instead of registering a waiter nothing will ever fail.
        // Dropping `sink` here closes the channel for the pump
        // after the bodies already queued in it are delivered.
        self.inner
            .stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.inner.stop_notify.notify_waiters();
        self.fail_pending().await;
    }

    async fn flush_acks(&self) {
        let acks = {
            let mut pending = self.inner.pending_acks.lock().await;
            if pending.len() < 10 {
                return;
            }
            std::mem::take(&mut *pending)
        };
        let body = MsgsAck::MsgsAck { msg_ids: acks }.to_bytes();
        // Stop cancellation covers the ACK send wait too, not only
        // the receive wait: a writer blocked on the sender mutex or
        // a stuck TCP write must not keep the receive loop (and its
        // updates sender) alive past `Session::stop`.
        // Register-then-check, the same order as the receive wait.
        let notified = self.inner.stop_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_stopped() {
            return;
        }
        tokio::select! {
            _ = self.send_body(body, false, false) => {}
            () = &mut notified => {}
        }
    }

    /// Whether a server message may be routed (issue #23 item 6).
    ///
    /// Freshness is checked on the enclosing envelope only: an
    /// outer packet's `msg_id` timestamp must sit inside the
    /// accepted window around server-adjusted local time, while
    /// container children keep only the replay check, because
    /// `MTProto` permits an old message to be resent inside a
    /// container with a fresh identifier. Every id, outer or
    /// child, must not repeat on this session, so a replayed
    /// container cannot smuggle a second delivery past the outer
    /// id check. A rejected message is dropped silently:
    /// answering it would give a replaying peer an oracle.
    ///
    /// A restored auth key starts with no known time offset.
    /// The first authenticated outer packet bootstraps it from
    /// its `msg_id` timestamp before the window is enforced:
    /// the packet is bound to this session's fresh random id
    /// and authenticated under the auth key, so only the server
    /// could have stamped it. Authenticated salt/time recovery
    /// notifications (`bad_server_salt`, `bad_msg_notification`)
    /// are likewise preserved and re-synchronize the offset
    /// instead of being dropped by the window they exist to
    /// repair; the replay check still applies to them.
    async fn accept_server_msg_id(&self, msg_id: i64, depth: usize, constructor: u32) -> bool {
        if depth == 0 {
            let mut offset = self.inner.time_offset.lock().await;
            match *offset {
                None => {
                    #[allow(clippy::cast_precision_loss)]
                    let server_time = (msg_id >> 32) as f64;
                    *offset = Some(server_time - now_seconds());
                }
                Some(known) => {
                    #[allow(clippy::cast_possible_truncation)]
                    let server_now = (now_seconds() + known) as i64;
                    if mtproto::validate_msg_id_time(msg_id, server_now).is_err() {
                        // bad_server_salt / bad_msg_notification:
                        // authenticated recovery notifications carry
                        // the server's current time in their msg_id.
                        if constructor != 0xedab_447b && constructor != 0xa7ef_f811 {
                            return false;
                        }
                        #[allow(clippy::cast_precision_loss)]
                        let server_time = (msg_id >> 32) as f64;
                        *offset = Some(server_time - now_seconds());
                    }
                }
            }
        }
        self.inner
            .replay_guard
            .lock()
            .await
            .check_and_record(msg_id)
            .is_ok()
    }

    /// Returns `false` when update overflow or a gone receiver
    /// ends the session; the receive loop then breaks and fails
    /// pending waiters.
    async fn handle_message(&self, msg: Message, sink: &mut UpdatesSink) -> bool {
        // Iterative dispatch with a depth bound: gzip_packed bodies
        // are inflated (size-capped) before routing and MsgContainer
        // messages are unpacked recursively, so a top-level
        // gzip_packed rpc_result or a nested container reaches the
        // same routing as a plain message instead of falling through
        // to the updates channel or being dropped.
        const MAX_DISPATCH_DEPTH: usize = 4;
        // One decompression budget for the whole incoming packet:
        // every inflate below charges against it, so the children
        // of one container cannot each expand to the full cap.
        let mut budget = MAX_DECOMPRESSED_SIZE;
        let mut stack: Vec<(Message, usize)> = vec![(msg, 0)];
        while let Some((msg, depth)) = stack.pop() {
            if depth > MAX_DISPATCH_DEPTH {
                continue;
            }
            let body = inflate_if_packed_within(&msg.body.0, &mut budget);
            if body.len() < 4 {
                continue;
            }
            let constructor = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
            if !self
                .accept_server_msg_id(msg.msg_id, depth, constructor)
                .await
            {
                continue;
            }
            if constructor == MsgContainer::ID {
                if let Ok(container) = MsgContainer::from_bytes(&body) {
                    // Push reversed so contained messages dispatch in
                    // wire order.
                    for inner in container.messages.into_iter().rev() {
                        stack.push((inner, depth + 1));
                    }
                }
                continue;
            }
            if msg.seq_no % 2 != 0 {
                self.inner.pending_acks.lock().await.push(msg.msg_id);
            }
            if !self.route_body(constructor, body, &mut budget, sink).await {
                return false;
            }
        }
        true
    }

    /// Routes one accepted, inflated body: replies resolve their
    /// waiter, salt notifications adopt the offered salt, and
    /// everything else goes to the updates channel.
    async fn route_body(
        &self,
        constructor: u32,
        body: Vec<u8>,
        budget: &mut u64,
        sink: &mut UpdatesSink,
    ) -> bool {
        match constructor {
            0xf35c_6d01 => {
                // rpc_result
                if let Ok(RpcResult::RpcResult { req_msg_id, result }) =
                    RpcResult::from_bytes(&body)
                {
                    let result_bytes = inflate_if_packed_within(&result.0, budget);
                    let result = if result_bytes.starts_with(&0x2144_ca19u32.to_le_bytes()) {
                        match RpcError::from_bytes(&result_bytes) {
                            Ok(RpcError::RpcError {
                                error_code,
                                error_message,
                            }) => Err(SessionError::Rpc {
                                code: error_code,
                                message: error_message,
                            }),
                            _ => Err(SessionError::Malformed("bad rpc_error".to_owned())),
                        }
                    } else {
                        Ok(result_bytes)
                    };
                    self.resolve(req_msg_id, result).await;
                }
            }
            0x3477_73c5 => {
                // pong
                if let Ok(Pong::Pong { msg_id, .. }) = Pong::from_bytes(&body) {
                    self.resolve(msg_id, Ok(body.clone())).await;
                }
            }
            0xedab_447b | 0xa7ef_f811 => {
                // bad_server_salt / bad_msg_notification
                if let Ok(notification) = BadMsgNotification::from_bytes(&body) {
                    match notification {
                        BadMsgNotification::BadServerSalt {
                            bad_msg_id,
                            new_server_salt,
                            ..
                        } => {
                            *self.inner.salt.lock().await = new_server_salt;
                            self.resolve(
                                bad_msg_id,
                                Err(SessionError::Malformed("bad_server_salt".to_owned())),
                            )
                            .await;
                        }
                        BadMsgNotification::BadMsgNotification { bad_msg_id, .. } => {
                            self.resolve(
                                bad_msg_id,
                                Err(SessionError::Malformed("bad_msg_notification".to_owned())),
                            )
                            .await;
                        }
                    }
                }
            }
            0xae50_0895 => {
                // future_salts, routed by req_msg_id inside the body
                if let Ok(salts) = mgngram_tl::core::FutureSalts::from_bytes(&body) {
                    self.resolve(salts.req_msg_id, Ok(body.clone())).await;
                }
            }
            0x9ec2_0908 => {
                // new_session_created#9ec20908 first_msg_id:long
                // unique_id:long server_salt:long. Adopt the salt
                // the server issued for this session; ignoring it
                // leaves later sends on a stale salt.
                if body.len() >= 28 {
                    let server_salt = i64::from_le_bytes(body[20..28].try_into().unwrap_or([0; 8]));
                    *self.inner.salt.lock().await = server_salt;
                }
            }
            0x62d6_b459 => {
                // msgs_ack: no waiter
            }
            _ => {
                // Bounded queueing (issue #26 item 9): never wait
                // for channel room here, so replies in later
                // packets or later in this container still route.
                // Overflow past the declared bound, or a gone
                // receiver, ends the session loudly.
                if self.is_stopped() || !sink.push(body) {
                    self.stop().await;
                    return false;
                }
            }
        }
        true
    }

    async fn resolve(&self, msg_id: i64, result: Result<Vec<u8>, SessionError>) {
        if let Some(sender) = self.inner.pending.lock().await.remove(&msg_id) {
            let _ = sender.send(result);
        }
    }
}

/// Inflates a `gzip_packed` body, as Kurigram's reader returns the inner
/// object directly.
const MAX_DECOMPRESSED_SIZE: u64 = 16 * 1024 * 1024;

/// Inflates within a shared per-packet budget: a successful
/// expansion charges its size against `budget`, and a body that
/// would expand past what remains is returned still packed, so
/// the sum of every child expansion in one packet stays bounded
/// by the budget the packet started with.
fn inflate_if_packed_within(body: &[u8], budget: &mut u64) -> Vec<u8> {
    use std::io::Read as _;
    if body.starts_with(&0x3072_cfa1u32.to_le_bytes())
        && let Ok(packed) = mgngram_tl::core::GzipPacked::from_bytes(body)
    {
        let decoder = flate2::read::GzDecoder::new(&packed.packed_data[..]);
        let mut out = Vec::new();
        // Bound decompression: a small gzip_packed body must not expand
        // without limit and exhaust memory.
        if decoder.take(*budget + 1).read_to_end(&mut out).is_ok() && out.len() as u64 <= *budget {
            *budget -= out.len() as u64;
            return out;
        }
    }
    body.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[tokio::test]
    async fn transport_close_closes_the_updates_channel() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            // Hold briefly, then close the transport under the session.
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(socket);
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset: Some(0.0),
        };
        let (session, mut updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();
        // The session clone stays alive, as the client's and ping
        // worker's clones do; the channel must still close when the
        // receive loop ends.
        let closed = tokio::time::timeout(Duration::from_secs(2), updates_rx.recv())
            .await
            .expect("updates channel must close on transport close");
        assert!(closed.is_none());
        drop(session);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stop_ends_the_receive_task_while_transport_stays_open() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(10)).await;
            drop(socket);
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset: Some(0.0),
        };
        let (session, mut updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();
        session.stop().await;
        let closed = tokio::time::timeout(Duration::from_secs(2), updates_rx.recv())
            .await
            .expect("stop must end the receive task and close the channel");
        assert!(closed.is_none());
        server.abort();
    }

    #[tokio::test]
    async fn stop_cancels_a_blocked_ack_flush() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(10)).await;
            drop(socket);
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset: Some(0.0),
        };
        let (session, _updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();
        // Another writer holds the sender, so the ACK flush waits on
        // it exactly like a blocked TCP write would make it wait.
        let (release, released) = oneshot::channel::<()>();
        let blocker_session = session.clone();
        let blocker = tokio::spawn(async move {
            let _sender = blocker_session.inner.sender.lock().await;
            let _ = released.await;
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        *session.inner.pending_acks.lock().await = (1..=10).collect();
        let flush_session = session.clone();
        let flush = tokio::spawn(async move { flush_session.flush_acks().await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        session.stop().await;
        tokio::time::timeout(Duration::from_secs(2), flush)
            .await
            .expect("stop must cancel the blocked ACK flush")
            .unwrap();
        let _ = release.send(());
        blocker.await.unwrap();
        server.abort();
    }

    /// A session against a local listener that accepts and then holds
    /// the socket open until released, so no reply ever arrives.
    async fn held_session() -> (Session, oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
        held_session_with_offset(Some(0.0)).await
    }

    async fn held_session_with_offset(
        time_offset: Option<f64>,
    ) -> (Session, oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (release, released) = oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let _ = released.await;
            drop(socket);
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset,
        };
        let (session, _updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();
        (session, release, server)
    }

    async fn wait_pending(session: &Session, expected: usize) {
        for _ in 0..10_000 {
            if session.inner.pending.lock().await.len() == expected {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("pending never reached {expected} entries");
    }

    #[tokio::test]
    async fn stopped_session_rejects_send_body_without_registering_pending() {
        let (session, release, server) = held_session().await;
        session.stop().await;
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            session.send_body(vec![1, 0, 0, 0], true, true),
        )
        .await
        .expect("send_body on a stopped session must not hang");
        assert!(
            matches!(
                result,
                Err(SessionError::Io(ref error))
                    if error.kind() == io::ErrorKind::ConnectionAborted
            ),
            "stopped session must reject send_body as session closed"
        );
        assert_eq!(session.inner.pending.lock().await.len(), 0);
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stop_releases_send_body_waiting_on_the_sender_lock() {
        // Issue #25 / CodeRabbit Major: a writer holding the sender
        // (a blocked TCP write) must not make a later send_body hang
        // past stop(); stop returns without taking the sender, and
        // the reply timeout only starts after send_body returns.
        let (session, release, server) = held_session().await;
        let (release_sender, sender_released) = oneshot::channel::<()>();
        let blocker_session = session.clone();
        let blocker = tokio::spawn(async move {
            let _sender = blocker_session.inner.sender.lock().await;
            let _ = sender_released.await;
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let send_session = session.clone();
        let send =
            tokio::spawn(async move { send_session.send_body(vec![1, 0, 0, 0], true, true).await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        session.stop().await;
        let result = tokio::time::timeout(Duration::from_secs(2), send)
            .await
            .expect("stop must release send_body waiting on the sender lock")
            .unwrap();
        assert!(
            matches!(
                result,
                Err(SessionError::Io(ref error))
                    if error.kind() == io::ErrorKind::ConnectionAborted
            ),
            "send_body released by stop must fail as session closed"
        );
        assert_eq!(session.inner.pending.lock().await.len(), 0);
        let _ = release_sender.send(());
        blocker.await.unwrap();
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn transport_close_marks_session_stopped_for_later_sends() {
        // Issue #25 / CodeRabbit Minor: when the transport closes,
        // recv_loop must mark the session stopped; otherwise a later
        // send_body registers a waiter that nothing ever fails and
        // the caller waits out the full reply timeout.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(socket);
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset: Some(0.0),
        };
        let (session, mut updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();
        let closed = tokio::time::timeout(Duration::from_secs(2), updates_rx.recv())
            .await
            .expect("updates channel must close on transport close");
        assert!(closed.is_none());
        assert!(
            session.is_stopped(),
            "recv_loop exit must mark the session stopped"
        );
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            session.send_body(vec![1, 0, 0, 0], true, true),
        )
        .await
        .expect("send_body after transport close must not hang");
        assert!(
            matches!(
                result,
                Err(SessionError::Io(ref error))
                    if error.kind() == io::ErrorKind::ConnectionAborted
            ),
            "send_body after transport close must fail as session closed"
        );
        assert_eq!(session.inner.pending.lock().await.len(), 0);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn ping_timeout_removes_pending_entry() {
        // The held server never replies, so ping runs into its real
        // 10 second timeout; the pending entry must not survive it.
        // invoke_raw waits through the same path.
        let (session, release, server) = held_session().await;
        let ping_session = session.clone();
        let ping = tokio::spawn(async move { ping_session.ping().await });
        wait_pending(&session, 1).await;
        assert!(matches!(ping.await.unwrap(), Err(SessionError::Timeout)));
        assert_eq!(
            session.inner.pending.lock().await.len(),
            0,
            "ping timeout must not leak its pending entry"
        );
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn concurrent_sends_keep_msg_id_and_seq_no_in_wire_order() {
        use tokio::io::AsyncReadExt as _;

        const SENDS: usize = 2;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut tag = [0u8; 1];
            socket.read_exact(&mut tag).await.unwrap();
            assert_eq!(tag, [0xef]);
            let mut packets = Vec::with_capacity(SENDS);
            for _ in 0..SENDS {
                let mut first = [0u8; 1];
                socket.read_exact(&mut first).await.unwrap();
                let words = if first[0] == 0x7f {
                    let mut rest = [0u8; 3];
                    socket.read_exact(&mut rest).await.unwrap();
                    usize::from(rest[0]) | usize::from(rest[1]) << 8 | usize::from(rest[2]) << 16
                } else {
                    usize::from(first[0])
                };
                let mut packet = vec![0u8; words * 4];
                socket.read_exact(&mut packet).await.unwrap();
                packets.push(packet);
            }
            packets
        });
        let auth = AuthKey {
            key: [7; 256],
            server_salt: 0,
            time_offset: Some(0.0),
        };
        let (session, _updates_rx) = Session::connect_with_auth_key(
            (&address.ip().to_string(), address.port()),
            2,
            None,
            auth,
        )
        .await
        .unwrap();

        // Hold the pending lock so the first send is delayed between
        // allocating its (msg_id, seq_no) and registering/sending,
        // exactly the interleaving a busy scheduler can produce. The
        // second send must not overtake it on the wire.
        let pending_guard = session.inner.pending.lock().await;
        let first_session = session.clone();
        let first =
            tokio::spawn(async move { first_session.send_body(vec![0u8; 8], true, true).await });
        for _ in 0..10_000 {
            if *session.inner.seq_counter.lock().await == 1 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(*session.inner.seq_counter.lock().await, 1);
        let second_session = session.clone();
        let second =
            tokio::spawn(async move { second_session.send_body(vec![0u8; 8], true, false).await });
        // Let the second send run as far as it can before releasing
        // the first one.
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        drop(pending_guard);
        first.await.unwrap().unwrap();
        second.await.unwrap().unwrap();

        let packets = tokio::time::timeout(Duration::from_secs(10), server)
            .await
            .expect("server must receive every packet")
            .unwrap();
        assert_eq!(packets.len(), SENDS);
        // Decrypt each outgoing packet the way the server would, and
        // read the (msg_id, seq_no) pair in wire order.
        let auth_key = [7u8; 256];
        let mut previous_msg_id = 0i64;
        for (index, packet) in packets.iter().enumerate() {
            let mut msg_key = [0u8; 16];
            msg_key.copy_from_slice(&packet[8..24]);
            let (aes_key, aes_iv) = mtproto::kdf(&auth_key, &msg_key, true);
            let plain =
                crate::crypto::aes::ige256_decrypt(&packet[24..], &aes_key, &aes_iv).unwrap();
            let msg_id = i64::from_le_bytes(plain[16..24].try_into().unwrap());
            let seq_no = i32::from_le_bytes(plain[24..28].try_into().unwrap());
            assert!(
                msg_id > previous_msg_id,
                "wire msg_id {msg_id} at {index} is not after {previous_msg_id}"
            );
            assert_eq!(
                seq_no,
                i32::try_from(index * 2 + 1).unwrap(),
                "wire seq_no at {index} is out of order"
            );
            previous_msg_id = msg_id;
        }
    }

    fn gzip_packed_body(inner: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(inner).unwrap();
        mgngram_tl::core::GzipPacked {
            packed_data: encoder.finish().unwrap(),
        }
        .to_bytes()
    }

    /// A server-shaped `msg_id` (current timestamp in the high
    /// bits, odd low bits) so dispatch tests pass the replay and
    /// time-window checks wired into `handle_message`.
    fn server_msg_id(n: i64) -> i64 {
        #[allow(clippy::cast_possible_truncation)]
        let now = now_seconds() as i64;
        (now << 32) | (n * 4 + 1)
    }

    fn rpc_result_body(req_msg_id: i64, result: &[u8]) -> Vec<u8> {
        RpcResult::RpcResult {
            req_msg_id,
            result: RawObject(result.to_vec()),
        }
        .to_bytes()
    }

    async fn register_waiter(
        session: &Session,
        msg_id: i64,
    ) -> oneshot::Receiver<Result<Vec<u8>, SessionError>> {
        let (sender, receiver) = oneshot::channel();
        session.inner.pending.lock().await.insert(msg_id, sender);
        receiver
    }

    #[tokio::test]
    async fn ping_worker_exits_on_stop_and_releases_the_session() {
        // Issue #25 item 1: the ping worker must not keep the session
        // (and its auth_key) alive forever after stop().
        let (session, release, server) = held_session().await;
        let weak = Arc::downgrade(&session.inner);
        session.start_ping_worker();
        tokio::time::sleep(Duration::from_millis(50)).await;
        session.stop().await;
        drop(session);
        for _ in 0..200 {
            if weak.upgrade().is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            weak.upgrade().is_none(),
            "ping worker leaked the session after stop"
        );
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn top_level_gzip_packed_rpc_result_resolves_the_waiter() {
        // Issue #25 item 5: a top-level gzip_packed body must be
        // inflated before routing, not sent to the updates channel.
        let (session, release, server) = held_session().await;
        let receiver = register_waiter(&session, 4242).await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let body = gzip_packed_body(&rpc_result_body(4242, &[9, 9, 9, 9]));
        session
            .handle_message(
                Message {
                    msg_id: server_msg_id(100),
                    seq_no: 1,
                    body: RawObject(body),
                },
                &mut sink,
            )
            .await;
        let result = tokio::time::timeout(Duration::from_secs(2), receiver)
            .await
            .expect("gzip_packed rpc_result must resolve the waiter")
            .unwrap()
            .unwrap();
        assert_eq!(result, vec![9, 9, 9, 9]);
        assert!(updates_rx.try_recv().is_err());
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn nested_container_and_gzip_container_messages_are_dispatched() {
        // Issue #25 item 5: nested MsgContainer messages and a
        // gzip_packed container must reach handle_message routing.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);

        let receiver = register_waiter(&session, 777).await;
        let inner = MsgContainer {
            messages: vec![Message {
                msg_id: server_msg_id(200),
                seq_no: 1,
                body: RawObject(rpc_result_body(777, &[1, 2, 3, 4])),
            }],
        };
        let outer = MsgContainer {
            messages: vec![Message {
                msg_id: server_msg_id(201),
                seq_no: 0,
                body: RawObject(inner.to_bytes()),
            }],
        };
        session
            .handle_message(
                Message {
                    msg_id: server_msg_id(202),
                    seq_no: 0,
                    body: RawObject(outer.to_bytes()),
                },
                &mut sink,
            )
            .await;
        let result = tokio::time::timeout(Duration::from_secs(2), receiver)
            .await
            .expect("nested container rpc_result must resolve the waiter")
            .unwrap()
            .unwrap();
        assert_eq!(result, vec![1, 2, 3, 4]);

        let receiver = register_waiter(&session, 888).await;
        let container = MsgContainer {
            messages: vec![Message {
                msg_id: server_msg_id(300),
                seq_no: 1,
                body: RawObject(rpc_result_body(888, &[5, 6, 7, 8])),
            }],
        };
        session
            .handle_message(
                Message {
                    msg_id: server_msg_id(301),
                    seq_no: 0,
                    body: RawObject(gzip_packed_body(&container.to_bytes())),
                },
                &mut sink,
            )
            .await;
        let result = tokio::time::timeout(Duration::from_secs(2), receiver)
            .await
            .expect("gzip_packed container rpc_result must resolve the waiter")
            .unwrap()
            .unwrap();
        assert_eq!(result, vec![5, 6, 7, 8]);
        assert!(updates_rx.try_recv().is_err());
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn new_session_created_adopts_the_server_salt() {
        // Issue #25 item 5: new_session_created carries server_salt;
        // ignoring it leaves the session sending with a stale salt.
        let (session, release, server) = held_session().await;
        let (updates_tx, _updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let mut body = Vec::new();
        body.extend_from_slice(&0x9ec2_0908u32.to_le_bytes());
        body.extend_from_slice(&111i64.to_le_bytes());
        body.extend_from_slice(&222i64.to_le_bytes());
        body.extend_from_slice(&0x1122_3344_5566_7788i64.to_le_bytes());
        session
            .handle_message(
                Message {
                    msg_id: server_msg_id(400),
                    seq_no: 1,
                    body: RawObject(body),
                },
                &mut sink,
            )
            .await;
        assert_eq!(
            *session.inner.salt.lock().await,
            0x1122_3344_5566_7788,
            "new_session_created server_salt must be adopted"
        );
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stop_cancels_a_blocked_send_write() {
        // CodeRabbit on PR39: send_body observes stop while waiting
        // for the sender lock, but not while the transport write
        // itself is blocked, so a ping write could retain the
        // session (and its auth key) past stop() without bound.
        let (session, release, server) = held_session().await;
        let send_session = session.clone();
        // Far larger than any socket buffer, and the held server
        // never reads, so the write blocks part-way through.
        let send = tokio::spawn(async move {
            send_session
                .send_body(vec![0u8; 32 * 1024 * 1024], true, true)
                .await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        session.stop().await;
        let result = tokio::time::timeout(Duration::from_secs(2), send)
            .await
            .expect("stop must cancel a blocked send write")
            .unwrap();
        assert!(
            matches!(
                result,
                Err(SessionError::Io(ref error))
                    if error.kind() == io::ErrorKind::ConnectionAborted
            ),
            "a send write cancelled by stop must fail as session closed"
        );
        assert_eq!(session.inner.pending.lock().await.len(), 0);
        let _ = release.send(());
        server.abort();
    }

    #[tokio::test]
    async fn container_children_share_one_decompression_budget() {
        // CodeRabbit on PR39: the 16 MiB cap applied per inflate
        // call, so every gzip_packed child of one container could
        // expand to the full cap and the sum had no bound.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let mut inner = vec![0u8; 10 * 1024 * 1024];
        inner[..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
        let child = |msg_id| Message {
            msg_id,
            seq_no: 0,
            body: RawObject(gzip_packed_body(&inner)),
        };
        let container = MsgContainer {
            messages: vec![child(server_msg_id(500)), child(server_msg_id(501))],
        };
        session
            .handle_message(
                Message {
                    msg_id: server_msg_id(502),
                    seq_no: 0,
                    body: RawObject(container.to_bytes()),
                },
                &mut sink,
            )
            .await;
        let mut delivered = Vec::new();
        while let Ok(body) = updates_rx.try_recv() {
            delivered.push(body);
        }
        assert_eq!(delivered.len(), 2);
        assert_eq!(delivered[0].len(), inner.len());
        let total: usize = delivered.iter().map(Vec::len).sum();
        assert!(
            total as u64 <= MAX_DECOMPRESSED_SIZE + 1024 * 1024,
            "children of one packet expanded past the shared budget: {total} bytes"
        );
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn replayed_and_out_of_window_server_messages_are_dropped() {
        // Issue #23 item 6 wiring: the same server msg_id routed
        // twice must deliver once, and an id stamped outside the
        // accepted window must not deliver at all.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let mut body = vec![0u8; 8];
        body[..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
        let message = |msg_id| Message {
            msg_id,
            seq_no: 0,
            body: RawObject(body.clone()),
        };
        let repeated = server_msg_id(600);
        session.handle_message(message(repeated), &mut sink).await;
        session.handle_message(message(repeated), &mut sink).await;
        #[allow(clippy::cast_possible_truncation)]
        let stale = ((now_seconds() as i64 - 3600) << 32) | 1;
        session.handle_message(message(stale), &mut sink).await;
        let mut delivered = Vec::new();
        while let Ok(body) = updates_rx.try_recv() {
            delivered.push(body);
        }
        assert_eq!(delivered.len(), 1, "replay and stale ids must drop");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn replayed_container_child_is_dropped() {
        // A fresh outer container id must not smuggle a child id
        // that was already routed.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let mut body = vec![0u8; 8];
        body[..4].copy_from_slice(&0x2222_2222u32.to_le_bytes());
        let child = server_msg_id(701);
        let wrap = |outer| Message {
            msg_id: server_msg_id(outer),
            seq_no: 0,
            body: RawObject(
                MsgContainer {
                    messages: vec![Message {
                        msg_id: child,
                        seq_no: 0,
                        body: RawObject(body.clone()),
                    }],
                }
                .to_bytes(),
            ),
        };
        session.handle_message(wrap(700), &mut sink).await;
        session.handle_message(wrap(702), &mut sink).await;
        let mut delivered = Vec::new();
        while let Ok(body) = updates_rx.try_recv() {
            delivered.push(body);
        }
        assert_eq!(delivered.len(), 1, "replayed child must drop");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn full_updates_channel_spills_without_loss_or_reorder() {
        // Issue #26 item 9 declared full behavior: a full channel
        // spills into the bounded queue instead of dropping,
        // reordering, or blocking routing, and the spilled update
        // is delivered once the consumer drains, in wire order,
        // exactly once.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(1);
        let mut sink = UpdatesSink::new(updates_tx);
        let message = |n: i64, marker: u32| {
            let mut body = vec![0u8; 8];
            body[..4].copy_from_slice(&marker.to_le_bytes());
            Message {
                msg_id: server_msg_id(n),
                seq_no: 0,
                body: RawObject(body),
            }
        };
        assert!(
            session
                .handle_message(message(730, 0x4444_4444), &mut sink)
                .await
        );
        // Routing the second update returns at once even though
        // the channel is full: it waits in the spill queue.
        assert!(
            session
                .handle_message(message(731, 0x5555_5555), &mut sink)
                .await
        );
        assert_eq!(sink.spill.len(), 1);
        let first = updates_rx.recv().await.unwrap();
        assert_eq!(&first[..4], &0x4444_4444u32.to_le_bytes());
        assert!(sink.flush());
        let second = updates_rx.recv().await.unwrap();
        assert_eq!(&second[..4], &0x5555_5555u32.to_le_bytes());
        assert!(updates_rx.try_recv().is_err(), "no duplicate delivery");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn spill_overflow_ends_the_session_loudly() {
        // Past the declared spill bound the session ends and
        // pending waiters fail at once, instead of silently
        // dropping updates or wedging the receive loop.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(1);
        let mut sink = UpdatesSink::with_spill_capacity(updates_tx, 1);
        let waiter = register_waiter(&session, 9998).await;
        let message = |n: i64| {
            let mut body = vec![0u8; 8];
            body[..4].copy_from_slice(&0x6666_6666u32.to_le_bytes());
            Message {
                msg_id: server_msg_id(n),
                seq_no: 0,
                body: RawObject(body),
            }
        };
        assert!(session.handle_message(message(740), &mut sink).await);
        assert!(session.handle_message(message(741), &mut sink).await);
        assert!(
            !session.handle_message(message(742), &mut sink).await,
            "overflow past the spill bound ends routing"
        );
        assert!(session.is_stopped());
        let failed = tokio::time::timeout(Duration::from_secs(2), waiter)
            .await
            .expect("pending waiter fails at once on overflow")
            .unwrap();
        assert!(failed.is_err());
        // The update already in the channel still delivers.
        assert!(updates_rx.recv().await.is_some());
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rpc_reply_progresses_while_updates_channel_is_full() {
        // CodeRabbit Major on PR #45: the pump can await an RPC
        // (difference) while updates fill the bounded channel; the
        // receive loop must still route the reply instead of
        // blocking in updates.send until the RPC times out.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(1);
        let mut sink = UpdatesSink::new(updates_tx);
        let waiter = register_waiter(&session, 9999).await;
        let update = |n: i64, marker: u32| {
            let mut body = vec![0u8; 8];
            body[..4].copy_from_slice(&marker.to_le_bytes());
            Message {
                msg_id: server_msg_id(n),
                seq_no: 0,
                body: RawObject(body),
            }
        };
        // Sequential routing exactly as recv_loop does: fill the
        // channel, route one more update, then the RPC reply.
        let routing = {
            let session = session.clone();
            tokio::spawn(async move {
                assert!(
                    session
                        .handle_message(update(750, 0x7777_7777), &mut sink)
                        .await
                );
                assert!(
                    session
                        .handle_message(update(751, 0x8888_8888), &mut sink)
                        .await
                );
                assert!(
                    session
                        .handle_message(
                            Message {
                                msg_id: server_msg_id(752),
                                seq_no: 0,
                                body: RawObject(rpc_result_body(9999, &[3, 3, 3, 3])),
                            },
                            &mut sink,
                        )
                        .await
                );
                sink
            })
        };
        let reply = tokio::time::timeout(Duration::from_secs(2), waiter)
            .await
            .expect("rpc reply must progress while updates channel is full")
            .unwrap()
            .unwrap();
        assert_eq!(reply, vec![3, 3, 3, 3]);
        let mut sink = tokio::time::timeout(Duration::from_secs(2), routing)
            .await
            .expect("routing must not block on a full updates channel")
            .unwrap();
        // Both updates still deliver in wire order, exactly once.
        let first = updates_rx.recv().await.unwrap();
        assert_eq!(&first[..4], &0x7777_7777u32.to_le_bytes());
        assert!(sink.flush());
        let second = updates_rx.recv().await.unwrap();
        assert_eq!(&second[..4], &0x8888_8888u32.to_le_bytes());
        assert!(updates_rx.try_recv().is_err(), "no duplicate delivery");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn old_child_in_fresh_container_is_delivered_once() {
        // MTProto permits an old message resent inside a container
        // with a fresh identifier: freshness applies to the
        // envelope, replay protection to the child.
        let (session, release, server) = held_session().await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        let mut body = vec![0u8; 8];
        body[..4].copy_from_slice(&0x3333_3333u32.to_le_bytes());
        #[allow(clippy::cast_possible_truncation)]
        let old_child = ((now_seconds() as i64 - 3600) << 32) | 1;
        let wrap = |outer| Message {
            msg_id: server_msg_id(outer),
            seq_no: 0,
            body: RawObject(
                MsgContainer {
                    messages: vec![Message {
                        msg_id: old_child,
                        seq_no: 0,
                        body: RawObject(body.clone()),
                    }],
                }
                .to_bytes(),
            ),
        };
        session.handle_message(wrap(710), &mut sink).await;
        session.handle_message(wrap(711), &mut sink).await;
        let mut delivered = Vec::new();
        while let Ok(body) = updates_rx.try_recv() {
            delivered.push(body);
        }
        assert_eq!(delivered.len(), 1, "old child delivers once, replay drops");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn restored_session_bootstraps_offset_and_recovers_salt() {
        // A restored auth key knows no time offset. With the server
        // 60 seconds ahead, the first authenticated packet must
        // bootstrap the offset instead of being dropped by the
        // future window, and bad_server_salt recovery must reach
        // its handler so invoke can retry with the offered salt.
        let (session, release, server) = held_session_with_offset(None).await;
        let (updates_tx, mut updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        #[allow(clippy::cast_possible_truncation)]
        let server_now = now_seconds() as i64 + 60;
        let at = |seconds: i64, n: i64| (seconds << 32) | (n * 4 + 1);
        let waiter = register_waiter(&session, 4242).await;
        session
            .handle_message(
                Message {
                    msg_id: at(server_now, 720),
                    seq_no: 0,
                    body: RawObject(
                        BadMsgNotification::BadServerSalt {
                            bad_msg_id: 4242,
                            bad_msg_seqno: 0,
                            error_code: 48,
                            new_server_salt: 99,
                        }
                        .to_bytes(),
                    ),
                },
                &mut sink,
            )
            .await;
        let resolved = waiter.await.expect("waiter resolved");
        assert!(
            matches!(resolved, Err(SessionError::Malformed(ref m)) if m == "bad_server_salt"),
            "bad_server_salt must reach the recovery handler: {resolved:?}"
        );
        assert_eq!(*session.inner.salt.lock().await, 99);
        let offset = session
            .inner
            .time_offset
            .lock()
            .await
            .expect("offset bootstrapped");
        assert!((offset - 60.0).abs() < 2.0, "offset {offset}");
        // Traffic stamped at server time now passes the window,
        // and traffic an hour past server time still drops.
        let mut body = vec![0u8; 8];
        body[..4].copy_from_slice(&0x4444_4444u32.to_le_bytes());
        let message = |msg_id| Message {
            msg_id,
            seq_no: 0,
            body: RawObject(body.clone()),
        };
        session
            .handle_message(message(at(server_now, 721)), &mut sink)
            .await;
        session
            .handle_message(message(at(server_now + 3600, 722)), &mut sink)
            .await;
        let mut delivered = Vec::new();
        while let Ok(body) = updates_rx.try_recv() {
            delivered.push(body);
        }
        assert_eq!(delivered.len(), 1);
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn recovery_notification_resynchronizes_a_stale_offset() {
        // With a known offset that no longer matches the server,
        // an authenticated bad_msg_notification outside the window
        // is preserved and re-synchronizes the offset instead of
        // being dropped by the window it exists to repair.
        let (session, release, server) = held_session().await;
        let (updates_tx, _updates_rx) = mpsc::channel(UPDATES_CHANNEL_CAPACITY);
        let mut sink = UpdatesSink::new(updates_tx);
        #[allow(clippy::cast_possible_truncation)]
        let server_now = now_seconds() as i64 + 600;
        let waiter = register_waiter(&session, 4343).await;
        session
            .handle_message(
                Message {
                    msg_id: (server_now << 32) | 1,
                    seq_no: 0,
                    body: RawObject(
                        BadMsgNotification::BadMsgNotification {
                            bad_msg_id: 4343,
                            bad_msg_seqno: 0,
                            error_code: 16,
                        }
                        .to_bytes(),
                    ),
                },
                &mut sink,
            )
            .await;
        let resolved = waiter.await.expect("waiter resolved");
        assert!(
            matches!(resolved, Err(SessionError::Malformed(ref m)) if m == "bad_msg_notification"),
            "{resolved:?}"
        );
        let offset = session
            .inner
            .time_offset
            .lock()
            .await
            .expect("offset known");
        assert!((offset - 600.0).abs() < 2.0, "offset {offset}");
        session.stop().await;
        let _ = release.send(());
        server.await.unwrap();
    }

    #[test]
    fn inflate_if_packed_roundtrip() {
        let inner = vec![1, 0, 0, 0, 42, 0, 0, 0];
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&inner).unwrap();
        let packed = mgngram_tl::core::GzipPacked {
            packed_data: encoder.finish().unwrap(),
        };
        let mut budget = MAX_DECOMPRESSED_SIZE;
        assert_eq!(
            inflate_if_packed_within(&packed.to_bytes(), &mut budget),
            inner
        );
        assert_eq!(budget, MAX_DECOMPRESSED_SIZE - inner.len() as u64);
        assert_eq!(inflate_if_packed_within(&inner, &mut budget), inner);
        // A gzip bomb past the cap is not inflated.
        let big = vec![0u8; 17 * 1024 * 1024];
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&big).unwrap();
        let bomb = mgngram_tl::core::GzipPacked {
            packed_data: encoder.finish().unwrap(),
        };
        let mut budget = MAX_DECOMPRESSED_SIZE;
        assert_eq!(
            inflate_if_packed_within(&bomb.to_bytes(), &mut budget),
            bomb.to_bytes()
        );
        assert_eq!(budget, MAX_DECOMPRESSED_SIZE);
    }
}
