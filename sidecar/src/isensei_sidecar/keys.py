"""API keys in the OS keychain: Windows Credential Manager in v0.1.

Keys never touch files or logs. Uses the ``keyring`` library, which also maps to
macOS Keychain and Linux Secret Service, so later platforms need no new code.
"""

from __future__ import annotations

import re
from typing import Protocol

from isensei_sidecar.redact import forget_secret, register_secret

SERVICE = "iSensei"
_NAME = re.compile(r"^[a-z0-9][a-z0-9_\-]{0,63}$")


class KeyStoreError(Exception):
    """Raised for bad key names or a keychain that cannot be used."""


def check_name(name: str) -> str:
    if not _NAME.fullmatch(name):
        raise KeyStoreError("key names use lowercase letters, digits, '-' and '_' (max 64)")
    return name


class KeyStore(Protocol):
    def get(self, name: str) -> str | None: ...
    def set(self, name: str, value: str) -> None: ...
    def delete(self, name: str) -> None: ...


class KeyringStore:
    """The real store, backed by the OS keychain."""

    def __init__(self, service: str = SERVICE) -> None:
        self._service = service

    def get(self, name: str) -> str | None:
        import keyring
        import keyring.errors

        try:
            value = keyring.get_password(self._service, check_name(name))
        except keyring.errors.KeyringError as exc:
            raise KeyStoreError(f"keychain unavailable: {type(exc).__name__}") from None
        if value:
            register_secret(value)
        return value or None

    def set(self, name: str, value: str) -> None:
        import keyring
        import keyring.errors

        value = value.strip()
        if not value:
            raise KeyStoreError("empty key")
        register_secret(value)
        try:
            keyring.set_password(self._service, check_name(name), value)
        except keyring.errors.KeyringError as exc:
            raise KeyStoreError(f"keychain unavailable: {type(exc).__name__}") from None

    def delete(self, name: str) -> None:
        import keyring
        import keyring.errors

        old = self.get(name)
        try:
            keyring.delete_password(self._service, check_name(name))
        except keyring.errors.PasswordDeleteError:
            pass
        except keyring.errors.KeyringError as exc:
            raise KeyStoreError(f"keychain unavailable: {type(exc).__name__}") from None
        if old:
            forget_secret(old)


class MemoryStore:
    """In-memory store for tests. Still registers secrets for redaction."""

    def __init__(self, initial: dict[str, str] | None = None) -> None:
        self._data: dict[str, str] = {}
        for name, value in (initial or {}).items():
            self.set(name, value)

    def get(self, name: str) -> str | None:
        return self._data.get(check_name(name))

    def set(self, name: str, value: str) -> None:
        value = value.strip()
        if not value:
            raise KeyStoreError("empty key")
        register_secret(value)
        self._data[check_name(name)] = value

    def delete(self, name: str) -> None:
        self._data.pop(check_name(name), None)


class TrialStore:
    """One key tried out before it is saved: ``name`` reads ``value``, every other
    name reads the real store. Writes are refused, so trying a key never touches
    the keychain."""

    def __init__(self, base: KeyStore, name: str, value: str) -> None:
        value = value.strip()
        if not value:
            raise KeyStoreError("empty key")
        register_secret(value)
        self._base = base
        self._name = check_name(name)
        self._value = value

    def get(self, name: str) -> str | None:
        if check_name(name) == self._name:
            return self._value
        return self._base.get(name)

    def set(self, name: str, value: str) -> None:
        raise KeyStoreError("a trial key store is read-only")

    def delete(self, name: str) -> None:
        raise KeyStoreError("a trial key store is read-only")
