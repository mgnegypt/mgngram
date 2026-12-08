"""Phase 5 tests: FSM, middleware, plugins, scaffolding."""

from __future__ import annotations

import compileall
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from mgngram import (
    FSM,
    ErrorMiddleware,
    InvalidTransition,
    MemoryStorage,
    SpamGuard,
    State,
    ThrottlingMiddleware,
    TimingMiddleware,
    apply_middleware,
    load_plugins,
    scaffold,
)
from mgngram.cli import main as cli_main
from mgngram.templates import TEMPLATE_NAMES


class FSMTests(unittest.TestCase):
    def test_state_and_data(self) -> None:
        fsm = FSM()
        self.assertIsNone(fsm.get_state(1, 9))
        fsm.set_state(1, 9, State("waiting_name"))
        fsm.update_data(1, 9, name="محمود")
        self.assertEqual(fsm.get_state(1, 9), "waiting_name")
        self.assertEqual(fsm.get_data(1, 9), {"name": "محمود"})
        fsm.clear(1, 9)
        self.assertIsNone(fsm.get_state(1, 9))
        self.assertEqual(fsm.get_data(1, 9), {})

    def test_transition_graph(self) -> None:
        fsm = FSM(transitions={"waiting_name": {"waiting_age"}, "waiting_age": set()})
        fsm.set_state(1, 9, "waiting_name")
        fsm.set_state(1, 9, "waiting_age")
        with self.assertRaises(InvalidTransition):
            fsm.set_state(1, 9, "waiting_name")

    def test_persistence_across_instances(self) -> None:
        storage = MemoryStorage()
        FSM(storage=storage).set_state(1, 9, "step_one")
        reopened = FSM(storage=storage)
        self.assertEqual(reopened.get_state(1, 9), "step_one")


class FSMFilterTests(unittest.IsolatedAsyncioTestCase):
    async def test_state_filter(self) -> None:
        fsm = FSM()
        fsm.set_state(1, 9, "waiting_name")
        message = SimpleNamespace(
            chat=SimpleNamespace(id=1), from_user=SimpleNamespace(id=9)
        )
        self.assertTrue(await fsm.state_filter("waiting_name")(None, None, message))
        self.assertFalse(await fsm.state_filter("other")(None, None, message))


class FakeMessage:
    def __init__(self, text="hi", user_id=9, chat_id=1) -> None:
        self.text = text
        self.caption = None
        self.from_user = SimpleNamespace(id=user_id)
        self.chat = SimpleNamespace(id=chat_id)
        self.replies = []

    async def reply(self, text, **kwargs):
        self.replies.append(text)


class MiddlewareTests(unittest.IsolatedAsyncioTestCase):
    async def test_order_outermost_first(self) -> None:
        order = []

        def make(name):
            async def middleware(handler, client, message):
                order.append(f"{name}-in")
                result = await handler(client, message)
                order.append(f"{name}-out")
                return result

            return middleware

        async def handler(client, message):
            order.append("handler")
            return "done"

        wrapped = apply_middleware(handler, [make("a"), make("b")])
        self.assertEqual(await wrapped(None, FakeMessage()), "done")
        self.assertEqual(order, ["a-in", "b-in", "handler", "b-out", "a-out"])

    async def test_throttling_blocks(self) -> None:
        guard = SpamGuard(user_limit=1, user_window=60)
        calls = []

        async def handler(client, message):
            calls.append(message.text)
            return "ok"

        wrapped = apply_middleware(handler, [ThrottlingMiddleware(guard)])
        self.assertEqual(await wrapped(None, FakeMessage("one")), "ok")
        self.assertIsNone(await wrapped(None, FakeMessage("two")))
        self.assertEqual(calls, ["one"])

    async def test_error_and_timing(self) -> None:
        timing = TimingMiddleware()

        async def handler(client, message):
            raise ValueError("boom")

        wrapped = apply_middleware(handler, [timing, ErrorMiddleware()])
        message = FakeMessage()
        self.assertIsNone(await wrapped(None, message))
        self.assertEqual(len(message.replies), 1)
        self.assertEqual(len(timing.samples), 1)


class PluginTests(unittest.TestCase):
    def test_load_from_directory_with_failure_isolation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "good.py").write_text(
                "def register(app, context):\n    app.append('good')\n",
                encoding="utf-8",
            )
            (root / "broken.py").write_text(
                "raise RuntimeError('nope')\n", encoding="utf-8"
            )
            (root / "_private.py").write_text(
                "def register(app, context):\n    app.append('private')\n",
                encoding="utf-8",
            )
            app: list[str] = []
            # The broken plugin logs its traceback on purpose; capture it
            # so CI annotations stay clean.
            with self.assertLogs("mgngram.plugins", level="ERROR"):
                report = load_plugins(app, directory=root)
            self.assertEqual(app, ["good"])
            self.assertEqual(report.loaded, ["good"])
            self.assertEqual([result.name for result in report.failed], ["broken"])


class ScaffoldTests(unittest.TestCase):
    def test_every_template_scaffolds_and_compiles(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            for template in TEMPLATE_NAMES:
                root = scaffold(template, "my-bot", Path(tmp) / template)
                self.assertTrue((root / "bot.py").exists())
                self.assertTrue((root / "README.md").exists())
                self.assertTrue((root / ".env.example").exists())
                requirements = (root / "requirements.txt").read_text(encoding="utf-8")
                self.assertIn("github.com/mgnegypt/mgngram", requirements)
                self.assertTrue(compileall.compile_file(root / "bot.py", quiet=1))

    def test_refuses_overwrite_and_unknown_template(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = scaffold("basic-bot", "my-bot", Path(tmp) / "proj")
            with self.assertRaises(FileExistsError):
                scaffold("basic-bot", "my-bot", root)
            with self.assertRaises(ValueError):
                scaffold("nope", "x", Path(tmp) / "other")

    def test_cli_new(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            import os

            cwd = os.getcwd()
            os.chdir(tmp)
            try:
                self.assertEqual(cli_main(["new", "group-bot", "my-group"]), 0)
                self.assertTrue((Path(tmp) / "my-group" / "bot.py").exists())
                self.assertEqual(cli_main(["new", "group-bot", "my-group"]), 1)
            finally:
                os.chdir(cwd)


if __name__ == "__main__":
    unittest.main()
