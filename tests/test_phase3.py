"""Phase 3 tests: group settings, warns, captcha, guard actions.

Telegram is faked with a recording client; no network needed.
"""

from __future__ import annotations

import random
import unittest
from types import SimpleNamespace

from mgngram import (
    GroupGuard,
    GroupManager,
    GroupSettings,
    ban_user,
    contains_link,
    is_admin,
    kick_user,
    mute_user,
    parse_captcha_callback,
    register_group_commands,
)


class FakeClock:
    def __init__(self) -> None:
        self.now = 5000.0

    def __call__(self) -> float:
        return self.now

    def advance(self, seconds: float) -> None:
        self.now += seconds


class SettingsTests(unittest.TestCase):
    def test_welcome_placeholders(self) -> None:
        settings = GroupSettings(welcome_text="أهلًا {name} في {chat} ({username})")
        text = settings.render_welcome(name="محمود", chat="الجروب", username="mg")
        self.assertEqual(text, "أهلًا محمود في الجروب (@mg)")

    def test_settings_are_per_chat_copies(self) -> None:
        manager = GroupManager(defaults=GroupSettings(anti_link=True))
        manager.settings(1).anti_link = False
        self.assertTrue(manager.settings(2).anti_link)

    def test_contains_link(self) -> None:
        self.assertTrue(contains_link("شوف https://example.com"))
        self.assertTrue(contains_link("ادخل t.me/channel"))
        self.assertTrue(contains_link("www.spam.xyz"))
        self.assertFalse(contains_link("كلام عادي من غير روابط"))
        self.assertFalse(contains_link(None))


class WarnTests(unittest.TestCase):
    def test_warn_limit_triggers_action_and_resets(self) -> None:
        manager = GroupManager(defaults=GroupSettings(warn_limit=3, warn_action="mute"))
        self.assertIsNone(manager.add_warn(1, 9, "link").action)
        self.assertEqual(manager.add_warn(1, 9, "link").count, 2)
        result = manager.add_warn(1, 9, "link")
        self.assertEqual(result.action, "mute")
        self.assertEqual(manager.warn_count(1, 9), 0)

    def test_remove_and_reset_warns(self) -> None:
        manager = GroupManager()
        manager.add_warn(1, 9)
        manager.add_warn(1, 9)
        self.assertEqual(manager.remove_warn(1, 9), 1)
        manager.reset_warns(1, 9)
        self.assertEqual(manager.warn_count(1, 9), 0)


class ContentTests(unittest.TestCase):
    def test_anti_link_and_banned_words(self) -> None:
        manager = GroupManager(
            defaults=GroupSettings(anti_link=True, banned_words=["سبام"])
        )
        self.assertEqual(manager.check_message(1, "https://x.com"), "link")
        self.assertEqual(manager.check_message(1, "ده سبام"), "banned_word")
        self.assertIsNone(manager.check_message(1, "سلام عليكم"))

    def test_filters_and_notes(self) -> None:
        manager = GroupManager()
        manager.add_filter(1, "سلام", "وعليكم السلام")
        self.assertEqual(manager.match_filter(1, "سلام"), "وعليكم السلام")
        self.assertIsNone(manager.match_filter(1, "سلام عليكم"))
        self.assertTrue(manager.remove_filter(1, "سلام"))
        manager.set_note(1, "قوانين", "ممنوع السبام")
        self.assertEqual(manager.get_note(1, "قوانين"), "ممنوع السبام")
        self.assertEqual(manager.note_names(1), ["قوانين"])
        self.assertTrue(manager.delete_note(1, "قوانين"))


class CaptchaTests(unittest.TestCase):
    def test_challenge_verify_flow(self) -> None:
        clock = FakeClock()
        manager = GroupManager(clock=clock, rng=random.Random(7))
        challenge = manager.new_captcha(1, 9)
        self.assertIn(challenge.answer, challenge.choices)
        self.assertEqual(len(challenge.choices), 4)
        self.assertTrue(manager.is_unverified(1, 9))
        self.assertEqual(manager.verify_captcha(1, 9, challenge.answer + 1), "wrong")
        self.assertEqual(
            manager.verify_captcha(1, 9, challenge.answer, challenge.token), "ok"
        )
        self.assertFalse(manager.is_unverified(1, 9))

    def test_captcha_expiry_and_attempts(self) -> None:
        clock = FakeClock()
        manager = GroupManager(
            defaults=GroupSettings(captcha_timeout=60, captcha_max_attempts=2),
            clock=clock,
            rng=random.Random(3),
        )
        challenge = manager.new_captcha(1, 9)
        clock.advance(61)
        self.assertEqual(manager.verify_captcha(1, 9, challenge.answer), "expired")

        challenge = manager.new_captcha(1, 10)
        manager.verify_captcha(1, 10, challenge.answer + 5)
        self.assertEqual(manager.verify_captcha(1, 10, challenge.answer + 5), "expired")

    def test_parse_captcha_callback(self) -> None:
        self.assertEqual(parse_captcha_callback("mgn:captcha:abc123:12"), ("abc123", 12))
        self.assertIsNone(parse_captcha_callback("mgn:next"))
        self.assertIsNone(parse_captcha_callback(None))


