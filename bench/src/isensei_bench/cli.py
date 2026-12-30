"""Command line: ``uv run isensei-bench <command>`` (or ``python -m isensei_bench``)."""

from __future__ import annotations

import argparse
import asyncio
import datetime as dt
import json
import random
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any

from isensei_bench import report as report_mod
from isensei_bench.capture import CaptureError, capture, file_screen, resolve_report
from isensei_bench.export import export_wp4
from isensei_bench.load import DataError, TestSet, load_testset
from isensei_bench.pointers.base import POINTERS, make_pointer
from isensei_bench.run import (
    RESULTS_DIR,
    Selection,
    build_cases,
    header,
    read_results,
    run_cases,
    write_results,
)
from isensei_bench.validate import validate


def _ts(args: argparse.Namespace) -> TestSet:
    return load_testset(args.data, args.screens)


def _selection(args: argparse.Namespace) -> Selection:
    def split(v: str | None) -> tuple[str, ...]:
        return tuple(x for x in (v or "").split(",") if x)

    return Selection(
        apps=split(args.app),
        langs=split(args.lang),
        uis=split(args.ui),
        states=split(args.state),
        ids=split(args.id),
        limit=args.limit or 0,
    )


def cmd_status(args: argparse.Namespace) -> int:
    ts = _ts(args)
    print(f"test set: {ts.root}")
    print(
        f"targets: {len(ts.targets)}  states: {len(ts.states)}  items: {len(ts.items)}  "
        f"screens captured: {len(ts.screens)}"
    )
    by = Counter((i.app, i.lang, "none" if i.expects_none else "target") for i in ts.items)
    print("\nquestions per app and language (none = nothing on screen answers it):")
    for app in sorted(ts.apps):
        for lang in ("en", "ar"):
            t, n = by[(app, lang, "target")], by[(app, lang, "none")]
            if t + n:
                print(f"  {app:10} {lang}: {t + n:4} ({n} none, {100 * n / (t + n):.0f}%)")
    cases, pending = build_cases(ts)
    runs = Counter((c.item.app, c.item.lang) for c in cases)
    print(f"\ncases ready to run: {len(cases)}  waiting for a screen: {len(pending)}")
    for (app, lang), n in sorted(runs.items()):
        print(f"  {app:10} {lang}: {n}")
    need = sorted({(i.app, i.state, ui) for i, ui in pending})
    if need:
        print("\nscreens to capture:")
        for app, state, ui in need:
            st = ts.states.get((app, state))
            print(f"  {app}/{state}.{ui}  {st.title if st else ''}")
    return 0


def cmd_validate(args: argparse.Namespace) -> int:
    ts = _ts(args)
    f = validate(ts)
    for w in f.warnings if args.verbose else []:
        print(f"warning: {w}")
    for e in f.errors:
        print(f"error: {e}")
    print(
        f"{len(ts.items)} items, {len(ts.targets)} targets, {len(ts.screens)} screens: "
        f"{len(f.errors)} errors, {len(f.warnings)} warnings"
        + ("" if args.verbose or not f.warnings else " (--verbose to list)")
    )
    return 0 if f.ok else 1


def cmd_resolve(args: argparse.Namespace) -> int:
    ts = _ts(args)
    sel = _selection(args)
    found = False
    for s in ts.screens.values():
        if (
            (sel.apps and s.app not in sel.apps)
            or (sel.states and s.state not in sel.states)
            or (sel.uis and s.ui not in sel.uis)
        ):
            continue
        found = True
        print("\n".join(resolve_report(ts, s)))
    if not found:
        print("no captured screens match")
    return 0


def cmd_capture(args: argparse.Namespace) -> int:
    ts = _ts(args)
    st = ts.states.get((args.capture_app, args.capture_state))
    if st is None:
        print(
            f"unknown state {args.capture_app}/{args.capture_state}; see `status`", file=sys.stderr
        )
        return 2
    dest_root = args.screens or ts.root / "screens"
    try:
        if args.dump:
            dest = file_screen(
                ts,
                st.app,
                st.id,
                args.capture_ui,
                args.dump,
                args.svg,
                dest_root,
                args.note,
                args.app_version,
                args.redact,
                args.redact_mark,
            )
        else:
            print(f"Set up: {st.title} (UI language: {args.capture_ui})")
            for i, step in enumerate(st.setup, 1):
                print(f"  {i}. {step}")
            if not args.no_wait:
                input("Press Enter, then click into the app window within the delay; keep still. ")
            dest = capture(
                ts,
                st.app,
                st.id,
                args.capture_ui,
                args.delay,
                dest_root,
                args.note,
                args.app_version,
                args.redact,
                args.redact_mark,
            )
    except (CaptureError, OSError) as exc:
        print(f"capture failed: {exc}", file=sys.stderr)
        return 1
    print(f"filed {dest}")
    ts = load_testset(args.data, args.screens)
    screen = ts.screens.get((st.app, st.id, args.capture_ui))
    if screen is not None:
        print("\n".join(resolve_report(ts, screen)))
    print(
        "Open image.png and check it shows only the public app with sample data before committing."
    )
    return 0


