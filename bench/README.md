# Test bench

Pointing test set, its scorer and report (WP8), and later the test bot. This is the only place in the repo where automation (clicking, typing, replaying input) is allowed. Product code must never import from here. Today nothing in the bench clicks or types: screens are set up by hand.

Fixtures describe the expected control by name and type, never by screen coordinates. Public apps only: LibreOffice Calc and Writer, Paint, Calculator and Windows Settings (Notepad is a sanity check only). No employer screens or data.

## What it measures

Each item is a typed question, in English or Arabic, asked on one screen of a public app, with the controls that would be a right answer, or "none" when nothing on that screen answers it. A pointer (the product's WP4 logic, or a baseline) answers each case, and the bench scores it:

| Outcome | When                                                                                  |
| ------- | ------------------------------------------------------------------------------------- |
| right   | pointed at an accepted control, or did not point when the answer is "none"            |
| wrong   | pointed at any other control, at nothing, or at anything when the answer is "none"    |
| refused | said none / not sure / can't see although a right control was on screen (never wrong) |
| error   | the pointer failed (network, key); counted in the total, never right                  |

**Pass bar (SPEC v0.4):** on each set of pass-bar apps (Calc since v0.1; Paint, Calculator, Settings and Writer together since v0.1.2), per question language, right at least 90% and wrong under 2%. The report also shows 95% intervals: with about 200 cases, 2% is 4 wrong points, so the bar needs roughly 0 to 3 wrong per language to be convincing.

Arabic questions run on both an Arabic and an English UI (many Arabic speakers use English software); English questions run on the English UI.

## Layout

```
pointing/
  targets/<app>.toml          controls: types + names per UI language (+ automation id)
  states/<app>.toml           screen states and how to set each up by hand
  items/<app>/<state>.<lang>.toml   questions (append only; ids never change)
  screens/<app>/<state>.<ui>/ screen.toml, dump.json (WP2 see_dump), image.png
  lessons/<app>/<id>/lesson.toml   recorded lessons for the lesson bench
  lessons/cases.toml          lesson bench: lesson x screen -> mark to point at, or none
  lesson-languages/           lessons used with the app in the other language, and their cases
  docs/pages/<app>/           sample how-to pages for the docs bench (shared/: no app)
  docs/cases.toml             docs bench: question -> passage that answers it, or none
  docs/points.toml            docs bench, live: screen per passage and controls that count
  guide/tasks.toml            step-by-step guide bench: goal, control per step, last screen
  guide/fields.toml           goals for fields a guide reaches: is the person there, or go on
  configs/bakeoff.toml        models config for the bake-off (names only, no keys)
  sample/                     public sample files to open while capturing
results/                      run outputs (git-ignored)
```

Today: 213 English and 213 Arabic questions on Calc (about 13% "none"), and 357 per language on Paint, Calculator, Settings and Writer (6 of them on Writer's table grid, reported apart). Arabic questions run on English Windows for the Windows apps, and on both UIs for Calc and Writer.

Recorded lessons: 26 bench lessons in Calc, Writer, Paint, Calculator and Settings. `pointing/lessons/cases.toml` asks each one, in English and Arabic, on every captured screen of its app (right state, other UI language, follow-up after a point, wrong dialog or page, the other LibreOffice app, simulated stale lessons) and says what should be pointed at, or nothing: 305 cases, 88 English and 94 Arabic that should point. `uv run isensei-bench lessons` checks, with no models, the step the product proposes to the models and what the exact-match shortcut (off in the product) would point at; `--live --yes` runs the product path with both models (it prints the cost first, about 5 cents a case at most). Run it in two stages: `--stage risky --max-wrong 1` first (wrong dialog, stale, other UI language, follow-ups; stops at a second wrong point), then `--stage normal`. A live run stops before `--cap` dollars, saves every case to `results/<label>.jsonl` as soon as it is answered (header with commit and models; per case the lesson each model picked, each pointing round, the decision and its reason, and the score) with a report next to it that lists refusals. `uv run isensei-bench lessons --results a.jsonl b.jsonl` scores saved runs again against the current cases and reports them together, for example both stages in one table per language, with no models. `--after <results.jsonl>` goes on from saved runs without asking an answered case again and counts their cost, and `--app`, `--lang` and `--skip-screen` narrow a run. `--other-language` keeps only the cases where the app is in another language than the lesson. `--set languages` asks a set of its own instead: 16 lessons, 8 recorded in each app language with their pictures, used with the app in the other one (104 cases), and 12 cases with a menu open in the lesson's own language. Format and latest figures: [docs/lessons.md](../docs/lessons.md).

Company docs: `uv run isensei-bench docs` checks, with no models, which passages of the sample pages reach the models for 98 questions; `--live --yes` asks both models on captured screens, stops at a dollar cap (`--cap`, at most $5) and after 2 wrong points (`--max-wrong`), and saves every case with each model reply to `results/<label>.jsonl`; `--results` re-scores saved runs for free. Details: [docs/company-docs.md](../docs/company-docs.md#testing).

Step-by-step guide: `pointing/guide/tasks.toml` holds 66 tasks: 32 on websites in Chrome (25 on the made-up sites of `sample/guide-sites.html`, 7 on public ones) and 34 in Calc, Writer, Paint and Settings. Each step has its own screen, the one its control opens (`opened_by` in `pointing/states`), and every step is asked with the right steps before it, so one mistake is counted once; the last screen must be answered "done", or, where the task lists them in `end_also`, by pointing at a control that is as fair there. A guide that ends at a form with "You're there" must name one of the form's fields (`end_fields`). If that was decided only after answers had been seen (`end_reviewed`), the main score leaves it out and the report shows the second figure beside it. A wrong control and a "done" too early both count as wrong. `uv run isensei-bench guide` checks the tasks and lists the screens still to capture; `--live --yes` asks both models (it prints the cost first) and stops at `--cap` dollars or after `--max-wrong` wrong answers in one language; `--after <results.jsonl>` goes on from a saved part, `--picker-from <results.jsonl>` asks only the checker again and plays back the picker's saved first replies, `--fields-from <results.jsonl>` plays back every reply of the steps that reached a new field and asks only whether the guide is finished there, a question asked in several files counts once, with the last file's answer, and nothing passes until every question is asked; `--results` scores saved runs again for free. Runs from before `end_fields` accepted a pointer at the form on `clinic_phone_form`, `board_invite_form` and `wiki_password`; score them with 7f0bbd1.

`uv run isensei-bench run --guiding` asks ordinary questions as the first one of a guide, for goals an app can't do.

Arriving at a form: `pointing/guide/fields.toml` holds 120 goals, half in Arabic, each for a field a guide has reached. `uv run isensei-bench arrival --live --yes` asks both models only whether getting there was all the person wanted, and stops at the second false "you're there". It passes with at most 1 of those and at least 90% of the places recognised. `--after` goes on from saved runs without asking an answered question again, and `--results` scores saved runs again for free.

Latest result on the four new apps, with method and caveats: [pointing/CHANGES.md](pointing/CHANGES.md).

## Commands

```powershell
cd bench
uv sync
uv run isensei-bench status                 # counts, and which screens still need capturing
uv run isensei-bench validate -v            # check the files (CI runs this)
uv run isensei-bench capture calc main en   # Windows: file a live screen (see below)
uv run isensei-bench resolve --app calc     # which marks match each target on captured screens
uv run isensei-bench run --label opus+flash # score WP4 with the default models config
uv run isensei-bench run --pointer replay --from results/a.jsonl --label rule-x   # free, see below
uv run isensei-bench report results/a.jsonl results/b.jsonl   # compare runs
uv run isensei-bench export out/ --app calc # cases in WP4's own eval format
uv run pytest; uv run ruff check .; uv run ruff format --check .; uv run mypy
```

**Replaying a recorded run (no model calls, no cost).** `--pointer replay --from <results.jsonl>` plays each case's recorded picks (role, box, confidence per round) back through the current WP4 logic and scores the result like any run. Use it to check a change to the agreement rules before paying for a live run: replaying a run on the logic that made it reproduces it exactly. The recording keeps picks, not the models' words, so explanations are empty and risk comes only from words. A case where the new logic asks something the recording never asked (an extra round, or a different kind of round) is listed as needing a live call and counted as an error, never as a refusal.

**Asking only the quick checker.** `run --saved <results.jsonl>...` plays back the picker's first reply and the full checker's replies of saved runs, and asks only the checker's quick answer live. A saved answer counts only for the same screen and the same words; of several, the last one that fits. `--part unsaved` takes the cases without one and asks them live. The result can change only where the two models' first full answers differed, so `--part disagreed` asks just those; `--part agreed --sample 100 --seed 23` draws others by lot, to see how often the quick answer costs a second call. `--list` shows the cases and asks nothing.

**Prompt cache.** `run` asks one screen at a time: the first question on a screen runs alone and writes the screenshot and box list to the model's prompt cache, then the other questions on that screen read them from it (about a twentieth of the input price on Opus 5.5). Each record keeps `cache_read_tokens` and `cache_write_tokens` beside `input_tokens`, and per call in the trace; the report shows them per case. Cache entries last 5 minutes after the last use, so keep paid runs to one `run` per selection rather than one `--id` at a time.

`run` options: `--pointer wp4|baseline`, `--config <models.toml>`, `--roles`, and filters `--app --lang --ui --state --id --limit`. Results hold decisions, not scores: `report` scores them against the current catalogue, so fixing a target name never needs a paid re-run. Items whose targets are not found on their screen are listed as broken and not scored.

### Choosing the checker (bake-off)

Keys go in the OS keychain (`cd sidecar; uv run python -m isensei_sidecar keys set anthropic`, and `gemini`, `openai`, `hcompany`). Then:

```powershell
uv run isensei-bench run --config pointing/configs/bakeoff.toml --roles picker,checker,grounder --label flash
uv run isensei-bench run --config pointing/configs/bakeoff.toml --roles picker,checker_astra,grounder --label astra
uv run isensei-bench report results/flash.jsonl results/astra.jsonl
```

The comparison shows per language right / wrong / refused, pass or not, latency, tokens, and how many of the picker's wrong picks each checker caught and how many right ones it lost. `--pointer baseline --roles sonnet` scores one model alone.

## Capturing screens (Windows, public apps only)

`capture` runs WP2's `see_dump --image` (which refuses non-public apps and greys password fields), keeps the screenshot and candidate list, removes the window handle and process id, and files them under `pointing/screens/`. It then prints, for each target the screen's items use, the marks that match it or `MISSING` with near misses.

1. Set the app's UI language (LibreOffice: Tools > Options > Language Settings > Languages > User interface, then restart; Windows apps follow the Windows display language).
2. `uv run isensei-bench capture <app> <state> <ui> --app-version "LibreOffice 25.8.x"`: it prints the setup steps for that state. Set the screen up, press Enter, click into the app window within 6 seconds and keep still.
3. Fix every `MISSING` target in `pointing/targets/<app>.toml` from the real names it suggests (Arabic names were written before any Arabic capture). Never edit items to fit a wrong catalogue.
4. Open `image.png` and check it shows only the public app with the sample data. Then commit the screen folder.

Synthetic screens (`isensei-bench synth <dir>`, then `--screens <dir>`) are built from the catalogue to test the bench itself; they say nothing about a model.
