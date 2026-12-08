"""The ``mgngram`` command line.

- ``mgngram doctor`` - MGNGRAM/Kurigram versions against the pin,
  plus the upstream API surface summary.
- ``mgngram check`` - verify every upstream symbol MGNGRAM relies on
  exists in the installed Kurigram with the expected parameters.
- ``mgngram update-check`` - ask GitHub whether a newer Kurigram
  release exists than the pinned one. Detection only; moving the pin
  follows docs/UPSTREAM.md.

- ``mgngram new <template> <name>`` - scaffold a ready bot project
  (music-bot, group-bot, ai-bot, basic-bot). MGNGRAM installs from
  GitHub only; there is no PyPI package, by decision.
"""

from __future__ import annotations

import argparse
import sys

from . import __version__
from .surface import check_api_surface, check_for_upstream_update
from .templates import TEMPLATE_NAMES, scaffold
from .upstream import check_upstream


def _doctor() -> int:
    info = check_upstream()
    print(f"MGNGRAM {__version__}")
    print(f"Upstream: {info['name']} {info['pinned_tag']} ({info['pinned_commit'][:12]})")
    print(f"Installed Kurigram: {info['installed_version'] or 'not installed'}")
    if not info["matches_pin"]:
        print("Status: MISMATCH - reinstall from the pinned tag, see docs/UPSTREAM.md.")
        return 1
    report = check_api_surface()
    total = len(report.results)
    if report.ok:
        print(f"API surface: OK - all {total} required symbols present.")
        print("Status: OK - installed Kurigram matches the pinned release.")
        return 0
    print(f"API surface: {len(report.problems)} of {total} symbols have problems.")
    print("Run `mgngram check` for details.")
    return 1


def _check() -> int:
    report = check_api_surface()
    for result in report.results:
        mark = "ok" if result.status == "ok" else result.status.upper()
        line = f"[{mark}] {result.spec.path}"
        if result.detail:
            line += f" - {result.detail}"
        print(line)
    for removed, replacement in report.removed_covered.items():
        print(f"[covered] {removed} was removed upstream; use {replacement}")
    if report.ok:
        print(f"All {len(report.results)} required symbols are present.")
        return 0
    print(f"{len(report.problems)} symbol(s) need attention before upgrading.")
    return 1


def _update_check() -> int:
    try:
        info = check_for_upstream_update()
    except Exception as error:  # network, rate limit, bad payload
        print(f"Could not check for Kurigram updates: {error}")
        return 1
    print(f"Pinned Kurigram: {info.pinned_tag}")
    print(f"Latest Kurigram: {info.latest_tag or 'unknown'}")
    if info.update_available:
        print(f"Update available: {info.release_url}")
        print("Follow docs/UPSTREAM.md before moving the pin.")
    else:
        print("No update: the pin is the latest release.")
    return 0


def _new(template: str, name: str) -> int:
    try:
        root = scaffold(template, name)
    except (ValueError, FileExistsError) as error:
        print(error)
        return 1
    print(f"Created {template} project in {root}/")
    print("Next: pip install -r requirements.txt, fill .env, run python bot.py")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="mgngram", description="MGNGRAM tools")
    subparsers = parser.add_subparsers(dest="command")
    subparsers.add_parser("doctor", help="Check MGNGRAM and Kurigram versions")
    subparsers.add_parser("check", help="Verify the upstream API surface")
    subparsers.add_parser("update-check", help="Check for a newer Kurigram release")
    new_parser = subparsers.add_parser("new", help="Scaffold a new bot project")
    new_parser.add_argument("template", choices=list(TEMPLATE_NAMES))
    new_parser.add_argument("name", help="Project directory name")
    backup_parser = subparsers.add_parser(
        "backup", help="Export SQLite storage to a JSON backup"
    )
    backup_parser.add_argument("--db", default="mgngram.db")
    backup_parser.add_argument("--out", default="mgngram-backup.json")
    restore_parser = subparsers.add_parser(
        "restore", help="Restore a JSON backup into SQLite storage"
    )
    restore_parser.add_argument("--db", default="mgngram.db")
    restore_parser.add_argument("--in", dest="source", default="mgngram-backup.json")
    args = parser.parse_args(argv)
    if args.command == "doctor":
        return _doctor()
    if args.command == "check":
        return _check()
    if args.command == "update-check":
        return _update_check()
    if args.command == "new":
        return _new(args.template, args.name)
    if args.command == "backup":
        from .backup import backup_to_file, export_storage
        from .storage import SQLiteStorage

        storage = SQLiteStorage(args.db)
        try:
            entries = sum(len(v) for v in export_storage(storage)["data"].values())
            backup_to_file(storage, args.out)
        finally:
            storage.close()
        print(f"Backed up {entries} entries to {args.out}")
        return 0
    if args.command == "restore":
        from .backup import restore_from_file
        from .storage import SQLiteStorage

        storage = SQLiteStorage(args.db)
        try:
            count = restore_from_file(storage, args.source)
        finally:
            storage.close()
        print(f"Restored {count} entries from {args.source}")
        return 0
    parser.print_help()
    return 0


if __name__ == "__main__":
    sys.exit(main())
