"""Pointing ("pick a mark"): given a question and the numbered boxes of one app
window, decide which box to point at, or none, and what to say.

See :mod:`isensei_sidecar.point.decide` for the agreement rule.
"""

from isensei_sidecar.point.decide import Asker, SizeAhead, decide
from isensei_sidecar.point.step_ahead import StepAhead
from isensei_sidecar.point.types import (
    Candidate,
    Decision,
    PointRequest,
    PointSettings,
    RequestError,
    Snapshot,
)

__all__ = [
    "Asker",
    "Candidate",
    "Decision",
    "PointRequest",
    "PointSettings",
    "RequestError",
    "SizeAhead",
    "Snapshot",
    "StepAhead",
    "decide",
]
