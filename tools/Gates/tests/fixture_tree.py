"""Fixture trees for the gate tests: files planted under a scratch root."""


def write_tree(root, files):
    """Write each relative path's content under root, creating folders as needed. A path whose
    content is None is removed instead: absent for the case that plants it."""
    for rel, content in files.items():
        path = root / rel
        if content is None:
            path.unlink(missing_ok=True)
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
