"""Failures come back as clear error codes, and one failing role never hides another."""

import asyncio
from dataclasses import replace

import httpx2
import pytest

from isensei_sidecar.brain import AdapterError, Brain
from isensei_sidecar.brain.config import RoleConfig
from isensei_sidecar.keys import MemoryStore
from tests.conftest import KEYS, FakeServer, question

ANTHROPIC = "api.anthropic.com"
GEMINI = "generativelanguage.googleapis.com"


def _code(brain: Brain, role: str) -> str:
    with pytest.raises(AdapterError) as info:
        asyncio.run(brain.ask(role, question()))
    return info.value.code


def test_missing_key(brain: Brain, keys: MemoryStore) -> None:
    keys.delete("anthropic")
    assert _code(brain, "picker") == "no_key"


def test_unknown_role(brain: Brain) -> None:
    assert _code(brain, "teacher") == "config"


def test_bad_key_is_auth_error(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "error_401.json", KEY=KEYS["anthropic"])
    assert _code(brain, "picker") == "auth"


def test_wrong_gemini_key_is_auth_not_bad_request(brain: Brain, server: FakeServer) -> None:
    # Gemini answers a wrong key with 400 INVALID_ARGUMENT, not 401.
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        400,
        json={
            "error": {
                "code": 400,
                "message": "API key not valid. Please pass a valid API key.",
                "status": "INVALID_ARGUMENT",
                "details": [
                    {
                        "@type": "type.googleapis.com/google.rpc.ErrorInfo",
                        "reason": "API_KEY_INVALID",
                        "domain": "googleapis.com",
                    }
                ],
            }
        },
    )
    assert _code(brain, "checker") == "auth"


def test_other_400_stays_bad_request(brain: Brain, server: FakeServer) -> None:
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        400,
        json={"error": {"code": 400, "message": "model not found", "status": "INVALID_ARGUMENT"}},
    )
    assert _code(brain, "checker") == "bad_request"


def test_rate_limit(brain: Brain, server: FakeServer) -> None:
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        429, json={"error": {"code": 429, "message": "quota", "status": "RESOURCE_EXHAUSTED"}}
    )
    assert _code(brain, "checker") == "rate_limit"


def test_refusal(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "anthropic_refusal.json")
    assert _code(brain, "picker") == "refused"


def test_gemini_safety_block(brain: Brain, server: FakeServer) -> None:
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        200,
        json={"candidates": [{"finishReason": "SAFETY", "index": 0}], "modelVersion": "x"},
    )
    assert _code(brain, "checker") == "refused"


def test_local_server_not_running(brain: Brain, server: FakeServer) -> None:
    server.fail("localhost", httpx2.ConnectError("connection refused"))
    roles = dict(brain.config.roles)
    roles["picker"] = RoleConfig("picker", provider="ollama", model="qwen3.8:27b")
    here = replace(brain.config.providers["gemini"], base_url="http://localhost:4000")
    brain.config = replace(
        brain.config, roles=roles, providers={**brain.config.providers, "gemini": here}
    )
    with pytest.raises(AdapterError) as info:
        asyncio.run(brain.ask("picker", question()))
    assert info.value.code == "local_down"
    assert "local model server" in info.value.message
    assert _code(brain, "checker") == "local_down"


@pytest.mark.parametrize(
    ("host", "role"),
    [(ANTHROPIC, "picker"), (GEMINI, "checker"), ("api.hcompany.ai", "grounder")],
)
def test_no_way_to_a_cloud_provider(brain: Brain, server: FakeServer, host: str, role: str) -> None:
    server.fail(host, httpx2.ConnectError("getaddrinfo failed"))
    assert _code(brain, role) == "unavailable"


@pytest.mark.parametrize("status", [500, 502, 503, 529])
@pytest.mark.parametrize(
    ("host", "role"),
    [(ANTHROPIC, "picker"), (GEMINI, "checker"), ("api.hcompany.ai", "grounder")],
)
def test_a_fault_at_the_provider_is_not_the_persons_connection(
    brain: Brain, server: FakeServer, host: str, role: str, status: int
) -> None:
    server.routes[host] = lambda _r: httpx2.Response(
        status, json={"error": {"type": "overloaded_error", "message": "Overloaded"}}
    )
    assert _code(brain, role) == "overloaded"


def test_a_gateway_that_gave_up_waiting_is_a_timeout(brain: Brain, server: FakeServer) -> None:
    server.routes[ANTHROPIC] = lambda _r: httpx2.Response(504, json={"error": {"message": "x"}})
    assert _code(brain, "picker") == "timeout"


