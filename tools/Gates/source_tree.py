"""The tree the source gates scan: Mosaic's four owners, minus generated output."""

import os
from pathlib import Path


OWNERS = ("core", "ui", "hub", "games")
GENERATED = {"node_modules", "target", "dist", "build", ".svelte-kit"}


def owned_files(root, *, suffixes=(), names=()):
    """Yield files under the owner folders by suffix or exact name, skipping generated output."""
    for owner in OWNERS:
        for folder, subfolders, files in os.walk(root / owner):
            subfolders[:] = sorted(name for name in subfolders if name not in GENERATED)
            for name in sorted(files):
                path = Path(folder, name)
                if path.suffix in suffixes or name in names:
                    yield path


def place_of(root, path):
    """The (owner, game) a path belongs to; game is None outside games/. None if unowned."""
    try:
        parts = path.resolve().relative_to(root).parts
    except ValueError:
        return None
    if not parts or parts[0] not in OWNERS:
        return None
    if parts[0] != "games":
        return (parts[0], None)
    if len(parts) == 1 or (len(parts) == 2 and path.is_file()):
        return None
    return ("games", parts[1].lower())
