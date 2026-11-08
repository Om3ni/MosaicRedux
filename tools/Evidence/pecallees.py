"""Read-only: list direct `call rel32` (E8) instructions in an RVA range of a PE's .text and their
targets, marking targets that fall in the given functions-of-interest ranges.
Usage: python -I pecallees.py <file> <from_rva> <to_rva>"""
import struct
import sys

data = open(sys.argv[1], "rb").read()
lo, hi = int(sys.argv[2], 0), int(sys.argv[3], 0)
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
optsz = struct.unpack_from("<H", data, pe + 20)[0]
opt = pe + 24
secs = []
for i in range(nsec):
    name, vsize, va, rsize, rptr = struct.unpack_from("<8sIIII", data, opt + optsz + i * 40)
    secs.append((name.rstrip(b"\0").decode(), va, vsize, rptr, rsize))
text = next(s for s in secs if s[0] == ".text")
_, tva, tvs, trp, trs = text
code = data[trp:trp + trs]
INTEREST = {
    "CreateProcessA helper (call at 0x11bb07)": (0x11b940, 0x11bb07),
    "ShellExecuteExA helper (call at 0x11b920)": (0x11b700, 0x11b920),
    "ShellExecuteExA (call at 0x2b37a)": (0x2b100, 0x2b37a),
}


def function_start(rva):
    """Walk back to the nearest run of int3 padding (CC CC) that precedes a function."""
    i = rva - tva
    while i > 2 and not (code[i - 1] == 0xCC and code[i - 2] == 0xCC):
        i -= 1
    return tva + i


for name, (_, call) in INTEREST.items():
    print(f"{name}: function starts at {function_start(call):#x}")
starts = {function_start(call): name for name, (_, call) in INTEREST.items()}

for i in range(lo - tva, hi - tva):
    if code[i] == 0xE8:
        target = tva + i + 5 + struct.unpack_from("<i", code, i + 1)[0]
        if tva <= target < tva + trs:
            mark = starts.get(target, "")
            print(f"  call at {tva + i:#x} -> {target:#x} {mark}")
