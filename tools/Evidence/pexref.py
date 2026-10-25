"""Read-only: for each string matching a regex, find code that references it
(lea reg,[rip+X]) and list the import calls + other strings in the surrounding
window, in address order. Usage: python -I pexref.py <file> <regex> [window]"""
import re
import struct
import sys

data = open(sys.argv[1], "rb").read()
want = re.compile(sys.argv[2])
WIN = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0x300

pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
optsz = struct.unpack_from("<H", data, pe + 20)[0]
opt = pe + 24
secs = []
for i in range(nsec):
    nm, vs, va, rs, rp = struct.unpack_from("<8sIIII", data, opt + optsz + i * 40)
    secs.append((nm.rstrip(b"\0").decode(), va, max(vs, rs), rp))

def off(rva):
    for nm, va, sz, rp in secs:
        if va <= rva < va + sz:
            return rp + rva - va, nm
    return None, None

def str_at(rva):
    fo, sec = off(rva)
    if sec != ".rdata":
        return None
    s = data[fo:fo + 200]
    m = re.match(rb"[\x20-\x7e]{4,}", s) or re.match(rb"(?:[\x20-\x7e]\x00){4,}", s)
    return m.group().replace(b"\x00", b"").decode() if m else None

# import names by IAT slot
imp_rva = struct.unpack_from("<I", data, opt + 112 + 8)[0]
iat = {}
d, _ = off(imp_rva)
while True:
    oft, _, _, name_rva, ft = struct.unpack_from("<IIIII", data, d)
    if not name_rva:
        break
    thunk = oft or ft
    i = 0
    while True:
        to, _ = off(thunk + i * 8)
        v = struct.unpack_from("<Q", data, to)[0]
        if not v:
            break
        if not v & (1 << 63):
            no, _ = off(v & 0x7FFFFFFF)
            iat[ft + i * 8] = data[no + 2:].split(b"\0", 1)[0].decode()
        i += 1
    d += 20

tva, tsz, trp = [(va, sz, rp) for nm, va, sz, rp in secs if nm == ".text"][0]
code = data[trp:trp + tsz]

def events(lo, hi):
    out = []
    for k in range(max(0, lo - tva), min(len(code) - 7, hi - tva)):
        b = code
        if b[k] == 0xFF and b[k + 1] == 0x15:
            t = tva + k + 6 + struct.unpack_from("<i", b, k + 2)[0]
            if t in iat:
                out.append((tva + k, "CALL " + iat[t]))
        elif b[k] in (0x48, 0x4C) and b[k + 1] == 0x8D and (b[k + 2] & 0xC7) == 0x05:
            t = tva + k + 7 + struct.unpack_from("<i", b, k + 3)[0]
            s = str_at(t)
            if s:
                out.append((tva + k, "STR  " + s[:110]))
        elif b[k] == 0xBA:  # mov edx, imm32 (often a timeout / message id)
            v = struct.unpack_from("<I", b, k + 1)[0]
            if 100 <= v <= 3_600_000 and v % 100 == 0:
                out.append((tva + k, f"     edx={v}"))
    return out

hits = []
for k in range(len(code) - 7):
    if code[k] in (0x48, 0x4C) and code[k + 1] == 0x8D and (code[k + 2] & 0xC7) == 0x05:
        t = tva + k + 7 + struct.unpack_from("<i", code, k + 3)[0]
        s = str_at(t)
        if s and want.search(s):
            hits.append((tva + k, s))
for at, s in hits:
    print(f"\n=== ref to {s!r} at {at:#x}")
    for a, e in events(at - WIN, at + WIN):
        print(f"  {a:#x} {e}")
