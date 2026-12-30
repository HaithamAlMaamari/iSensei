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

In the installed app, add keys in the main window's settings. From a terminal:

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
| `models.save`   | `{"roles": {role: {"provider"?, "model"?, "effort"?}}, "local_only"?}` | writes the models file, then returns the new config |
| `models.ask`    | `{"roles": [...], "request": {...}}` | `{"results": {role: {"ok": true, "result"}   \| {"ok": false, "error": {"code", "message"}}}}` |
| `models.connect` | `{}` | `{}`; opens the connections for the next question, sending no key and no question |
| `point.ask`     | `{"question", "snapshot", "language"?, "settings"?}` | the pointing decision (see below) |
| `lessons.list`  | `{"process"?}`                       | `{"lessons", "errors", "folder"}`            |
| `lessons.record.start` | `{"title", "language", "app": {"name", "process"}, "ui_language"?, "candidates"?}` | `{"recording": true}` |
| `lessons.record.step` | `{"action", "target"?, "keys"?, "image"?, "window_rect"?, "target_rect"?, "hide"?}` | `{"steps"}` |
| `lessons.record.finish` | `{"draft"?}`                     | `{"id", "folder", "steps", "drafted"}`       |
| `lessons.record.cancel` | none                             | `{"recording": false}`                       |
| `keys.status`   | none                                 | `{key_name: bool}`                           |
| `keys.set`      | `{"name", "value"}`                  | `{}` (value never echoed or logged)          |
| `keys.delete`   | `{"name"}`                           | `{}`                                         |

