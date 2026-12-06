#!/usr/bin/env python3
"""Repair double-encoded UTF-8 mojibake in gateway/web/*.html.

Files were rewritten once through a Latin-1 round trip, turning
e.g. U+00B7 (·) into the two-character sequence U+00C2 U+00B7.
Map the known mojibake sequences back to their originals.
"""
import pathlib

FIXES = [
    ("Â·", "·"),
    ("Âµ", "µ"),
    ("â‰¥", "≥"),
    ("â†’", "→"),
    ("â€”", "—"),
    ("â€¦", "…"),
    ("Ã—", "×"),
]

def main() -> int:
    changed = 0
    for path in sorted(pathlib.Path("gateway/web").glob("*.html")) + sorted(
        pathlib.Path("gateway/web").glob("*.js")
    ) + sorted(pathlib.Path("gateway/web").glob("*.css")):
        text = path.read_text(encoding="utf-8")
        original = text
        for bad, good in FIXES:
            text = text.replace(bad, good)
        if text != original:
            path.write_text(text, encoding="utf-8")
            changed += 1
            print("FIXED", path)
    print(f"files fixed: {changed}")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
