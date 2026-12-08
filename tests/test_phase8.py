"""Phase 8 tests: group growth bundle."""

from __future__ import annotations

import unittest
from types import SimpleNamespace

from mgngram import (
    FedBan,
    ForceSubscribeGate,
    GroupGuard,
    GroupManager,
    GroupSettings,
    MemoryStorage,
    ModLog,
    RaidDetector,
    XPSystem,
    level_for_xp,
)


class FakeClock:
    def __init__(self) -> None:
        self.now = 1000.0

    def __call__(self) -> float:
        return self.now


class RaidTests(unittest.TestCase):
    def test_trigger_and_cooldown(self) -> None:
        clock = FakeClock()
        raid = RaidDetector(threshold=3, window=60, duration=600, clock=clock)
        self.assertFalse(raid.record_join(1, 2))
        self.assertTrue(raid.record_join(1, 1))
        self.assertTrue(raid.is_active(1))
        self.assertFalse(raid.record_join(1, 5))  # already active
        clock.now += 601
        self.assertFalse(raid.is_active(1))

    def test_slow_joins_never_trigger(self) -> None:
        clock = FakeClock()
        raid = RaidDetector(threshold=3, window=60, clock=clock)
        for _ in range(5):
            self.assertFalse(raid.record_join(1, 1))
            clock.now += 61
        self.assertFalse(raid.is_active(1))


class XPTests(unittest.TestCase):
    def test_levels_and_cooldown(self) -> None:
        self.assertEqual(level_for_xp(0), 1)
        self.assertEqual(level_for_xp(100), 2)
        self.assertEqual(level_for_xp(400), 3)
        clock = FakeClock()
        xp = XPSystem(MemoryStorage(), xp_per_message=50, cooldown=60, clock=clock)
        first = xp.award(1, 9)
        self.assertEqual((first.xp, first.awarded), (50, 50))
        blocked = xp.award(1, 9)
        self.assertEqual(blocked.awarded, 0)
        clock.now += 61
        second = xp.award(1, 9)
        self.assertEqual(second.xp, 100)
        self.assertTrue(second.leveled_up)
        self.assertEqual(second.level, 2)

    def test_persistence_and_top(self) -> None:
        storage = MemoryStorage()
        clock = FakeClock()
        xp = XPSystem(storage, xp_per_message=10, cooldown=0, clock=clock)
        xp.award(1, 9)
        xp.award(1, 8)
        xp.award(1, 8)
        reopened = XPSystem(storage, clock=clock)
        self.assertEqual(reopened.get_xp(1, 8), 20)
        self.assertEqual(reopened.top(1)[0], ("8", 20))


class FedBanTests(unittest.TestCase):
    def test_ban_unban_persist(self) -> None:
        storage = MemoryStorage()
        fedban = FedBan(storage)
        fedban.ban(9, "spam")
        self.assertTrue(fedban.is_banned(9))
        self.assertEqual(FedBan(storage).reason(9), "spam")
        self.assertTrue(fedban.unban(9))
        self.assertFalse(FedBan(storage).is_banned(9))


class FakeClient:
    def __init__(self, members=None) -> None:
        self.members = members or {}
        self.sent = []
        self.banned = []

    async def get_chat_member(self, chat_id, user_id):
        if (chat_id, user_id) in self.members:
            return SimpleNamespace(status=self.members[(chat_id, user_id)])
        raise RuntimeError("not a member")

    async def send_message(self, chat_id, text, **kwargs):
        self.sent.append((chat_id, text))

    async def ban_chat_member(self, chat_id, user_id, until_date=None):
        self.banned.append((chat_id, user_id))


class ForceSubscribeTests(unittest.IsolatedAsyncioTestCase):
    async def test_membership_and_cache(self) -> None:
        clock = FakeClock()
        gate = ForceSubscribeGate(cache_ttl=300, clock=clock)
        client = FakeClient(members={("@chan", 9): "member"})
        self.assertTrue(await gate.is_subscribed(client, "@chan", 9))
        self.assertFalse(await gate.is_subscribed(client, "@chan", 10))
        client.members[("@chan", 10)] = "member"
        self.assertFalse(await gate.is_subscribed(client, "@chan", 10))  # cached
        gate.invalidate("@chan", 10)
        self.assertTrue(await gate.is_subscribed(client, "@chan", 10))


class FakeMessage:
    def __init__(self, text="hi", user_id=9, chat_id=1, members=None) -> None:
        self.text = text
        self.caption = None
        self.from_user = SimpleNamespace(
            id=user_id, first_name="عضو", username="user", is_bot=False
        )
        self.chat = SimpleNamespace(id=chat_id, title="جروب")
        self.new_chat_members = members or []
        self.left_chat_member = None
        self.deleted = False
        self.replies = []

    async def delete(self):
        self.deleted = True

    async def reply(self, text, **kwargs):
        self.replies.append(text)


def member(user_id=9, name="عضو"):
    return SimpleNamespace(id=user_id, first_name=name, username="u", is_bot=False)


