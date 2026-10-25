"""Read-only: find ASCII and UTF-16LE occurrences of needles in a binary, print surrounding strings.
Usage: python -I findstr.py <file> <needle> [<needle>...]"""
import re, sys
data = open(sys.argv[1], "rb").read()
for needle in sys.argv[2:]:
    for enc, label in ((needle.encode(), "a"), (needle.encode("utf-16le"), "w")):
        hits = [m.start() for m in re.finditer(re.escape(enc), data)]
        print(f"== {needle!r} [{label}] hits={len(hits)}")
        for h in hits[:6]:
            lo, hi = max(0, h - 400), min(len(data), h + 400)
            chunk = data[lo:hi]
            if label == "a":
                strs = re.findall(rb"[\x20-\x7e]{6,}", chunk)
                print("   ", [s.decode() for s in strs])
            else:
                strs = re.findall(rb"(?:[\x20-\x7e]\x00){6,}", chunk)
                print("   ", [s.decode("utf-16le") for s in strs])