def _slug(s: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", s).strip("-") or "run"


# The most one case is expected to cost: a new, busy screen with a second round.
CASE_DOLLARS = 0.08


def cmd_run(args: argparse.Namespace) -> int:
    ts = _ts(args)
    sel = _selection(args)
    cases, pending = build_cases(ts, sel)
    if not cases:
        print(f"nothing to run ({len(pending)} cases are waiting for captured screens)")
        return 1
    roles = [r for r in (args.roles or "").split(",") if r]
    replay = None
    if args.pointer == "replay":
        from isensei_bench.pointers.replay import ReplayPointer

        if args.replay_from is None:
            print("--pointer replay needs --from <results.jsonl>", file=sys.stderr)
            return 2
        replay = ReplayPointer(args.replay_from)
        cases = [c for c in cases if c.id in replay.case_ids()]
        pointer: Any = replay
    else:
        try:
            pointer = make_pointer(args.pointer, ts, args.config, roles)
        except (RuntimeError, ValueError) as exc:
            print(f"cannot start pointer: {exc}", file=sys.stderr)
            return 2
    if args.guiding:
        if args.pointer != "wp4" or args.saved:
            print("--guiding works with --pointer wp4 only, without --saved", file=sys.stderr)
            return 2
        pointer.guiding = True
    if args.saved:
        from isensei_bench.pointers.saved import SavedRuns

        if args.pointer != "wp4":
            print("--saved works with --pointer wp4 only", file=sys.stderr)
            return 2
        pointer.saved = saved = SavedRuns(args.saved)
        known = [c for c in cases if saved.decision(c)]
        print(f"{len(known)} of {len(cases)} cases have a saved answer that still fits")
        if args.part == "unsaved":
            cases = [c for c in cases if c not in known]
        else:
            cases = known
        if args.part in ("disagreed", "agreed"):
            cases = [c for c in cases if saved.disagreed(c) == (args.part == "disagreed")]
    if args.case:
        wanted = args.case.split(",")
        cases = [c for c in cases if c.id in wanted]
        if missing := sorted(set(wanted) - {c.id for c in cases}):
            print("not among these cases: " + ", ".join(missing), file=sys.stderr)
            return 2
    if args.sample:
        drawn = random.Random(args.seed).sample(cases, min(args.sample, len(cases)))  # noqa: S311
        cases = [c for c in cases if c in drawn]
    if args.list:
        print("\n".join(c.id for c in cases))
        print(f"{len(cases)} cases, nothing asked")
        return 0
    label = args.label or f"{args.pointer}-{dt.datetime.now():%Y%m%d-%H%M}"
    out = args.out or RESULTS_DIR / f"{_slug(label)}.jsonl"
    print(f"running {len(cases)} cases with {args.pointer} ({len(pending)} waiting for screens)")

    def progress(done: int, total: int, rec: dict[str, object]) -> None:
        if done % 10 == 0 or done == total:
            print(f"  {done}/{total}", flush=True)

    head = header(pointer, label, sel)
    stop = None
    if args.cap is not None:
        if not hasattr(pointer, "spent"):
            print("--cap works with --pointer wp4 only", file=sys.stderr)
            return 2
        # Cases already under way finish, so leave room for them.
        room = CASE_DOLLARS * args.concurrency
        head["cap"] = args.cap

        def stop() -> bool:
            return bool(pointer.spent >= args.cap - room)

    write_results(out, head, [])
    with out.open("a", encoding="utf-8", newline="\n") as f:

        def sink(rec: dict[str, object]) -> None:
            f.write(json.dumps(rec, ensure_ascii=False) + "\n")
            f.flush()

        records = asyncio.run(run_cases(ts, pointer, cases, args.concurrency, progress, stop, sink))
    if hasattr(pointer, "spent"):
        head["dollars"] = round(pointer.spent, 4)
        print(f"cost ${pointer.spent:.2f}")
    if len(records) < len(cases):
        print(f"stopped at the ${args.cap:.2f} cap: {len(cases) - len(records)} cases not asked")
    write_results(out, head, records)
    md = report_mod.single(ts, head, records)
    out.with_suffix(".md").write_text(md + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out}\nwrote {out.with_suffix('.md')}")
    if replay is not None and replay.unreplayable:
        print(
            f"  {len(replay.unreplayable)} cases need a live call (the new logic asked "
            "something the recording never asked); they show as errors:"
        )
        for cid in replay.unreplayable:
            print(f"    {cid}")
    pt = report_mod.pass_tallies(ts, records)
    pct = report_mod.pct
    for lang, t in sorted(pt.items()):
        print(
            f"  {lang}: right {pct(t.rate('right'))}, wrong {pct(t.rate('wrong'))}, "
            f"refused {pct(t.rate('refused'))} over {t.n} -> {'pass' if t.passes() else 'fail'}"
        )
    return 0


def cmd_lessons(args: argparse.Namespace) -> int:
    from isensei_bench import lessons as lb

    ts = _ts(args)
    root = lb.SETS[args.set]
    lessons = lb.load_lessons(root)
    cases = cases_all = lb.load_cases(root / "cases.toml")
    title = "Product path: recorded lessons with both models (shortcut off)"
    if args.results:
        # Saved live runs, scored again and reported together (both stages in one table).
        heads, saved = [], []
        for path in args.results:
            head, got = lb.read_results(path, cases)
            heads.append(head)
            saved.append(got)
        md = "\n\n".join([lb.report(title, lb.merged(saved)), "Runs:", lb.runs_line(heads)])
        print(md)
        if args.out:
            args.out.write_text(md + "\n", encoding="utf-8", newline="\n")
            print(f"wrote {args.out}")
        return 0
    if args.stage:
        cases = [c for c in cases if c.kind in lb.STAGES[args.stage]]
    if args.kind:
        cases = [c for c in cases if c.kind in args.kind.split(",")]
    if args.app:
        cases = [c for c in cases if c.screen.split("/")[0] in args.app.split(",")]
    if args.lang:
        cases = [c for c in cases if c.lang == args.lang]
    if args.other_language:
        cases = [c for c in cases if lb.other_language(lessons[c.lesson], c)]
    if args.skip_screen:
        cases = [c for c in cases if c.screen not in args.skip_screen.split(",")]
    spent_before = 0.0
    if args.after:
        earlier = [lb.read_results(path, cases_all)[1] for path in args.after]
        spent_before = sum(o.dollars for got in earlier for o in got)
        done = {o.case.id for o in lb.merged(earlier) if not o.missing}
        cases = [c for c in cases if c.id not in done]
    if args.limit:
        cases = cases[: args.limit]
    n, cost = lb.live_cost(ts, lessons, cases)
    if not args.live:
        outcomes = [lb.local_outcome(ts, lessons, c) for c in cases]
        print(lb.proposals(ts, lessons, cases))
        print()
        print(
            lb.report(
                "Exact-match shortcut (lesson_exact on; off in the product), no models", outcomes
            )
        )
        print()
        print(
            f"The product path needs the live run: {n} of {len(cases)} cases reach the "
            f"models, about ${cost:.2f} at most (--live --yes)."
        )
        return 0
    cases = [c for c in cases if lb.reaches_lesson(lessons[c.lesson], lb.screen_of(ts, c))]
    print(
        f"live run: {n} cases, about ${cost:.2f} at most; ${spent_before:.2f} spent before, "
        f"stops before ${args.cap:.2f} in all"
    )
    if not args.yes:
        print("add --yes to spend it")
        return 2
    from isensei_sidecar.brain import Brain, load_config
    from isensei_sidecar.keys import KeyringStore

    brain = Brain(load_config(args.config), KeyringStore())
    label = args.label or f"lessons-{args.stage or 'all'}-{dt.datetime.now():%Y%m%d-%H%M}"
    out = args.out or RESULTS_DIR / f"{_slug(label)}.jsonl"
    names = ("set", "other_language", "stage", "kind", "app", "lang", "skip_screen", "limit")
    selection = {k: getattr(args, k) for k in names}
    head = lb.header(label, lb.describe_brain(brain), selection, args.cap)

    def progress(done: int, total: int, spent: float) -> None:
        if done % 10 == 0 or done == total:
            print(f"  {done}/{total}, ${spent_before + spent:.2f}", flush=True)

    results = lb.ResultsFile(out, head)
    run = lb.run_live(
        brain,
        ts,
        lessons,
        cases,
        progress,
        max_wrong=args.max_wrong,
        cap=args.cap - spent_before,
        sink=results.case,
    )
    results.close(run)
    if run.stopped:
        print(f"stopped after {len(run.outcomes)} of {len(cases)} cases: {run.stopped}")
    md = "\n\n".join([lb.report(title, run.outcomes), "Runs:", lb.runs_line([head])])
    out.with_suffix(".md").write_text(md + "\n", encoding="utf-8", newline="\n")
    print(md)
    print(f"wrote {out}\nwrote {out.with_suffix('.md')}")
    return 0


def cmd_docs(args: argparse.Namespace) -> int:
    from isensei_bench import docs as db

    docs = db.bench_docs()
    cases = db.load_cases()
    problems = db.check_expectations(cases, docs)
    if problems:
        print("\n".join(problems))
        return 1
    if args.results or args.live:
        ts = _ts(args)
        points = db.load_points()
        problems = db.check_points(ts, points, cases)
        if problems:
            print("\n".join(problems))
            return 1
    if args.results:
        heads, runs = [], []
        for path in args.results:
            head, got = db.read_results(path, ts, points, cases)
            heads.append(head)
            runs.append(got)
        merged = db.LiveRun(
            [o for r in runs for o in r.outcomes],
            sum(r.spent for r in runs),
            "; ".join(r.stopped for r in runs if r.stopped),
        )
        md = db.live_report(merged, heads)
        print(md)
        if args.out:
            args.out.write_text(md + "\n", encoding="utf-8", newline="\n")
            print(f"wrote {args.out}")
        return 0
    if not args.live:
        only_q = [db.run_case(docs, c, with_words=False) for c in cases]
        with_w = [db.run_case(docs, c) for c in cases]
        md = db.report(only_q, with_w)
        print(
            "Docs search (no models): does the passage that answers the question reach the models?"
        )
        print()
        print(md)
        if args.out:
            args.out.write_text(md + "\n", encoding="utf-8", newline="\n")
        return 0
    if args.kind:
        cases = [c for c in cases if c.kind in args.kind.split(",")]
    if args.lang:
        cases = [c for c in cases if c.lang == args.lang]
    if args.limit:
        cases = cases[: args.limit]
    cap = min(args.cap, db.CAP_DOLLARS)
    print(
        f"live run: {len(cases)} cases, about ${db.live_cost(cases):.2f} at most before any "
        f"has run; stops at ${cap:.2f} or after {args.max_wrong} wrong answers"
    )
    if not args.yes:
        print("add --yes to spend it")
        return 2
    from isensei_sidecar.brain import Brain, load_config
    from isensei_sidecar.keys import KeyringStore

    brain = Brain(load_config(args.config), KeyringStore())
    label = args.label or f"docs-{dt.datetime.now():%Y%m%d-%H%M}"
    out = args.out or RESULTS_DIR / f"{_slug(label)}.jsonl"
    selection = {"kind": args.kind, "lang": args.lang, "limit": args.limit}
    head = db.header(label, db.describe_brain(brain), selection, cap, args.max_wrong)

    def progress(done: int, total: int, spent: float) -> None:
        if done % 10 == 0 or done == total:
            print(f"  {done}/{total}, ${spent:.2f}", flush=True)

    results = db.ResultsFile(out, head)
    try:
        run = db.run_live(
            brain, ts, points, cases, cap, args.max_wrong, progress, docs, sink=results.case
        )
    except BaseException:
        print(f"stopped by an error; the cases so far are in {out}")
        raise
    results.close(run)
    md = db.live_report(run, [head])
    out.with_suffix(".md").write_text(md + "\n", encoding="utf-8", newline="\n")
    print(md)
    print(f"wrote {out}\nwrote {out.with_suffix('.md')}")
    return 0


def cmd_guide(args: argparse.Namespace) -> int:
    from isensei_bench import guide as gb

    ts = _ts(args)
    every = gb.load_tasks()
    problems = gb.check(ts, every)
    if problems:
        print("\n".join(problems))
        return 1
    if args.results:
        heads, outcomes = [], []
        for path in args.results:
            head, got = gb.read_results(path, ts, every)
            heads.append(head)
            outcomes += got
        outcomes = gb.latest(outcomes)
        md = gb.report(outcomes, heads, gb.cases_of(ts, every))
        print(md)
        if args.out:
            args.out.write_text(md + "\n", encoding="utf-8", newline="\n")
        return 0
    apps, ids = (args.app or "").split(","), (args.id or "").split(",")
    tasks = [t for t in every if (not args.app or t.app in apps) and (not args.id or t.id in ids)]
    cases = gb.cases_of(ts, tasks, (args.lang,) if args.lang else ("en", "ar"))
    if args.case:
        cases = [c for c in cases if c.id in args.case.split(",")]
    earlier: list[gb.Outcome] = []
    heads_before = []
    for path in args.after or ():
        before, got = gb.read_results(path, ts, every)
        heads_before.append(before)
        earlier += got
    earlier = gb.latest(earlier)
    asked = {o.case.id for o in earlier if o.verdict != "error"}
    cases = [c for c in cases if c.id not in asked]
    saved: dict[str, dict[str, object]] = {}
    if args.picker_from:
        before, got = gb.read_results(args.picker_from, ts, every)
        heads_before.append(before)
        # A first step is asked like an ordinary question, so its saved answer stands.
        earlier += [o for o in got if o.case.at == 0]
        saved = {o.case.id: o.decision for o in got if o.case.at > 0 and o.verdict != "error"}
        cases = [c for c in cases if c.id in saved]
    if args.fields_from:
        got = []
        for path in args.fields_from:
            before, answers = gb.read_results(path, ts, every)
            heads_before.append(before)
            got += answers
        got = [o for o in gb.latest(got) if gb.at_new_field(ts, o.case, o.decision)]
        saved = {o.case.id: o.decision for o in got}
        cases = [c for c in cases if c.id in saved]
    waiting = gb.missing(ts, tasks)
    print(f"{len(tasks)} tasks, {len({c.run_id for c in cases})} guides ready to ask")
    if waiting:
        print("screens still to capture:\n" + "\n".join(f"  {s}" for s in waiting))
    cost = len(cases) * gb.FIRST_CENTS / 100
    print(
        f"live run: {len(cases)} questions, about ${cost:.2f} at most; stops at "
        f"${args.cap:.2f} or after {args.max_wrong} wrong answers in one language"
    )
    if not (args.live and args.yes):
        print("add --live --yes to spend it")
        return 2 if args.live else 0
    from isensei_sidecar.brain import Brain, load_config
    from isensei_sidecar.keys import KeyringStore

    from isensei_bench.lessons import describe_brain

    brain = Brain(load_config(args.config), KeyringStore())
    replay = gb.SavedRounds if args.fields_from else gb.SavedPicker
    asker = replay(brain, saved) if saved else brain
    label = args.label or f"guide-{dt.datetime.now():%Y%m%d-%H%M}"
    out = args.out or RESULTS_DIR / f"{_slug(label)}.jsonl"
    out.parent.mkdir(parents=True, exist_ok=True)
    head = gb.header(label, describe_brain(brain), args.cap, args.max_wrong)
    with out.open("w", encoding="utf-8", newline="\n") as f:

        def save(obj: dict[str, object]) -> None:
            f.write(json.dumps(obj, ensure_ascii=False) + "\n")
            f.flush()  # a paid answer is never lost

        save(head)
        run = gb.run_live(
            asker, ts, cases, args.cap, args.max_wrong, sink=lambda o: save(o.to_json())
        )
    new = {o.case.id for o in run.outcomes}
    everything = [o for o in earlier if o.case.id not in new] + run.outcomes
    md = gb.report(everything, [*heads_before, head], gb.cases_of(ts, every), run.stopped)
    out.with_suffix(".md").write_text(md + "\n", encoding="utf-8", newline="\n")
    print(md)
    print(f"wrote {out}\nwrote {out.with_suffix('.md')}")
    return 0


def cmd_arrival(args: argparse.Namespace) -> int:
    from isensei_bench import arrival as ab
    from isensei_bench.guide import header

    cases = ab.load_cases(_ts(args))
    if args.results:
        outcomes: list[ab.Outcome] = []
        for path in args.results:
            head, got = ab.read_results(path, cases)
            outcomes += got
        answers = ab.answered(outcomes)
        print(ab.report(answers, head, len(cases)))
        return 0
    earlier: list[ab.Outcome] = []
    for path in args.after or ():
        earlier += ab.read_results(path, cases)[1]
    earlier = ab.answered(earlier)
    asked = {o.case.id for o in earlier}
    left = [c for c in cases if c.id not in asked]
    waiting = sum(not c.want for c in cases)
    print(f"{len(cases)} questions, {waiting} without an answer to score against")
    print(
        f"live run: {len(left)} questions, at most about ${len(left) * ab.FIRST_CENTS / 100:.2f}; "
        f"stops at ${args.cap:.2f}"
    )
    if not (args.live and args.yes) or waiting:
        print("add --live --yes to spend it, once every question has its answer")
        return 2 if args.live else 0
    from isensei_sidecar.brain import Brain, load_config
    from isensei_sidecar.keys import KeyringStore

    from isensei_bench.lessons import describe_brain

    brain = Brain(load_config(args.config), KeyringStore())
    label = args.label or f"arrival-{dt.datetime.now():%Y%m%d-%H%M}"
    out = args.out or RESULTS_DIR / f"{_slug(label)}.jsonl"
    out.parent.mkdir(parents=True, exist_ok=True)
    head = header(label, describe_brain(brain), args.cap, ab.MAX_FALSE + 1) | {"schema": ab.SCHEMA}
    with out.open("w", encoding="utf-8", newline="\n") as f:

        def save(obj: dict[str, object]) -> None:
            f.write(json.dumps(obj, ensure_ascii=False) + "\n")
            f.flush()  # a paid answer is never lost

        save(head)
        run = ab.run_live(brain, left, args.cap, sink=lambda o: save(o.to_json()), earlier=earlier)
    md = ab.report([*earlier, *run.outcomes], head, len(cases), run.stopped)
    out.with_suffix(".md").write_text(md + "\n", encoding="utf-8", newline="\n")
    print(md)
    print(f"wrote {out}\nwrote {out.with_suffix('.md')}")
    return 0


def cmd_report(args: argparse.Namespace) -> int:
    ts = _ts(args)
    runs = [read_results(p) for p in args.results]
    text = report_mod.single(ts, *runs[0]) if len(runs) == 1 else report_mod.compare(ts, runs)
    if args.out:
        args.out.write_text(text + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {args.out}")
    else:
        print(text)
    return 0


def cmd_export(args: argparse.Namespace) -> int:
    ts = _ts(args)
    cases, _ = build_cases(ts, _selection(args))
    n = export_wp4(ts, cases, args.export_dir)
    print(f"wrote {n} cases to {args.export_dir}")
    return 0


def cmd_synth(args: argparse.Namespace) -> int:
    from isensei_bench.synthetic import write_screens

    n = write_screens(_ts(args), args.synth_dir)
    print(
        f"wrote {n} synthetic screens to {args.synth_dir}; use them with --screens {args.synth_dir}"
    )
    return 0


def _add_selection(p: argparse.ArgumentParser) -> None:
    p.add_argument("--app", help="comma-separated app ids (calc, notepad, paint, settings)")
    p.add_argument("--lang", help="question language: en, ar")
    p.add_argument("--ui", help="UI language of the screen: en, ar")
    p.add_argument("--state", help="comma-separated screen states")
    p.add_argument("--id", help="comma-separated item ids")
    p.add_argument("--limit", type=int, help="run at most this many cases")


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="isensei-bench", description="iSensei pointing test bench")
    p.add_argument(
        "--data", type=Path, default=None, help="test set folder (default bench/pointing)"
    )
    p.add_argument("--screens", type=Path, default=None, help="captured screens folder override")
    sub = p.add_subparsers(dest="cmd", required=True)

    sub.add_parser("status", help="counts, and which screens still need capturing").set_defaults(
        func=cmd_status
    )

    v = sub.add_parser("validate", help="check the test set files (CI)")
    v.add_argument("--verbose", "-v", action="store_true")
    v.set_defaults(func=cmd_validate)

    r = sub.add_parser("resolve", help="show which marks match each target on captured screens")
    _add_selection(r)
    r.set_defaults(func=cmd_resolve)

    c = sub.add_parser("capture", help="file a live window as a screen (Windows, public apps only)")
    c.add_argument("capture_app")
    c.add_argument("capture_state")
    c.add_argument("capture_ui", choices=["en", "ar"])
    c.add_argument("--delay", type=int, default=6, help="seconds to click into the app")
    c.add_argument("--note", default="")
    c.add_argument("--app-version", default="", help="e.g. 'LibreOffice 25.8.3'")
    c.add_argument("--dump", type=Path, help="file an existing see_dump JSON instead of capturing")
    c.add_argument("--svg", type=Path, help="the see_dump SVG that goes with --dump")
    c.add_argument(
        "--redact",
        action="append",
        default=[],
        metavar="TEXT",
        help="hide any control or OCR text containing TEXT (repeat; emails are always hidden)",
    )
    c.add_argument(
        "--redact-mark",
        action="append",
        type=int,
        default=[],
        metavar="ID",
        help="also hide this mark (repeat), e.g. an account picture",
    )
    c.add_argument("--no-wait", action="store_true", help="start the delay without asking")
    c.set_defaults(func=cmd_capture)

    run = sub.add_parser("run", help="ask a pointer every case and write results + report")
    run.add_argument("--pointer", default="wp4", choices=sorted([*POINTERS, "replay"]))
    run.add_argument(
        "--from",
        dest="replay_from",
        type=Path,
        help="replay: a recorded results file to play back through the current WP4 logic",
    )
    run.add_argument(
        "--saved",
        type=Path,
        nargs="+",
        metavar="RESULTS",
        help="wp4: play back what these runs hold and ask only the quick checker live "
        "(the last one that fits the screen and the question counts)",
    )
    run.add_argument(
        "--part",
        choices=["disagreed", "agreed", "unsaved"],
        help="with --saved: only cases where the two models' first full answers differed, or "
        "not, or cases without a saved answer (asked live); default: all with one",
    )
    run.add_argument("--case", metavar="IDS", help="only these cases, e.g. calc.main.en.001@ar")
    run.add_argument(
        "--guiding",
        action="store_true",
        help="wp4: ask each question as the first one of a step-by-step guide",
    )
    run.add_argument("--sample", type=int, help="draw this many of the cases by lot")
    run.add_argument("--seed", type=int, default=1, help="for --sample: the same seed, same draw")
    run.add_argument("--list", action="store_true", help="only list the cases, ask nothing")
    run.add_argument("--config", type=Path, help="models config TOML (see bench/pointing/configs)")
    run.add_argument(
        "--roles",
        help="baseline: roles that must agree (picker,checker); "
        "wp4: picker,checker,grounder role names, - for off",
    )
    run.add_argument("--label", help="name of this run in reports")
    run.add_argument("--out", type=Path, help="results file (.jsonl)")
    run.add_argument("--concurrency", type=int, default=4)
    run.add_argument(
        "--cap", type=float, help="wp4: ask no more cases once this many dollars are nearly spent"
    )
    _add_selection(run)
    run.set_defaults(func=cmd_run)

    les = sub.add_parser(
        "lessons", help="ask recorded lessons on every captured screen and count wrong points"
    )
    les.add_argument("--live", action="store_true", help="use both models (costs money)")
    les.add_argument("--yes", action="store_true", help="confirm the live cost")
    les.add_argument(
        "--stage",
        choices=["risky", "normal"],
        help="risky: wrong state, stale, other UI language, follow-ups; normal: right state",
    )
    les.add_argument(
        "--set",
        choices=["main", "languages"],
        default="main",
        help="languages: lessons recorded with the app in one language, used in the other",
    )
    les.add_argument(
        "--other-language",
        action="store_true",
        help="only cases where the app is in another language than the lesson",
    )
    les.add_argument("--kind", help="only these case kinds, comma separated")
    les.add_argument(
        "--max-wrong", type=int, default=None, help="live: stop once more points are wrong"
    )
    les.add_argument("--app", help="only these apps, comma separated")
    les.add_argument("--lang", choices=["en", "ar"], help="only questions in this language")
    les.add_argument(
        "--skip-screen", help="leave out these screens, comma separated, e.g. calc/delete_sheet.ar"
    )
    les.add_argument(
        "--cap", type=float, default=12.0, help="live: stop before spending more, --after included"
    )
    les.add_argument(
        "--after",
        type=Path,
        nargs="+",
        metavar="JSONL",
        help="live: go on from saved runs; answered cases aren't asked again",
    )
    les.add_argument("--limit", type=int, default=0)
    les.add_argument("--config", type=Path, help="models config (live)")
    les.add_argument("--label", help="live: run name (default lessons-<stage>-<time>)")
    les.add_argument(
        "--out",
        type=Path,
        help="live: results file (default results/<label>.jsonl, report next to it); "
        "--results: write the report here",
    )
    les.add_argument(
        "--results",
        type=Path,
        nargs="+",
        metavar="JSONL",
        help="score saved live runs again and report them together; no models",
    )
    les.set_defaults(func=cmd_lessons)

    dcs = sub.add_parser(
        "docs", help="check that company docs search sends the right passage, and (live) points"
    )
    dcs.add_argument("--live", action="store_true", help="use both models (costs money)")
    dcs.add_argument("--yes", action="store_true", help="confirm the live cost")
    dcs.add_argument(
        "--cap", type=float, default=5.0, help="live: stop before spending more dollars (max 5)"
    )
    dcs.add_argument(
        "--max-wrong",
        type=int,
        default=2,
        help="live: stop once this many answers are wrong (points, or steps in words)",
    )
    dcs.add_argument("--kind", help="live: only these case kinds, comma separated")
    dcs.add_argument("--lang", choices=["en", "ar"], help="live: only this language")
    dcs.add_argument("--limit", type=int, default=0)
    dcs.add_argument("--config", type=Path, help="models config (live)")
    dcs.add_argument("--label", help="live: run name (default docs-<time>)")
    dcs.add_argument(
        "--out",
        type=Path,
        help="free: write the report here; live: results file (default "
        "results/<label>.jsonl, report next to it); --results: write the report here",
    )
    dcs.add_argument(
        "--results",
        type=Path,
        nargs="+",
        metavar="JSONL",
        help="score saved live runs again and report them together; no models",
    )
    dcs.set_defaults(func=cmd_docs)

    gui = sub.add_parser("guide", help="step-by-step tasks on captured screens, and (live) answers")
    gui.add_argument("--live", action="store_true", help="use both models (costs money)")
    gui.add_argument("--yes", action="store_true", help="confirm the live cost")
    gui.add_argument("--cap", type=float, default=20.0, help="live: stop before spending more")
    gui.add_argument(
        "--max-wrong", type=int, default=5, help="live: stop at this many wrong in one language"
    )
    gui.add_argument(
        "--after", type=Path, nargs="+", metavar="JSONL", help="live: go on after these saved runs"
    )
    gui.add_argument("--case", metavar="IDS", help="only these questions, by comma-separated id")
    gui.add_argument(
        "--picker-from",
        type=Path,
        metavar="JSONL",
        help="live: ask the checker again, with the picker's first replies of this saved run",
    )
    gui.add_argument(
        "--fields-from",
        type=Path,
        nargs="+",
        metavar="JSONL",
        help="live: for steps of these saved runs that pointed at a field not typed in yet, "
        "play the replies back and ask only whether the guide is finished there",
    )
    gui.add_argument("--app", help="comma-separated app ids")
    gui.add_argument("--id", help="comma-separated task ids")
    gui.add_argument("--lang", choices=["en", "ar"], help="only questions in this language")
    gui.add_argument("--config", type=Path, help="models config (live)")
    gui.add_argument("--label", help="live: run name (default guide-<time>)")
    gui.add_argument("--out", type=Path, help="live: results file; --results: report file")
    gui.add_argument(
        "--results", type=Path, nargs="+", metavar="JSONL", help="score saved runs again, free"
    )
    gui.set_defaults(func=cmd_guide)

    arr = sub.add_parser("arrival", help="does a guide know when getting there was all, (live)")
    arr.add_argument("--live", action="store_true", help="use both models (costs money)")
    arr.add_argument("--yes", action="store_true", help="confirm the live cost")
    arr.add_argument("--cap", type=float, default=1.80, help="live: stop before spending more")
    arr.add_argument(
        "--after", type=Path, nargs="+", metavar="JSONL", help="live: go on after these saved runs"
    )
    arr.add_argument("--config", type=Path, help="models config (live)")
    arr.add_argument("--label", help="live: run name (default arrival-<time>)")
    arr.add_argument("--out", type=Path, help="live: results file")
    arr.add_argument(
        "--results", type=Path, nargs="+", metavar="JSONL", help="score saved runs again, free"
    )
    arr.set_defaults(func=cmd_arrival)

    rep = sub.add_parser("report", help="report one results file, or compare several")
    rep.add_argument("results", type=Path, nargs="+")
    rep.add_argument("--out", type=Path)
    rep.set_defaults(func=cmd_report)

    e = sub.add_parser("export", help="write cases in WP4's eval format")
    e.add_argument("export_dir", type=Path)
    _add_selection(e)
    e.set_defaults(func=cmd_export)
    sy = sub.add_parser(
        "synth", help="write synthetic screens from the catalogue (tests the bench only)"
    )
    sy.add_argument("synth_dir", type=Path)
    sy.set_defaults(func=cmd_synth)
    return p


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):  # Arabic names on a Windows console
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    args = parser().parse_args(argv)
    try:
        return int(args.func(args))
    except DataError as exc:
        print(f"test set error: {exc}", file=sys.stderr)
        return 1
