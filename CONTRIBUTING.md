# Contributing to iSensei

Thanks for helping. Read these rules before opening a pull request.

1. **Teach, never automate.** Product code must not send clicks, keystrokes or input of any kind. Automation lives only in `bench/`.
2. **Arabic and English** are first-class. UI changes must work right-to-left. Use CSS logical properties.
3. **Lessons store what a target is** (name, type, nearby text, small image), never screen coordinates.
4. **Locator order:** UI Automation, then on-screen text, then vision. If unsure, say so and do not point.
5. **Privacy:** capture one app window, mask sensitive fields, flag risky steps (delete, send, pay). Never commit screenshots of real work, API keys or personal data, and never log or persist API keys or screenshots. Demo and test on public apps only.
6. **Borrowed code:** permissive licences only, credited in `THIRD_PARTY_NOTICES.md` with the original copyright line kept.
7. **Dependencies:** keep them few and locked (`package-lock.json`, `Cargo.lock`, `uv.lock`). No LiteLLM.

## Workflow

- Branch from `main`, one work package or fix per pull request.
- Stay inside the folders your work package owns (ownership table in `docs/architecture.md`). In shared files, add lines; don't reorganise.
- Run the checks in the README before pushing. CI runs them on `windows-latest`.
- Write plainly and briefly in code comments, docs and UI strings.

By contributing you agree your contribution is licensed under Apache-2.0.