A request is `{"system"?, "max_tokens"?, "json_schema"?, "messages": [{"role":
"user"|"assistant", "content": "text" | [{"type": "text", "text"} | {"type":
"image", "data": base64, "media_type": "image/png"|"image/jpeg"|"image/webp"}]}]}`,
up to 5 images of 15 MB each. Roles are asked concurrently; one failing role never
hides the others. Error codes: `bad_request`, `config`, `no_key`, `auth`,
`rate_limit`, `no_credit` (account out of credit, over its spend limit or without
billing), `timeout`, `unavailable` (no way to the provider), `overloaded` (a fault at the
provider), `local_down` (the model server on this machine isn't running), `refused`,
`bad_response`.

`models.save` is how the settings screen changes roles. It writes the file named
by `ISENSEI_MODELS_CONFIG`, or else `%APPDATA%\iSensei\models.toml`, keeping
every other setting, and refuses anything `models.toml` would refuse. Apart from a
lesson the person chooses to record (`lessons/record.py`, see `docs/lessons.md`),
it is the only place the sidecar writes a file (`brain/save.py`; a test holds every
other module to no writes).

## Packaged build

Installed copies run a one-folder PyInstaller build, not `uv`:

```powershell
uv sync --locked --group build
uv run pyinstaller packaging/isensei-sidecar.spec --noconfirm --clean
uv run python packaging/smoke_test.py dist/isensei-sidecar/isensei-sidecar.exe
```

`dist/isensei-sidecar/` holds `isensei-sidecar.exe` and its `sidecar-runtime/`
folder. The smoke test starts it, pings it and asks every provider kind against a
closed local port, so it proves the SDKs load without calling any real API.
`scripts/build-installer.ps1` does all of this and then builds the installer
(see `docs/packaging.md`).

## Pointing (`point.ask`, WP4)

`isensei_sidecar.point` decides which numbered box to point at, or none. Accuracy
first: a wrong point is far worse than "not sure".

1. Picker and checker (different model families) each pick a box on the marked
   screenshot plus a text list of the boxes, at the same time.
2. Same control: point. A combo box and the text box inside it (same name, one
   inside the other) count as one control. Both none: don't point. "Not sure" when the
   words name another control of the same kind beside it, and not the one picked.
3. Different boxes: a runoff. Both models see only the proposed boxes, close up,
   are told what was proposed, and pick again on their own. They must agree on a
   box first proposed with `high` confidence (the picker's medium-confidence picks
   were wrong about half the time on the first PC run, and in the re-run both
   models twice talked each other into one). A picker that found no box at first must
   be highly confident of the checker's. Otherwise "not sure", naming the boxes.
4. The checker failed (no key, no credit, network): never point on the picker
   alone; `not_sure` with reason `checker_failed` (or `none` /
   `checker_failed_none` when the picker found nothing). Only with no checker
   set at all may the picker point alone: it must say `high` confidence and pick
   the same box again on the zoomed view.
5. No usable boxes, or a model saw the control without a box: the grounder gives a
   raw point. It counts only if it lands on a real control (a box, or a
   `controls` entry from UI Automation or OCR smaller than a quarter of the
   window), and the picker and checker both confirm it on a zoomed view with only
   that control marked. Such points carry `less_sure: true`.
6. A picker failure is an error, never the checker's answer alone.

Request: `question`; `snapshot` = `{status, window: {rect, rtl_layout},
candidates: [WP2 Candidate JSON], controls?: [{name, control_type, rect}],
image: {width, height, bgra: base64} | {png: base64}}`; optional `language`
(`ar`/`en`, detected from the question otherwise) and `settings` (`picker`,
`checker`, `grounder` role names, `null` to turn one off; `zoom`; `lesson_exact`,
off by default; `ahead`, on by default: ask the likely next question while the models still
answer the one before it, and drop it if it isn't needed). Rects are
physical screen pixels; the image is the window at `window.rect`.

Result: `action` (`point`, `none`, `not_sure`, `cannot_see`, `error`), `target`
(`id`, `name`, `control_type`, `rect`, `enabled`; `id` 0 for a control that had no
mark), `explanation` (the model's words, only if in the question's language, else
empty so the UI uses its own wording), `risk` (`{risky, kinds}` from the models and
from delete/send/pay words in the question and target name, English and Arabic),
`alternatives` (boxes the models picked when not sure), `less_sure`, `best_guess`
(false when the answer came from a recorded lesson), `source` (`lesson` or `model`),
`lesson` (`{id, title, step, steps}` when from a lesson, else null), `reason`,
`rounds` (each role's pick per round, for the test bench; `overlap_ms` is the time a round
ran beside another one), `latency_ms` (what the person waited for the models), `usage`
(without questions that were dropped).

A recorded lesson for the app in front answers first (`docs/lessons.md`). Send the
app's process name as `snapshot.window.process`, its name as `snapshot.window.app`
(`LibreOffice Calc`, `mspaint`; told to the models) and, for a process that runs several
apps, which one as `snapshot.window.module` (`calc`; lessons with a module need it). Both
models must agree on the lesson and then on the step's control; with no checker set up
there is no lesson answer. Its reasons: `lesson_` + any pointing reason when the models
agreed, `lesson_not_on_screen` (the models found the step doesn't fit this screen),
`lesson_other_control` (both models agreed on a control of another kind than the
step's, such as a tab when the step is a field on it; the step is said in words),
`lesson_say` (a shortcut step), and `lesson_exact` only with `settings.lesson_exact`
(exact match pointed at without a pointing round; for the bench). The explanation is the lesson's own words. A `lesson` round comes first in
`rounds`; its picks carry `lesson`, the lesson id each model picked (absent for none).

`reason` codes for the UI's wording: `agreed`, `agreed_same_control`, `agreed_after_runoff`, `both_none`,
`disagree`, `checker_failed`, `single_confirmed`, `single_none` /
`checker_failed_none`, `..._low_confidence`, `..._not_confirmed`, `..._no_zoom`,
`no_candidates`, `picker_unsure`, `container_unsure`, `unclear_position` (the target is a field
reported on top of another field, so the pointer could land on the wrong one),
`words_name_another` (the words name the control beside the picked one),
`unmarked` / `no_candidates` + `_ground_confirmed`,
`_ground_none`, `_ground_off_target`, `_ground_not_confirmed`,
`window_<status>` (`cannot_see`), `no_picker`, `picker_<error code>`.

Images stay in memory; marks are drawn in pure Python (no Pillow). Neither the
question nor any pixels are logged.

Prompt caching: each request sends the parts that stay the same for one screen
first (instructions, then the marked screenshot, then the box list) and the
question last. With Claude the instructions and the box list are marked as cache
points, so a second question about an unchanged screen within 5 minutes reads
nearly the whole prompt from the cache (billed at a twentieth of the input price on
Opus 5.5; the first request pays a quarter extra to write it). Gemini caches
matching prefixes on its own once they pass its minimum size. `usage` gives
`input_tokens` (all input), `cache_read_tokens` and `cache_write_tokens`, per pick
and in total.

Quick offline check of the logic (the official score is the test bench's):

```powershell
uv run python -m isensei_sidecar.point.eval path\to\cases          # recorded replies
uv run python -m isensei_sidecar.point.eval path\to\cases --live   # real models, costs cents
```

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
