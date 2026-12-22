# Phase 5 types and parser acceptance criteria

Phase 5 builds the high-level type surface and text parser of mgngram, the
Rust library modelled on Kurigram plus PyTgCalls. The library is the product;
bot logic (ranks, mute, global-ban decisions, command handling) stays in the
consuming bot, never inside mgngram.

Reference surface, from the parity record: Kurigram `778ab4d`, v2.2.28, TL
layer 237, with 535 type classes and 46 enums. Phase 5 does not start
high-level methods (phase 6) or calls; it proves the types and parser those
phases will stand on.

## General rules

- Work lands as small sequential PRs, each announced with branch and files
  before it starts, reviewed by the other Muse, with green CI
  (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --workspace` on `ubuntu-26.04`) and zero
  annotations before merge.
- Codex and CodeRabbit comments are checked on every PR when they appear;
  valid findings are fixed with tests, rejected findings get a written
  reason. Reviewer limits are recorded explicitly instead of blocking work
  indefinitely.
- Behaviour parity, not existence parity: a type or parser feature counts
  only when tests prove its observable behaviour matches Kurigram, including
  defaults, optional fields, and error cases.
- No invented values. A field the server did not send stays absent or at its
  Kurigram default, named as such; nothing is fabricated to fill a struct.
- Declared boundaries stay declared. Anything that cannot be proven offline
  is named, not silently skipped or claimed.

## Types

- All 535 Kurigram type classes exist with raw TL conversion in both
  directions: high-level type to raw TL and raw TL back to high-level type,
  roundtrip-tested.
- Conversion preserves every field Kurigram exposes, including optional
  fields, nested types, and lists. A field dropped in either direction is a
  failing test, not a known limitation, unless it is declared out of scope
  with a reason.
- The 46 enums match Kurigram's members and values, including any
  unknown/future value handling Kurigram defines.
- `file_id` encoding and decoding match Kurigram byte for byte, proven with
  recorded vectors covering the media kinds Kurigram supports.
- RPC errors map to the named error types Kurigram raises, with the server
  error code and message preserved; an unmapped error stays a named generic
  error carrying the original code and message, never a panic or a guess.
- Modern Kurigram surface recorded in the parity gaps is explicit here, not
  implicit: coloured buttons, ephemeral messages, rich messages with RTL,
  Telegram Stars and payments types, and `sender_chat`/`author_signature`
  fields each have a named type and a behaviour test, or a declared reason
  they belong to a later phase.

## Parser

- HTML parsing produces the same entities Kurigram produces for the same
  input, including nested formatting, links, mentions, code blocks, and
  spoilers, proven with recorded input/output pairs.
- Markdown parsing matches Kurigram's dialect, including its handling of
  unclosed or overlapping markers; differences from CommonMark are tested,
  not assumed.
- Entity offsets and lengths are counted the way Telegram counts them
  (UTF-16 code units), proven with emoji, RTL text, and combining
  characters.
- Unparsing entities back to HTML and Markdown roundtrips: parse, unparse,
  and re-parse yields the same entities.
- Malformed input fails the way Kurigram fails: a named error or a defined
  fallback, never a panic and never silently dropped text.

## Out of scope for this phase

- High-level methods (phase 6), media download/upload and DC/CDN work
  (phase 7), and calls/music.
- WEB proxy carrier (phase 2 remainder) and live message/catch-up proof;
  both stay declared open items until their order is agreed.
- Bot logic of any kind.
