"""Group games: quiz engine, dice and a persistent leaderboard.

Points live in any ``mgngram.storage`` backend, so scores survive
restarts. Quiz sessions are per chat; one active quiz per chat.
"""

from __future__ import annotations

import random
import threading
from dataclasses import dataclass, field
from typing import Any

from .keyboard import Keyboard

QUIZ_PREFIX = "mgn:quiz:"


@dataclass(frozen=True)
class Question:
    text: str
    choices: tuple[str, ...]
    correct: int
    points: int = 10

    def __post_init__(self) -> None:
        if len(self.choices) < 2:
            raise ValueError("A question needs at least two choices.")
        if not 0 <= self.correct < len(self.choices):
            raise ValueError("correct must index one of the choices.")


@dataclass
class QuizResult:
    correct: bool
    points: int
    finished: bool
    next_question: Question | None = None
    score: int = 0


@dataclass
class _Session:
    questions: list[Question]
    index: int = 0
    scores: dict[Any, int] = field(default_factory=dict)


class Leaderboard:
    """Points per user, optionally persistent through storage."""

    def __init__(self, storage: Any = None, *, namespace: str = "points") -> None:
        self._storage = storage
        self._namespace = namespace
        self._points: dict[str, int] = {}
        self._lock = threading.Lock()
        if storage is not None:
            for key in storage.keys(namespace):
                self._points[key] = int(storage.get(namespace, key, 0) or 0)

    def add(self, user_id: Any, points: int) -> int:
        with self._lock:
            total = self._points.get(str(user_id), 0) + points
            self._points[str(user_id)] = total
        if self._storage is not None:
            self._storage.set(self._namespace, str(user_id), total)
        return total

    def get(self, user_id: Any) -> int:
        return self._points.get(str(user_id), 0)

    def top(self, limit: int = 10) -> list[tuple[str, int]]:
        return sorted(self._points.items(), key=lambda item: -item[1])[:limit]


class QuizEngine:
    def __init__(
        self,
        *,
        leaderboard: Leaderboard | None = None,
        rng: random.Random | None = None,
    ) -> None:
        self.leaderboard = leaderboard or Leaderboard()
        self._rng = rng or random.Random()
        self._sessions: dict[Any, _Session] = {}
        self._lock = threading.Lock()

    def start(
        self, chat_id: Any, questions: list[Question], *, shuffle: bool = True
    ) -> Question:
        if not questions:
            raise ValueError("A quiz needs at least one question.")
        ordered = list(questions)
        if shuffle:
            self._rng.shuffle(ordered)
        with self._lock:
            self._sessions[chat_id] = _Session(questions=ordered)
        return ordered[0]

    def current(self, chat_id: Any) -> Question | None:
        session = self._sessions.get(chat_id)
        if session is None or session.index >= len(session.questions):
            return None
        return session.questions[session.index]

    def is_active(self, chat_id: Any) -> bool:
        return self.current(chat_id) is not None

    def answer(self, chat_id: Any, user_id: Any, choice: int) -> QuizResult:
        """Answer the current question; correct answers advance the quiz."""
        with self._lock:
            session = self._sessions.get(chat_id)
            if session is None or session.index >= len(session.questions):
                return QuizResult(correct=False, points=0, finished=True)
            question = session.questions[session.index]
            if choice != question.correct:
                return QuizResult(
                    correct=False, points=0, finished=False,
                    next_question=question,
                    score=session.scores.get(user_id, 0),
                )
            session.index += 1
            session.scores[user_id] = session.scores.get(user_id, 0) + question.points
            finished = session.index >= len(session.questions)
            next_question = None if finished else session.questions[session.index]
            score = session.scores[user_id]
            if finished:
                del self._sessions[chat_id]
        self.leaderboard.add(user_id, question.points)
        return QuizResult(
            correct=True, points=question.points, finished=finished,
            next_question=next_question, score=score,
        )

    def stop(self, chat_id: Any) -> bool:
        with self._lock:
            return self._sessions.pop(chat_id, None) is not None


def quiz_keyboard(question: Question) -> Keyboard:
    keyboard = Keyboard()
    for index, choice in enumerate(question.choices):
        keyboard.button(choice, callback_data=f"{QUIZ_PREFIX}{index}").row()
    return keyboard


def parse_quiz_callback(data: str | None) -> int | None:
    if not data or not data.startswith(QUIZ_PREFIX):
        return None
    try:
        return int(data[len(QUIZ_PREFIX) :])
    except ValueError:
        return None


def roll_dice(rng: random.Random | None = None) -> int:
    """One fair die, 1-6. For the animated version use send_dice."""
    return (rng or random).randint(1, 6)
