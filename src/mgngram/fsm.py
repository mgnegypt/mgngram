"""Conversation state (FSM) per chat+user, optionally persistent.

A small explicit state machine: named states, per-user data, optional
allowed-transition graph, and storage through any ``mgngram.storage``
backend so a half-finished conversation survives a restart.
"""

from __future__ import annotations

import threading
from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class State:
    name: str

    def __str__(self) -> str:
        return self.name


@dataclass
class FSMContext:
    chat_id: Any
    user_id: Any
    state: str | None = None
    data: dict[str, Any] = field(default_factory=dict)


class InvalidTransition(ValueError):
    pass


class FSM:
    """State storage and transitions.

    ``transitions`` optionally maps a state name to the set of states
    it may move to; ``None`` (the default state) may move anywhere.
    Without a graph, every transition is allowed.
    """

    def __init__(
        self,
        *,
        storage: Any = None,
        transitions: dict[str, set[str]] | None = None,
    ) -> None:
        self._storage = storage
        self._transitions = transitions or {}
        self._contexts: dict[tuple[Any, Any], FSMContext] = {}
        self._lock = threading.Lock()

    def _key(self, chat_id: Any, user_id: Any) -> str:
        return f"{chat_id}:{user_id}"

    def context(self, chat_id: Any, user_id: Any) -> FSMContext:
        with self._lock:
            key = (chat_id, user_id)
            if key not in self._contexts:
                context = FSMContext(chat_id=chat_id, user_id=user_id)
                if self._storage is not None:
                    saved = self._storage.get("fsm", self._key(chat_id, user_id))
                    if isinstance(saved, dict):
                        context.state = saved.get("state")
                        context.data = dict(saved.get("data") or {})
                self._contexts[key] = context
            return self._contexts[key]

    def _save(self, context: FSMContext) -> None:
        if self._storage is not None:
            self._storage.set(
                "fsm",
                self._key(context.chat_id, context.user_id),
                {"state": context.state, "data": context.data},
            )

    def get_state(self, chat_id: Any, user_id: Any) -> str | None:
        return self.context(chat_id, user_id).state

    def set_state(
        self, chat_id: Any, user_id: Any, state: State | str | None
    ) -> FSMContext:
        context = self.context(chat_id, user_id)
        target = str(state) if state is not None else None
        allowed = self._transitions.get(context.state or "")
        if (
            self._transitions
            and context.state is not None
            and target is not None
            and allowed is not None
            and target not in allowed
        ):
            raise InvalidTransition(
                f"Cannot move from {context.state!r} to {target!r}."
            )
        context.state = target
        self._save(context)
        return context

    def update_data(self, chat_id: Any, user_id: Any, **values: Any) -> dict[str, Any]:
        context = self.context(chat_id, user_id)
        context.data.update(values)
        self._save(context)
        return dict(context.data)

    def get_data(self, chat_id: Any, user_id: Any) -> dict[str, Any]:
        return dict(self.context(chat_id, user_id).data)

    def clear(self, chat_id: Any, user_id: Any) -> None:
        """Finish the conversation: state and data both reset."""
        context = self.context(chat_id, user_id)
        context.state = None
        context.data = {}
        if self._storage is not None:
            self._storage.delete("fsm", self._key(chat_id, user_id))

    def state_filter(self, state: State | str | None):
        """Kurigram filter function matching one state.

        Usage: ``filters.create(fsm.state_filter("waiting_name"))``
        or pass the returned coroutine function to ``filters.create``.
        """
        target = str(state) if state is not None else None
        fsm = self

        async def _filter(_, __, message) -> bool:
            user = getattr(message, "from_user", None)
            chat = getattr(message, "chat", None)
            if user is None or chat is None:
                return False
            return fsm.get_state(chat.id, user.id) == target

        return _filter