@pytest.mark.parametrize(
    ("host", "role"),
    [(ANTHROPIC, "picker"), (GEMINI, "checker"), ("api.hcompany.ai", "grounder")],
)
def test_403_tells_a_web_filter_from_the_provider(
    brain: Brain, server: FakeServer, host: str, role: str
) -> None:
    page = "<html><title>Blocked</title>Category: AI. Questions? billing@example.com</html>"
    server.routes[host] = lambda _r: httpx2.Response(403, html=page)
    assert _code(brain, role) == "unavailable"
    for body in (
        {"error": {"message": "Your API key was reported as leaked.", "status": "DENIED"}},
        {"error": "Forbidden"},
    ):
        server.routes[host] = lambda _r, b=body: httpx2.Response(403, json=b)  # type: ignore[misc]
        assert _code(brain, role) == "auth"
    server.routes[host] = lambda _r: httpx2.Response(403, text="Incorrect API key provided")
    assert _code(brain, role) == "auth"


def test_403_for_a_model_is_not_about_the_key(brain: Brain, server: FakeServer) -> None:
    server.routes["api.hcompany.ai"] = lambda _r: httpx2.Response(
        403,
        json={
            "error": {
                "message": "Project does not have access to model `gpt-9`",
                "type": "invalid_request_error",
                "code": "model_not_found",
            }
        },
    )
    assert _code(brain, "grounder") == "bad_request"


def test_one_role_fails_others_still_answer(brain: Brain, server: FakeServer) -> None:
    server.serve(ANTHROPIC, "anthropic_messages.json")
    server.routes[GEMINI] = lambda _r: httpx2.Response(
        503, json={"error": {"code": 503, "message": "overloaded", "status": "UNAVAILABLE"}}
    )
    picker, checker = asyncio.run(brain.ask_roles(["picker", "checker"], question()))
    assert picker.result is not None
    assert checker.error is not None and checker.error.code == "overloaded"
    assert checker.to_json()["ok"] is False


def test_role_list_is_checked(brain: Brain) -> None:
    for roles in ([], ["picker", "picker"], ["a", "b", "c", "d", "e"]):
        with pytest.raises(AdapterError):
            asyncio.run(brain.ask_roles(roles, question()))


# Billing failures, as each provider words them. They must not read as bad requests
# or rate limits, so the app can tell the user to top up their account.
_GEMINI_402 = {
    "error": {
        "code": 402,
        "message": "Your prepayment credits are depleted. Please go to AI Studio to add credits.",
        "status": "FAILED_PRECONDITION",
    }
}
_GEMINI_403_BILLING = {
    "error": {
        "code": 403,
        "message": "This API method requires billing to be enabled.",
        "status": "PERMISSION_DENIED",
    }
}
_GEMINI_429_RATE = {
    "error": {
        "code": 429,
        "message": "You exceeded your current quota, please check your plan and billing details.",
        "status": "RESOURCE_EXHAUSTED",
    }
}
_ANTHROPIC_LOW_CREDIT = {
    "type": "error",
    "error": {
        "type": "invalid_request_error",
        "message": "Your credit balance is too low to access the Anthropic API.",
    },
}
_ANTHROPIC_402 = {
    "type": "error",
    "error": {"type": "billing_error", "message": "There's an issue with your billing."},
}
_ANTHROPIC_SPEND_LIMIT = {
    "type": "error",
    "error": {
        "type": "rate_limit_error",
        "message": "You have reached your API usage limits.",
        "error_code": "enforced_spend_limit_reached",
    },
}
_OPENAI_QUOTA = {
    "error": {
        "message": "You exceeded your current quota, please check your plan and billing details.",
        "type": "insufficient_quota",
        "param": None,
        "code": "insufficient_quota",
    }
}
_OPENAI_RATE = {
    "error": {
        "message": "Rate limit reached for requests per min.",
        "type": "requests",
        "param": None,
        "code": "rate_limit_exceeded",
    }
}


@pytest.mark.parametrize(
    ("host", "role", "status", "body", "expected"),
    [
        (GEMINI, "checker", 402, _GEMINI_402, "no_credit"),
        (GEMINI, "checker", 403, _GEMINI_403_BILLING, "no_credit"),
        (GEMINI, "checker", 429, _GEMINI_429_RATE, "rate_limit"),
        (ANTHROPIC, "picker", 400, _ANTHROPIC_LOW_CREDIT, "no_credit"),
        (ANTHROPIC, "picker", 402, _ANTHROPIC_402, "no_credit"),
        (ANTHROPIC, "picker", 429, _ANTHROPIC_SPEND_LIMIT, "no_credit"),
        ("api.hcompany.ai", "grounder", 429, _OPENAI_QUOTA, "no_credit"),
        ("api.hcompany.ai", "grounder", 429, _OPENAI_RATE, "rate_limit"),
        (
            "api.hcompany.ai",
            "grounder",
            402,
            {"error": {"message": "Payment Required"}},
            "no_credit",
        ),
    ],
)
def test_billing_errors_have_their_own_code(
    brain: Brain, server: FakeServer, host: str, role: str, status: int, body: object, expected: str
) -> None:
    server.routes[host] = lambda _r: httpx2.Response(status, json=body)
    assert _code(brain, role) == expected
