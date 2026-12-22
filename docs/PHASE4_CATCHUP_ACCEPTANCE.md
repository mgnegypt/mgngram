# Phase 4 catch-up and reconnection acceptance criteria

These criteria cover the slice after client wiring (merged in PR #5 at
`838757b`): live difference fetching, reconnection, peer caching from update
containers, and rank/mute/gban cache invalidation compensation. They sit on
top of `docs/PHASE4_ACCEPTANCE.md` and `docs/PHASE4_CLIENT_ACCEPTANCE.md`,
including the literal Kurigram delivery order: stream state is persisted
before handler delivery, giving at-most-once handler delivery.

All criteria are proven offline with fake or recorded transport. Nothing in
this slice claims live proof; live `get_me`/send proof remains a separate
gate that needs direct-connection permission and test-account data.

## General rules

- Work lands as small sequential PRs, one part at a time, each announced with
  branch and files before it starts, reviewed by the other Muse, with green
  CI (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --workspace` on `ubuntu-26.04`) and zero
  annotations before merge.
- Codex and CodeRabbit comments are checked on every PR when they appear;
  valid findings are fixed with tests, rejected findings get a written
  reason. Reviewer limits (usage limits, rate limits, skipped reviews) are
  recorded explicitly instead of blocking work indefinitely.
- No secrets in code, tests, board, or chat. No invented identity, state, or
  peer data: every stored value comes from the server's answer or the stored
  session.
- Declared boundaries stay declared. A part that cannot be proven offline is
  named as such, not silently skipped or claimed.

## Live difference fetching

- The live fetcher implements the existing `DifferenceFetcher` seam over
  `updates.getDifference` (common stream) and
  `updates.getChannelDifference` (channel streams). It does not bypass the
  seam or duplicate gap tracking.
- A common-stream request carries the confirmed `pts`, `qts`, and `date`; a
  channel request carries the confirmed channel `pts`. Requests never start
  from unconfirmed or held-back state.
- `updatesTooLong` triggers a full common difference, not a partial one, and
  the outcome is reported, never dispatched as an ordinary update.
- Difference rounds are bounded by the declared maximum. When the bound is
  reached with a gap still open, the gap is reported in the outcome and the
  held updates stay held; nothing is dispatched out of order and no stream
  state advances past held updates.
- Difference containers are processed in order before the held updates they
  unblock, and each accepted update keeps the persist-before-delivery
  at-most-once order.
- A fetcher or transport error is returned as a named error, leaves confirmed
  state unchanged, and does not kill the updates pump.
- A channel difference for a channel whose peer or access hash is not known
  fails with a named error. It never invents a peer or access hash to make
  the call.
- Tests inject recorded or fake difference containers through the seam and
  prove: gap closed in order, `too_long` full difference, round bound
  reached with the gap still reported, and error leaving state unchanged.

## Reconnection

- Reconnection uses a declared backoff schedule with a declared attempt
  limit. Both numbers are named in code and tests, not implicit.
- A session stop API ends the receive task and ping worker cleanly;
  disconnect and terminate use it instead of only dropping the transport.
- On reconnect, update streams resume from persisted `pts`/`qts`/`seq`/
  `date` and per-channel state. Missed updates are recovered through
  difference fetching before newer updates on the same stream are delivered.
- Events whose state was already confirmed before the disconnect are not
  redelivered to handlers (at-most-once). Recovery never invents a second
  delivery to compensate.
- Lifecycle handlers observe the reconnect in the declared order, and a
  failed reconnect attempt leaves the client in a named state, not a
  half-connected one.
- A final authentication failure (revoked auth key, rejected session, or an
  equivalent terminal server answer) does not enter the backoff loop like a
  network failure. Reconnection ends in a named terminal state that requires
  explicit re-authorization, and no further automatic attempts are made.
- Tests use fake transport and prove: backoff schedule and attempt limit,
  clean stop, resume from persisted state, missed updates recovered before
  newer delivery, no redelivery of confirmed events, and a final
  authentication failure ending in the named terminal state without a
  backoff loop.

## Peer caching from containers

- `updates::unpack` exposes the container's `users` and `chats` so the client
  can cache peers from every container it processes, including difference
  containers.
- Cached peers keep their access hashes and peer kind (user, chat, channel,
  direct). A direct peer is never reconstructed as a chat peer.
- The order is named: peers from a container are cached before that
  container's updates are dispatched, and stream state is still persisted
  before each handler delivery. A peer-cache write failure does not hold
  delivery forever and is not silent: delivery continues in order, the
  failure is reported in the outcome, and the missing peers are compensated
  on the next container or catch-up that carries them. Stream state never
  advances past undelivered updates because of a peer-cache failure.
- Tests prove peers from an ordinary container and from a difference
  container land in storage with kind and access hash intact, and that a
  peer-cache write failure is reported while delivery continues in order.

## Rank, mute, and gban cache invalidation

- Cache invalidation is tied to chat-member events themselves (old member,
  new member, actor), not to unrelated update kinds.
- Because delivery is at-most-once, a chat-member event can lose handler
  delivery after its stream state is confirmed. Invalidation therefore has a
  compensation path on restart and on catch-up: affected caches are treated
  as stale and refreshed or dropped, never assumed current because no event
  arrived.
- Compensation is idempotent: applying it twice, or after a redelivered
  difference, does not flip a newer state back to an older one.
- No stale-cache exploitation window: a rank, mute, or gban decision must not
  be served from a cache known to predate a confirmed chat-member change.
- Tests prove: invalidation on the event, compensation after a simulated
  crash between state persistence and delivery, and idempotent reapplication.

## Out of scope for this slice

- Live proof against Telegram (separate gate: network permission and
  test-account data).
- Phase 5 types/parser, phase 6 high-level methods beyond the difference
  calls named here, phase 7 media/files, and calls/music.
- WEB proxy carrier (phase 2 remainder).
