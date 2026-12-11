"""The brain: one interface to any model.

``Brain.ask_roles`` sends one question (text and images) to several roles at once,
each played by a model from any provider, as set in the models config. Deciding
what to do with the answers (agreement, confidence) belongs to the caller (WP4).
"""

from isensei_sidecar.brain.adapter import Brain, RoleOutcome
from isensei_sidecar.brain.config import ModelsConfig, ProviderConfig, RoleConfig, load_config
from isensei_sidecar.brain.types import (
    AdapterError,
    ChatRequest,
    ChatResult,
    ImagePart,
    Message,
    TextPart,
)

__all__ = [
    "AdapterError",
    "Brain",
    "ChatRequest",
    "ChatResult",
    "ImagePart",
    "Message",
    "ModelsConfig",
    "ProviderConfig",
    "RoleConfig",
    "RoleOutcome",
    "TextPart",
    "load_config",
]
