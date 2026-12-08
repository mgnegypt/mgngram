"""Per-chat play queues and button controls.

The queue is pure state - current track, upcoming, history, repeat,
shuffle, pause - with no Telegram or audio dependency, so it is fully
testable. ``controls_keyboard`` renders the standard Arabic control
row, ``parse_control_callback`` recognises its callbacks, and
``apply_control`` performs the state change and returns the Arabic
confirmation to show. Actual voice-chat streaming stays with the
caller's audio library (for example py-tgcalls); MGNGRAM owns the
queue and controls around it.
"""

from __future__ import annotations

import random
import threading
from collections import deque
from dataclasses import dataclass, field
from enum import Enum
from typing import Any

from .keyboard import Keyboard
from .media import Track


class RepeatMode(Enum):
    OFF = "off"
    ONE = "one"
    ALL = "all"


@dataclass
class QueuedTrack:
    track: Track
    requested_by: int | str | None = None
    requested_by_name: str = ""


@dataclass
class PlayQueue:
    """Queue state for one chat."""

    current: QueuedTrack | None = None
    upcoming: deque[QueuedTrack] = field(default_factory=deque)
    history: list[QueuedTrack] = field(default_factory=list)
    repeat: RepeatMode = RepeatMode.OFF
    shuffle: bool = False
    paused: bool = False
    _rng: random.Random = field(default_factory=random.Random, repr=False)

    def add(
        self,
        track: Track,
        *,
        requested_by: int | str | None = None,
        requested_by_name: str = "",
    ) -> int:
        """Queue a track. Returns its position (0 = playing now)."""
        item = QueuedTrack(track, requested_by, requested_by_name)
        if self.current is None:
            self.current = item
            self.paused = False
            return 0
        self.upcoming.append(item)
        return len(self.upcoming)

    def next(self) -> QueuedTrack | None:
        """Advance to the next track, honouring repeat and shuffle."""
        if self.current is not None:
            if self.repeat is RepeatMode.ONE:
                self.paused = False
                return self.current
            self.history.append(self.current)
            if self.repeat is RepeatMode.ALL:
                self.upcoming.append(self.current)
        if not self.upcoming:
            self.current = None
            self.paused = False
            return None
        if self.shuffle and len(self.upcoming) > 1:
            index = self._rng.randrange(len(self.upcoming))
            self.upcoming.rotate(-index)
            self.current = self.upcoming.popleft()
            self.upcoming.rotate(index)
        else:
            self.current = self.upcoming.popleft()
        self.paused = False
        return self.current

    def previous(self) -> QueuedTrack | None:
        if not self.history:
            return self.current
        if self.current is not None:
            self.upcoming.appendleft(self.current)
        self.current = self.history.pop()
        self.paused = False
        return self.current

    def skip(self) -> QueuedTrack | None:
        """Skip the current track even under repeat-one."""
        repeat = self.repeat
        if repeat is RepeatMode.ONE:
            self.repeat = RepeatMode.OFF
        try:
            return self.next()
        finally:
            self.repeat = repeat

    def pause(self) -> bool:
        if self.current is None or self.paused:
            return False
        self.paused = True
        return True

    def resume(self) -> bool:
        if self.current is None or not self.paused:
            return False
        self.paused = False
        return True

    def stop(self) -> None:
        self.current = None
        self.upcoming.clear()
        self.paused = False

    def remove(self, position: int) -> QueuedTrack:
        """Remove an upcoming track by 1-based position."""
        items = list(self.upcoming)
        removed = items.pop(position - 1)
        self.upcoming = deque(items)
        return removed

    def cycle_repeat(self) -> RepeatMode:
        order = [RepeatMode.OFF, RepeatMode.ALL, RepeatMode.ONE]
        self.repeat = order[(order.index(self.repeat) + 1) % len(order)]
        return self.repeat

    @property
    def is_playing(self) -> bool:
        return self.current is not None and not self.paused

    def __len__(self) -> int:
        return (1 if self.current else 0) + len(self.upcoming)


class QueueManager:
    """One ``PlayQueue`` per chat, created on demand."""

    def __init__(self) -> None:
        self._queues: dict[Any, PlayQueue] = {}
        self._lock = threading.Lock()

    def get(self, chat_id: Any) -> PlayQueue:
        with self._lock:
            return self._queues.setdefault(chat_id, PlayQueue())

    def drop(self, chat_id: Any) -> None:
        with self._lock:
            self._queues.pop(chat_id, None)

    def __contains__(self, chat_id: Any) -> bool:
        return chat_id in self._queues


CONTROL_PREFIX = "mgn:"
CONTROLS = ("prev", "pause", "resume", "next", "stop", "shuffle", "repeat")


def controls_keyboard(queue: PlayQueue) -> Keyboard:
    """The standard Arabic playback control rows for a queue state."""
    keyboard = Keyboard()
    keyboard.button("السابق", callback_data=f"{CONTROL_PREFIX}prev")
    if queue.paused:
        keyboard.button("تشغيل", callback_data=f"{CONTROL_PREFIX}resume")
    else:
        keyboard.button("إيقاف مؤقت", callback_data=f"{CONTROL_PREFIX}pause")
    keyboard.button("التالي", callback_data=f"{CONTROL_PREFIX}next")
    keyboard.row()
    keyboard.button(
        "خلط: شغال" if queue.shuffle else "خلط: مقفول",
        callback_data=f"{CONTROL_PREFIX}shuffle",
    )
    repeat_labels = {
        RepeatMode.OFF: "تكرار: مقفول",
        RepeatMode.ALL: "تكرار: الكل",
        RepeatMode.ONE: "تكرار: واحدة",
    }
    keyboard.button(repeat_labels[queue.repeat], callback_data=f"{CONTROL_PREFIX}repeat")
    keyboard.button("إنهاء", callback_data=f"{CONTROL_PREFIX}stop")
    return keyboard


def parse_control_callback(data: str | bytes | None) -> str | None:
    """Return the control action in callback data, or ``None``."""
    if isinstance(data, bytes):
        data = data.decode(errors="ignore")
    if not data or not data.startswith(CONTROL_PREFIX):
        return None
    action = data[len(CONTROL_PREFIX) :]
    return action if action in CONTROLS else None


def apply_control(queue: PlayQueue, action: str) -> str:
    """Apply a control action; return the Arabic confirmation text."""
    if action == "pause":
        return "اتوقف مؤقتًا." if queue.pause() else "مفيش حاجة شغالة."
    if action == "resume":
        return "كمّلنا التشغيل." if queue.resume() else "مفيش حاجة واقفة."
    if action == "next":
        item = queue.skip()
        return f"التالي: {item.track.title}" if item else "الطابور خلص."
    if action == "prev":
        item = queue.previous()
        return f"رجعنا لـ: {item.track.title}" if item else "مفيش أغنية قبل كده."
    if action == "stop":
        queue.stop()
        return "وقفنا التشغيل وفضّينا الطابور."
    if action == "shuffle":
        queue.shuffle = not queue.shuffle
        return "الخلط اشتغل." if queue.shuffle else "الخلط اتقفل."
    if action == "repeat":
        mode = queue.cycle_repeat()
        labels = {
            RepeatMode.OFF: "التكرار اتقفل.",
            RepeatMode.ALL: "تكرار الطابور كله.",
            RepeatMode.ONE: "تكرار الأغنية الحالية.",
        }
        return labels[mode]
    raise ValueError(f"Unknown control action: {action}")
