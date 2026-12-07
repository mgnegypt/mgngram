"""The ``mgngram`` command line.

For now it ships one command, ``doctor``, which reports the MGNGRAM
version and whether the installed Kurigram matches the pinned release
this MGNGRAM was verified against. Project scaffolding
(``mgngram new ...``) is planned in docs/ROADMAP.md.
"""

from __future__ import annotations

import argparse
import sys

from . import __version__
from .upstream import check_upstream


def _doctor() -> int:
    info = check_upstream()
    print(f"MGNGRAM {__version__}")
    print(f"Upstream: {info['name']} {info['pinned_tag']} ({info['pinned_commit'][:12]})")
    print(f"Installed Kurigram: {info['installed_version'] or 'not installed'}")
    if info["matches_pin"]:
        print("Status: OK - installed Kurigram matches the pinned release.")
        return 0
    print("Status: MISMATCH - reinstall from the pinned tag, see docs/UPSTREAM.md.")
    return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="mgngram", description="MGNGRAM tools")
    subparsers = parser.add_subparsers(dest="command")
    subparsers.add_parser("doctor", help="Check MGNGRAM and Kurigram versions")
    args = parser.parse_args(argv)
    if args.command == "doctor":
        return _doctor()
    parser.print_help()
    return 0


if __name__ == "__main__":
    sys.exit(main())
