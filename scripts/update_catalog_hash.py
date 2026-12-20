#!/usr/bin/env python3
"""Rewrites data/catalog.sha256 after data/catalog.txt was edited (bump `# catalog-version`)."""
import hashlib, pathlib
root = pathlib.Path(__file__).resolve().parent.parent / "data"
digest = hashlib.sha256((root / "catalog.txt").read_bytes()).hexdigest()
(root / "catalog.sha256").write_text(digest + "\n", newline="\n")
print(digest)
