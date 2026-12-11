# iSensei sidecar

Python process started by the Tauri app. It holds the **brain**: one interface to
any model, so the app can ask two or three models the same question (with a
screenshot) and compare. Talks JSON-RPC 2.0 over stdio, one JSON object per line.
It opens no network port and never clicks or types. Managed with [uv](https://docs.astral.sh/uv/).

```powershell
cd sidecar
uv sync                 # create .venv from uv.lock (every package pinned by hash)
uv run pytest           # tests (recorded provider replies, no network)
uv run ruff check .     # lint
uv run ruff format .    # format
uv run mypy             # types
uv run python -m isensei_sidecar --version
```

## Providers and roles

The adapter speaks to three provider families through their official SDKs:

| `kind`      | SDK            | Covers                                                    |
| ----------- | -------------- | --------------------------------------------------------- |
| `anthropic` | `anthropic`    | Claude                                                    |
| `gemini`    | `google-genai` | Gemini                                                    |
| `openai`    | `openai`       | OpenAI, and any OpenAI-compatible server: Ollama, LM Studio, H Company (Holo), gateways |

A **role** (`picker`, `checker`, `grounder`, or any name) is played by one model
from one provider. Which model plays which role is set in a TOML file, so trying
another pairing is a config change. The built-in defaults
([`default_models.toml`](src/isensei_sidecar/brain/default_models.toml)) follow the
proposal still being decided: Claude Opus 5.5 picks, Gemini 3.6 Flash checks, Holo4
grounds. Deciding what to do with the answers (agreement, confidence) is the caller's job.

Config file, first match wins: `--config`, the `ISENSEI_MODELS_CONFIG` variable,
`%APPDATA%\iSensei\models.toml` (Windows), then the built-in defaults. Unknown
fields are rejected, so a key pasted into the file fails loudly. Plain `http://`
is allowed only for localhost.

```toml
[providers.ollama]
kind = "openai"
base_url = "http://localhost:11434/v1"   # local: no key

[roles.picker]
provider = "ollama"
model = "qwen3.8:27b"
max_tokens = 2048
temperature = 0        # ignored by Claude, which rejects it
# effort = "high"      # Claude: output_config.effort; OpenAI: reasoning_effort
# timeout_s = 60
```

## Privacy

- **Local-only mode.** Add this to `models.toml`, or set `ISENSEI_LOCAL_ONLY=1`
  (the variable can turn it on, never off). Any role whose provider is not on
  this machine (a loopback address or `localhost`) then fails with
  `local_only` and no request is made. `models.config` reports `local_only`.

  ```toml
  [privacy]
  local_only = true
  ```

- **Secrets in text.** Before every model call, the system prompt and every text
  part are scrubbed: card numbers (Luhn), IBANs (mod-97), Emirates ID and US SSN
  numbers, emails, API keys and tokens, and values after "password:" or "PIN:"
  become `[hidden card number]` and so on. The Rust core already did this, and
  painted over the pixels, before the screenshot left it; this is the second
  line. Both use the same cases (`src-tauri/src/privacy/vectors.json`).
- **No files.** The sidecar never writes screenshots or anything else to disk. A
  test scans the code for file writes and runs a request with an image in empty
  folders to check nothing appears.

## API keys

Keys live in the OS keychain (Windows Credential Manager in v0.1, via `keyring`,
which also covers macOS Keychain and Linux Secret Service). They are never written
to files or logs: every key read is registered for redaction, all log lines and
JSON-RPC replies pass through the redactor, and key-shaped strings are masked even
if unknown. A test fails if a key appears in either.

```powershell
uv run python -m isensei_sidecar keys set anthropic   # prompts, input hidden
uv run python -m isensei_sidecar keys status
```

## JSON-RPC methods

| Method          | Params                               | Result                                       |
| --------------- | ------------------------------------ | -------------------------------------------- |
| `system.ping`   | none                                 | `{"version"}`                                |
| `models.config` | none                                 | providers and roles (key names only)         |
| `models.reload` | none                                 | re-reads the config file                     |
| `models.ask`    | `{"roles": [...], "request": {...}}` | `{"results": {role: {"ok": true, "result"}   \| {"ok": false, "error": {"code", "message"}}}}` |
| `keys.status`   | none                                 | `{key_name: bool}`                           |
| `keys.set`      | `{"name", "value"}`                  | `{}` (value never echoed or logged)          |
| `keys.delete`   | `{"name"}`                           | `{}`                                         |

A request is `{"system"?, "max_tokens"?, "json_schema"?, "messages": [{"role":
"user"|"assistant", "content": "text" | [{"type": "text", "text"} | {"type":
"image", "data": base64, "media_type": "image/png"|"image/jpeg"|"image/webp"}]}]}`,
up to 5 images of 15 MB each. Roles are asked concurrently; one failing role never
hides the others. Error codes: `bad_request`, `config`, `no_key`, `auth`,
`rate_limit`, `timeout`, `unavailable`, `refused`, `bad_response`.

## Live smoke test (your own keys)

```powershell
uv run python -m isensei_sidecar keys set anthropic
uv run python -m isensei_sidecar keys set gemini
uv run python -m isensei_sidecar ask picker,checker "Where is the Bold button?" --image calc.png
# Local, no key: `ollama pull qwen3-vl:8b`, point a role at it in models.toml, then:
uv run python -m isensei_sidecar --config models.toml ask picker "What is on screen?" --image calc.png
```

The Rust side (`src-tauri/src/sidecar/`) starts the sidecar and has an end-to-end
test against the real process: `cargo test -- --ignored`.
