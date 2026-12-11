"""Entry point for the packaged sidecar (PyInstaller). Same as ``python -m isensei_sidecar``."""

from isensei_sidecar.__main__ import main

if __name__ == "__main__":
    raise SystemExit(main())
