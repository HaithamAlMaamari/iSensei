# iSensei sidecar

Python process started by the Tauri app. Talks JSON-RPC over stdio. Managed with [uv](https://docs.astral.sh/uv/).

```powershell
cd sidecar
uv sync                 # create .venv from uv.lock
uv run pytest           # tests
uv run ruff check .     # lint
uv run ruff format .    # format
uv run mypy             # types
uv run python -m isensei_sidecar --version
```

Rules: no LiteLLM (backdoored PyPI releases in 2026); every dependency hash-pinned in `uv.lock`; API keys come from the OS keychain (Windows Credential Manager in v0.1) and never appear in files or logs.
