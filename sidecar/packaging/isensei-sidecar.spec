# PyInstaller spec for the packaged sidecar: a one-folder build.
#
#   uv sync --locked --group build
#   uv run pyinstaller packaging/isensei-sidecar.spec --noconfirm --clean
#
# Output: dist/isensei-sidecar/isensei-sidecar(.exe) plus its runtime folder
# dist/isensei-sidecar/sidecar-runtime/. The exe finds that folder next to itself,
# so the installer puts both in the app's install folder (see docs/packaging.md).
# One-folder, not one-file: it starts faster and never unpacks into %TEMP%.

from PyInstaller.utils.hooks import collect_data_files, collect_submodules

hidden = collect_submodules("isensei_sidecar") + collect_submodules("keyring.backends")

a = Analysis(
    ["entry.py"],
    pathex=["../src"],
    datas=collect_data_files("isensei_sidecar"),
    hiddenimports=hidden,
    excludes=["tkinter", "pytest", "mypy", "ruff"],
    noarchive=False,
)
pyz = PYZ(a.pure)
exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="isensei-sidecar",
    # A console program: the app talks to it over stdin/stdout and starts it
    # with CREATE_NO_WINDOW, so no console window ever shows.
    console=True,
    upx=False,
    contents_directory="sidecar-runtime",
)
coll = COLLECT(exe, a.binaries, a.datas, strip=False, upx=False, name="isensei-sidecar")
