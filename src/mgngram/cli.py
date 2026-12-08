"""The ``mgngram`` command line.

- ``mgngram download <url>`` - download from YouTube, YouTube Live,
  TikTok, Facebook, Instagram, Spotify or SoundCloud.
- ``mgngram probe <url>`` - metadata only, no download.
- ``mgngram doctor`` - versions against the Kurigram pin + API surface.
- ``mgngram check`` - verify upstream symbols MGNGRAM relies on.
- ``mgngram update-check`` - newer Kurigram release detection only.

MGNGRAM installs from GitHub only; there is no PyPI package.
"""

from __future__ import annotations

import argparse
import sys

from . import __version__
from .downloader import QUALITIES, Downloader, format_duration
from .surface import check_api_surface, check_for_upstream_update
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
    print(f"API surface: BROKEN - {len(report.problems)} missing/changed symbols.")
    return 1


def _check() -> int:
    report = check_api_surface()
    for result in report.results:
        mark = "ok" if result.status == "ok" else "MISSING"
        print(f"[{mark}] {result.spec.path}")
    for removed, replacement in report.removed_covered.items():
        print(f"[covered] {removed} -> {replacement}")
    return 0 if report.ok else 1


def _update_check() -> int:
    info = check_for_upstream_update()
    print(f"Pinned Kurigram: {info.pinned_tag}")
    print(f"Latest Kurigram: {info.latest_tag or 'unknown'}")
    if info.update_available:
        print("Update available. Follow docs/UPSTREAM.md before moving the pin.")
    else:
        print("Up to date.")
    return 0


def _probe(url: str) -> int:
    info = Downloader().probe(url)
    print(f"Platform: {info.platform}")
    print(f"Title: {info.title}")
    if info.uploader:
        print(f"Uploader: {info.uploader}")
    if info.duration:
        print(f"Duration: {format_duration(info.duration)}")
    if info.is_live:
        print("Live: yes")
    return 0


def _download(args: argparse.Namespace) -> int:
    downloader = Downloader(args.out, cookies_file=args.cookies)

    def on_progress(progress) -> None:
        if progress.percent is not None:
            print(f"\rDownloading... {progress.percent:.0f}%", end="", flush=True)

    result = downloader.download(
        args.url,
        quality=args.quality,
        audio=args.audio,
        live_duration=args.live_duration,
        live_from_start=args.live_from_start,
        on_progress=on_progress,
    )
    print(f"\nSaved: {result.path}")
    print(f"Title: {result.title}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="mgngram", description="MGNGRAM tools")
    subparsers = parser.add_subparsers(dest="command")
    subparsers.add_parser("doctor", help="Check MGNGRAM and Kurigram versions")
    subparsers.add_parser("check", help="Verify the upstream API surface")
    subparsers.add_parser("update-check", help="Check for a newer Kurigram release")
    probe_parser = subparsers.add_parser("probe", help="Show link metadata")
    probe_parser.add_argument("url")
    download_parser = subparsers.add_parser("download", help="Download a link")
    download_parser.add_argument("url")
    download_parser.add_argument("--quality", choices=list(QUALITIES), default="best")
    download_parser.add_argument("--audio", action="store_true")
    download_parser.add_argument("--out", default="downloads")
    download_parser.add_argument("--cookies", default=None)
    download_parser.add_argument("--live-duration", type=int, default=None)
    download_parser.add_argument("--live-from-start", action="store_true")
    args = parser.parse_args(argv)
    if args.command == "doctor":
        return _doctor()
    if args.command == "check":
        return _check()
    if args.command == "update-check":
        return _update_check()
    if args.command == "probe":
        return _probe(args.url)
    if args.command == "download":
        return _download(args)
    parser.print_help()
    return 0


if __name__ == "__main__":
    sys.exit(main())