class FakeClient:
    def __init__(self, admin_ids=()) -> None:
        self.calls = []
        self.admin_ids = set(admin_ids)

    async def restrict_chat_member(self, chat_id, user_id, permissions, until_date=None):
        self.calls.append(("restrict", chat_id, user_id, permissions.can_send_messages))

    async def ban_chat_member(self, chat_id, user_id, until_date=None):
        self.calls.append(("ban", chat_id, user_id))

    async def unban_chat_member(self, chat_id, user_id):
        self.calls.append(("unban", chat_id, user_id))

    async def get_chat_member(self, chat_id, user_id):
        status = "ADMINISTRATOR" if user_id in self.admin_ids else "MEMBER"
        return SimpleNamespace(status=SimpleNamespace(name=status))

    async def send_message(self, chat_id, text):
        self.calls.append(("send", chat_id, text))


class FakeMessage:
    def __init__(self, text=None, user_id=9, chat_id=1, new_members=None) -> None:
        self.text = text
        self.caption = None
        self.chat = SimpleNamespace(id=chat_id, title="الجروب")
        self.from_user = SimpleNamespace(
            id=user_id, first_name="عضو", username="member", is_bot=False
        )
        self.new_chat_members = new_members
        self.deleted = False
        self.replies = []

    async def delete(self):
        self.deleted = True

    async def reply(self, text, **kwargs):
        self.replies.append(text)
        return self


class ModerationActionTests(unittest.IsolatedAsyncioTestCase):
    async def test_mute_ban_kick(self) -> None:
        client = FakeClient()
        await mute_user(client, 1, 9, seconds=60)
        await ban_user(client, 1, 9)
        await kick_user(client, 1, 10)
        self.assertEqual(client.calls[0], ("restrict", 1, 9, False))
        self.assertIn(("ban", 1, 9), client.calls)
        self.assertIn(("ban", 1, 10), client.calls)
        self.assertIn(("unban", 1, 10), client.calls)

    async def test_is_admin(self) -> None:
        client = FakeClient(admin_ids={5})
        self.assertTrue(await is_admin(client, 1, 5))
        self.assertFalse(await is_admin(client, 1, 9))


class GuardTests(unittest.IsolatedAsyncioTestCase):
    async def test_link_deleted_and_warned_then_muted(self) -> None:
        manager = GroupManager(
            defaults=GroupSettings(anti_link=True, warn_limit=2, warn_action="mute")
        )
        guard = GroupGuard(manager)
        client = FakeClient()
        first = FakeMessage(text="https://spam.com")
        self.assertEqual(await guard.handle_message(client, first), "warn_delete")
        self.assertTrue(first.deleted)
        second = FakeMessage(text="t.me/spam")
        self.assertEqual(await guard.handle_message(client, second), "warn_mute")
        self.assertIn(("restrict", 1, 9, False), client.calls)

    async def test_admins_are_never_moderated(self) -> None:
        manager = GroupManager(defaults=GroupSettings(anti_link=True))
        guard = GroupGuard(manager)
        client = FakeClient(admin_ids={9})
        message = FakeMessage(text="https://example.com")
        self.assertIsNone(await guard.handle_message(client, message))
        self.assertFalse(message.deleted)

    async def test_filter_and_note_replies(self) -> None:
        manager = GroupManager()
        manager.add_filter(1, "سلام", "وعليكم السلام")
        manager.set_note(1, "قوانين", "ممنوع السبام")
        guard = GroupGuard(manager)
        client = FakeClient()
        message = FakeMessage(text="سلام")
        self.assertEqual(await guard.handle_message(client, message), "filter")
        self.assertEqual(message.replies, ["وعليكم السلام"])
        note_message = FakeMessage(text="#قوانين")
        self.assertEqual(await guard.handle_message(client, note_message), "note")

    async def test_welcome_and_captcha_gate(self) -> None:
        manager = GroupManager(defaults=GroupSettings(captcha_enabled=True))
        guard = GroupGuard(manager)
        client = FakeClient()
        new_user = SimpleNamespace(id=9, first_name="جديد", username="new", is_bot=False)
        join = FakeMessage(new_members=[new_user])
        await guard.handle_new_members(client, join)
        self.assertEqual(len(join.replies), 1)
        self.assertIn("أثبت إنك مش بوت", join.replies[0])
        # Unverified member messages are deleted until they answer.
        message = FakeMessage(text="سلام")
        self.assertEqual(await guard.handle_message(client, message), "captcha_gate")
        self.assertTrue(message.deleted)


class CommandRegistrationTests(unittest.TestCase):
    def test_all_commands_register(self) -> None:
        handlers = []

        class FakeApp:
            def on_message(self, _filter):
                def decorator(fn):
                    handlers.append(fn.__name__)
                    return fn

                return decorator

        register_group_commands(FakeApp(), GroupGuard())
        self.assertEqual(len(handlers), 17)
        self.assertIn("warn_command", handlers)
        self.assertIn("antilink_command", handlers)


if __name__ == "__main__":
    unittest.main()
