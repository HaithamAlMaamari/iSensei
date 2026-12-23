"""What a closed drop-down list holds, for lists that are easily mistaken.

An app doesn't tell what is in a list until it is open. Models then guess from other apps:
Word's Margins list ends with "Custom Margins...", so they send people who want 3 cm to
Writer's Margins list, which has ready-made sizes only.

Read by hand from the app, never from the person's screen. An entry counts only when the
list shows one of these values now: with another unit, version or language, nothing is said.
"""

from __future__ import annotations

# (app, the list's name) -> its entries. Writer's side panel, Page: LibreOffice 26.8.
_LISTS: dict[tuple[str, str], tuple[str, ...]] = {
    ("writer", "margins:"): (
        "None",
        "Narrow",
        "Moderate",
        "Normal (2 cm)",
        "Normal (2.54 cm)",
        "Normal (3.18 cm)",
        "Wide",
        "Mirrored",
    ),
    ("writer", "الهوامش:"): (
        "بلا",
        "ضيقة",
        "معتدلة",
        "اعتيادية (2 سم)",
        "اعتيادية (2.54 سم)",
        "اعتيادية (3.18 سم)",
        "عريضة",
        "منعكس",
    ),
}


def entries_of(module: str, control_type: str, name: str, value: str | None) -> tuple[str, ...]:
    """Everything this list offers, or nothing when it isn't known for sure."""
    if control_type not in ("ComboBox", "Edit"):  # some apps report the list as its text box
        return ()
    entries = _LISTS.get((module, " ".join(name.split()).casefold()), ())
    return entries if value is not None and " ".join(value.split()) in entries else ()
