import pytest

from isensei_sidecar import __version__
from isensei_sidecar.__main__ import main


def test_version_flag(capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["--version"]) == 0
    assert capsys.readouterr().out.strip() == f"isensei-sidecar {__version__}"


def test_no_args_is_not_implemented_yet() -> None:
    assert main([]) == 2
