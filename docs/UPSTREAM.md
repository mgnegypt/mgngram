# Upstream: Kurigram

MGNGRAM depends on Kurigram; it does not copy its code.

| Item | Value |
| --- | --- |
| Repository | https://github.com/kurigram-org/kurigram |
| Pinned release | v2.2.28 |
| Pinned commit | b44c9ba7cf5c44fa666921ea7b365c047ee1b92e |
| Import name | `pyrogram` |
| License | LGPL-3.0-or-later |

The pin lives in two places that must always agree:
`pyproject.toml` (the dependency) and `src/mgngram/upstream.py`
(the recorded constants `mgngram doctor` checks against).

## Why pinned to the repository, not PyPI

Installing from the official repository at an exact tag means the
installed source is always known and auditable. A package index entry
can lag the repository or differ from it, and MGNGRAM's compatibility
helpers are verified against specific upstream source, not a version
number alone.

## Updating the pin

1. Check the latest Kurigram release in the official repository.
2. Read its release notes for removed or renamed symbols, especially
   anything MGNGRAM or its examples call (`get_users`,
   `download_media`, `reply_photo`, inline/rich buttons, errors).
3. Search the new source for every symbol MGNGRAM uses and confirm
   the signature still matches. A removed symbol gets a compatibility
   helper in `src/mgngram/compat.py` with a test, before the pin moves.
4. Update the tag in `pyproject.toml` and the constants in
   `src/mgngram/upstream.py` in the same commit.
5. Install fresh from the new tag, run the full test suite and
   `mgngram doctor`, and read the CI run's annotations, not only its
   conclusion.
6. Record the change in `CHANGELOG.md`.

Never bump the pin on a version number alone, and never pin an older
release to silence a warning.
