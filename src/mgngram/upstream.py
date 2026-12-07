"""The exact Kurigram release MGNGRAM is built and tested against.

MGNGRAM does not copy Kurigram's code. It depends on the official
repository at one pinned release tag, and every MGNGRAM release records
the tag and commit it was verified against. See docs/UPSTREAM.md.
"""

from __future__ import annotations

UPSTREAM_NAME = "Kurigram"
UPSTREAM_REPO = "https://github.com/kurigram-org/kurigram"
UPSTREAM_VERSION = "2.2.28"
UPSTREAM_TAG = "v2.2.28"
UPSTREAM_COMMIT = "b44c9ba7cf5c44fa666921ea7b365c047ee1b92e"


def installed_upstream_version() -> str | None:
    """Return the installed Kurigram (``pyrogram``) version, if present."""
    try:
        import pyrogram
    except ImportError:
        return None
    return getattr(pyrogram, "__version__", None)


def check_upstream() -> dict[str, object]:
    """Compare the installed Kurigram against the pinned release.

    Returns a plain dict so callers (the CLI doctor, tests, user code)
    can decide how to present a mismatch instead of guessing.
    """
    installed = installed_upstream_version()
    return {
        "name": UPSTREAM_NAME,
        "repo": UPSTREAM_REPO,
        "pinned_version": UPSTREAM_VERSION,
        "pinned_tag": UPSTREAM_TAG,
        "pinned_commit": UPSTREAM_COMMIT,
        "installed_version": installed,
        "matches_pin": installed == UPSTREAM_VERSION,
    }
