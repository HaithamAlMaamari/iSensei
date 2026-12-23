"""A cloud model that is far slower than usual is asked once more; the first reply counts."""

from __future__ import annotations

import asyncio
from collections.abc import Callable
from dataclasses import replace

import pytest

from isensei_sidecar.brain import Brain, ChatRequest
from isensei_sidecar.brain import adapter as adapter_module
from isensei_sidecar.brain.adapter import SLOW_REPLY_S, SLOW_THINKING_REPLY_S, slow_after
from isensei_sidecar.brain.config import RoleConfig, builtin_config
from isensei_sidecar.brain.types import AdapterError, ChatResult
from isensei_sidecar.keys import MemoryStore
from tests.conftest import KEYS, question

Reply = str | AdapterError


class FakeModel:
    """Answers each request after its own delay, in the order the requests are sent."""

    def __init__(self, *replies: tuple[float, Reply]) -> None:
        self.replies = list(replies)
        self.sent = 0
        self.cancelled = 0

    async def complete(self, role: RoleConfig, request: ChatRequest) -> ChatResult:
        delay, reply = self.replies[self.sent]
        self.sent += 1
        try:
            await asyncio.sleep(delay)
        except asyncio.CancelledError:
            self.cancelled += 1
            raise
        if isinstance(reply, AdapterError):
            raise reply
        return ChatResult(text=reply, provider="fake", model=role.model)


Ask = Callable[..., ChatResult]


@pytest.fixture
def ask(monkeypatch: pytest.MonkeyPatch) -> Ask:
    monkeypatch.setattr(adapter_module, "slow_after", lambda _role, _request: 0.05)

    def run(model: FakeModel, role: str = "picker", ask_again: bool = True) -> ChatResult:
        monkeypatch.setattr(adapter_module, "make_provider", lambda *_: model)
        brain = Brain(builtin_config(), MemoryStore(KEYS), ask_again=ask_again)

        async def once() -> ChatResult:
            try:
                return await brain.ask(role, question())
            finally:
                await asyncio.sleep(0)  # let a cancelled request end

        return asyncio.run(once())

    return run


def test_a_usual_reply_is_asked_for_once(ask: Ask) -> None:
    model = FakeModel((0, "first"))
    assert ask(model).text == "first"
    assert model.sent == 1


def test_the_first_reply_wins_and_the_other_request_is_dropped(ask: Ask) -> None:
    model = FakeModel((5, "slow"), (0, "second"))
    assert ask(model).text == "second"
    assert (model.sent, model.cancelled) == (2, 1)


def test_the_slow_reply_still_counts_when_it_comes_first(ask: Ask) -> None:
    model = FakeModel((0.1, "slow"), (5, "second"))
    assert ask(model).text == "slow"
    assert (model.sent, model.cancelled) == (2, 1)


def test_a_failed_second_request_does_not_lose_the_first(ask: Ask) -> None:
    model = FakeModel((0.1, "slow"), (0, AdapterError("rate_limit", "too many")))
    assert ask(model).text == "slow"


def test_both_failing_is_a_failure(ask: Ask) -> None:
    model = FakeModel((0.1, AdapterError("timeout", "x")), (0, AdapterError("unavailable", "y")))
    with pytest.raises(AdapterError) as caught:
        ask(model)
    assert caught.value.code == "timeout"


def test_a_model_that_declines_is_not_overruled_by_its_other_reply(ask: Ask) -> None:
    model = FakeModel((5, "slow"), (0, AdapterError("refused", "no")))
    with pytest.raises(AdapterError) as caught:
        ask(model)
    assert caught.value.code == "refused"


def test_an_early_failure_is_not_asked_again(ask: Ask) -> None:
    model = FakeModel((0, AdapterError("unavailable", "x")))
    with pytest.raises(AdapterError):
        ask(model)
    assert model.sent == 1


def test_the_bench_asks_once(ask: Ask) -> None:
    model = FakeModel((0.1, "slow"))
    assert ask(model, ask_again=False).text == "slow"
    assert model.sent == 1


def test_a_model_on_this_machine_is_asked_once(ask: Ask, monkeypatch: pytest.MonkeyPatch) -> None:
    from isensei_sidecar.brain.config import ProviderConfig

    monkeypatch.setattr(ProviderConfig, "is_local", property(lambda _self: True))
    model = FakeModel((0.1, "slow"))
    assert ask(model).text == "slow"
    assert model.sent == 1


def test_a_cancelled_question_drops_both_requests(monkeypatch: pytest.MonkeyPatch) -> None:
    model = FakeModel((5, "slow"), (5, "second"))
    monkeypatch.setattr(adapter_module, "slow_after", lambda _role, _request: 0.02)
    monkeypatch.setattr(adapter_module, "make_provider", lambda *_: model)
    brain = Brain(builtin_config(), MemoryStore(KEYS), ask_again=True)

    async def stop_early() -> None:
        with pytest.raises(asyncio.TimeoutError):
            await asyncio.wait_for(brain.ask("picker", question()), 0.1)
        await asyncio.sleep(0)

    asyncio.run(stop_early())
    assert (model.sent, model.cancelled) == (2, 2)


def test_a_checker_with_its_usual_thinking_gets_longer() -> None:
    roles = builtin_config().roles
    assert slow_after(roles["picker"], question()) == SLOW_REPLY_S
    assert slow_after(roles["checker"], question()) == SLOW_THINKING_REPLY_S
    assert slow_after(roles["checker"], replace(question(), light=("checker",))) == SLOW_REPLY_S


def test_another_key_store_keeps_the_setting() -> None:
    brain = Brain(builtin_config(), MemoryStore(KEYS), ask_again=True)
    assert brain.with_keys(MemoryStore({}))._ask_again
