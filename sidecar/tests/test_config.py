from pathlib import Path

import pytest

from isensei_sidecar.brain import AdapterError
from isensei_sidecar.brain.config import builtin_config, load_config

GOOD = """
[providers.local]
kind = "openai"
base_url = "http://localhost:11434/v1"

[roles.picker]
provider = "local"
model = "qwen3.8:27b"
temperature = 0
"""


def test_builtin_defaults_follow_the_proposal() -> None:
    config = builtin_config()
    picker, picker_provider = config.role("picker")
    checker, checker_provider = config.role("checker")
    assert (picker.model, picker_provider.kind) == ("claude-opus-5-5", "anthropic")
    assert (checker.model, checker_provider.kind) == ("gemini-3.6-flash", "gemini")
    # Picker and checker must come from different model families.
    assert picker_provider.kind != checker_provider.kind
    assert config.role("grounder")[0].model == "holo4-35b-a3b"
    assert config.providers["ollama"].is_local and config.providers["ollama"].key is None


def test_load_user_file(tmp_path: Path) -> None:
    path = tmp_path / "models.toml"
    path.write_text(GOOD, encoding="utf-8")
    config = load_config(path)
    assert list(config.roles) == ["picker"]
    assert config.summary()["providers"]["local"]["local"] is True


def test_a_file_from_notepad(tmp_path: Path) -> None:
    path = tmp_path / "models.toml"
    path.write_text("# نماذجي\n" + GOOD, encoding="utf-8-sig")  # with a byte order mark
    assert list(load_config(path).roles) == ["picker"]
    for other in ("utf-16", "utf-16-le", "cp1256"):
        path.write_bytes(("# نماذجي\n" + GOOD).encode(other))
        with pytest.raises(AdapterError) as info:
            load_config(path)
        assert info.value.code == "config" and str(path) in info.value.message


def test_env_var_points_at_file(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    path = tmp_path / "models.toml"
    path.write_text(GOOD, encoding="utf-8")
    monkeypatch.setenv("ISENSEI_MODELS_CONFIG", str(path))
    assert load_config().source == str(path)


@pytest.mark.parametrize(
    ("text", "message"),
    [
        # A key pasted into the file is refused, never read.
        (GOOD.replace('kind = "openai"', 'kind = "openai"\napi_key = "sk-x"'), "unknown field"),
        (GOOD.replace("http://localhost:11434", "http://example.com"), "plain http"),
        (GOOD.replace('provider = "local"', 'provider = "nope"'), "not a configured provider"),
        (GOOD.replace('kind = "openai"', 'kind = "cohere"'), "kind must be"),
        (GOOD + 'effort = "huge"\n', "effort must be"),
        (GOOD.replace("temperature = 0", "temperature = 5"), "temperature"),
        ('[providers.a]\nkind = "anthropic"\n', "needs a 'key'"),
        ("not toml [", "not valid TOML"),
    ],
)
def test_bad_files_fail_clearly(tmp_path: Path, text: str, message: str) -> None:
    path = tmp_path / "models.toml"
    path.write_text(text, encoding="utf-8")
    with pytest.raises(AdapterError) as info:
        load_config(path)
    assert info.value.code == "config"
    assert message in info.value.message


def test_summary_has_no_secrets() -> None:
    summary = builtin_config().summary()
    assert summary["providers"]["anthropic"]["key"] == "anthropic"  # a name, not a value
