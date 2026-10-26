"""Fixture trees for the gate tests: files planted under a scratch root."""


def write_tree(root, files):
    """Write each relative path's content under root, creating folders as needed."""
    for rel, content in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
