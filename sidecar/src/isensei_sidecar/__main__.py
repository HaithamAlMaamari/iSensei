"""Entry point: ``python -m isensei_sidecar``. The JSON-RPC loop arrives in WP3."""

import sys

from isensei_sidecar import __version__


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if args == ["--version"]:
        print(f"isensei-sidecar {__version__}")
        return 0
    print("isensei-sidecar: not implemented yet (WP3)", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