class GuardGrowthTests(unittest.IsolatedAsyncioTestCase):
    def make_guard(self, settings, **kwargs):
        manager = GroupManager(defaults=settings)
        return GroupGuard(manager, **kwargs), manager

    async def test_fedban_blocks_message_and_join(self) -> None:
        fedban = FedBan(MemoryStorage())
        fedban.ban(9, "spam")
        guard, _ = self.make_guard(GroupSettings(), fedban=fedban)
        client = FakeClient(members={(1, 9): "member"})
        message = FakeMessage()
        self.assertEqual(await guard.handle_message(client, message), "fedban")
        self.assertTrue(message.deleted)
        self.assertIn((1, 9), client.banned)

    async def test_force_subscribe_gate(self) -> None:
        guard, _ = self.make_guard(
            GroupSettings(force_subscribe_chat="@chan"),
            force_subscribe=ForceSubscribeGate(),
        )
        client = FakeClient(members={(1, 9): "member"})
        message = FakeMessage()
        self.assertEqual(
            await guard.handle_message(client, message), "force_subscribe"
        )
        self.assertTrue(message.deleted)
        client.members[("@chan", 9)] = "member"
        guard.force_subscribe.invalidate("@chan", 9)
        self.assertIsNone(await guard.handle_message(client, FakeMessage()))

    async def test_rules_accept_gate(self) -> None:
        guard, manager = self.make_guard(
            GroupSettings(rules_accept_required=True, rules_text="قوانين")
        )
        client = FakeClient(members={(1, 9): "member"})
        join = FakeMessage(members=[member(9)])
        await guard.handle_new_members(client, join)
        self.assertTrue(manager.rules_pending(1, 9))
        message = FakeMessage()
        self.assertEqual(await guard.handle_message(client, message), "captcha_gate")
        callback = SimpleNamespace(
            data="mgn:rules:accept",
            from_user=member(9),
            message=SimpleNamespace(chat=SimpleNamespace(id=1)),
            answer=self._answer,
        )
        self.assertTrue(await guard.handle_growth_callback(client, callback))
        self.assertFalse(manager.rules_pending(1, 9))

    async def _answer(self, *args, **kwargs):
        return None

    async def test_raid_triggers_captcha(self) -> None:
        clock = FakeClock()
        guard, _ = self.make_guard(
            GroupSettings(raid_protection=True, welcome_enabled=False),
            raid=RaidDetector(threshold=2, window=60, clock=clock),
        )
        client = FakeClient()
        join = FakeMessage(members=[member(9), member(10, "تاني")])
        await guard.handle_new_members(client, join)
        self.assertTrue(guard.raid.is_active(1))
        self.assertTrue(any("الهجوم" in reply for reply in join.replies))

    async def test_xp_level_up_announcement(self) -> None:
        clock = FakeClock()
        guard, _ = self.make_guard(
            GroupSettings(xp_enabled=True),
            xp=XPSystem(MemoryStorage(), xp_per_message=100, cooldown=0, clock=clock),
        )
        client = FakeClient(members={(1, 9): "member"})
        await guard.handle_message(client, FakeMessage())
        self.assertTrue(any("للمستوى 2" in text for _, text in client.sent))

    async def test_goodbye_and_modlog(self) -> None:
        guard, _ = self.make_guard(
            GroupSettings(goodbye_enabled=True, log_chat_id="-100"),
            modlog=ModLog(),
        )
        client = FakeClient()
        message = FakeMessage()
        message.left_chat_member = member(9)
        await guard.handle_left_member(client, message)
        self.assertTrue(any("غادر" in reply for reply in message.replies))
        sent = await ModLog().log(
            client, "-100", "ban", chat_title="جروب", target="عضو", reason="spam"
        )
        self.assertTrue(sent)
        self.assertIn("حظر", client.sent[-1][1])


if __name__ == "__main__":
    unittest.main()


class CaptchaRulesWelcomeTests(unittest.IsolatedAsyncioTestCase):
    async def test_welcome_after_captcha_has_rules_button(self) -> None:
        manager = GroupManager(
            defaults=GroupSettings(
                captcha_enabled=True,
                rules_accept_required=True,
                rules_text="قوانين",
            )
        )
        guard = GroupGuard(manager)
        client = FakeClient(members={(1, 9): "member"})
        join = FakeMessage(members=[member(9)])
        await guard.handle_new_members(client, join)
        challenge = manager.pending_captcha(1, 9)
        self.assertIsNotNone(challenge)
        replies = []

        async def reply(text, **kwargs):
            replies.append((text, kwargs.get("reply_markup")))

        async def answer(*args, **kwargs):
            return None

        callback = SimpleNamespace(
            data=f"mgn:captcha:{challenge.token}:{challenge.answer}",
            from_user=member(9),
            message=SimpleNamespace(
                chat=SimpleNamespace(id=1, title="جروب"), reply=reply
            ),
            answer=answer,
        )
        self.assertTrue(await guard.handle_captcha_callback(client, callback))
        self.assertTrue(replies)
        markup = replies[-1][1]
        self.assertIsNotNone(markup)
        callbacks = [
            button.callback_data
            for row in markup.inline_keyboard
            for button in row
        ]
        self.assertIn("mgn:rules:accept", callbacks)
