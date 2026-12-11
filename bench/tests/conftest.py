from __future__ import annotations

from pathlib import Path

import pytest

from isensei_bench.load import TestSet, load_testset
from isensei_bench.synthetic import write_screens


@pytest.fixture(scope="session")
def real() -> TestSet:
    """The committed test set, with whatever screens are captured so far."""
    return load_testset()


@pytest.fixture(scope="session")
def synth_dir(tmp_path_factory: pytest.TempPathFactory, real: TestSet) -> Path:
    d = tmp_path_factory.mktemp("synthetic")
    write_screens(real, d)
    return d


@pytest.fixture(scope="session")
def synth(synth_dir: Path) -> TestSet:
    """The committed items and targets on synthetic screens built from the catalogue."""
    return load_testset(screens_root=synth_dir)
