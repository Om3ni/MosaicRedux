"""Read-only string/PE fingerprint dump. Usage: python -I pestrings.py <file> [regex]"""
import re
import struct
import sys

path = sys.argv[1]
pat = re.compile(sys.argv[2], re.I) if len(sys.argv) > 2 else None
data = open(path, "rb").read()

# PE header: sections + overlay (data appended after the last section = installer payload)
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
optsz = struct.unpack_from("<H", data, pe + 20)[0]
magic = struct.unpack_from("<H", data, pe + 24)[0]
dd_off = pe + 24 + (96 if magic == 0x10B else 112)
clr_rva, clr_size = struct.unpack_from("<II", data, dd_off + 14 * 8)
sec = pe + 24 + optsz
end = 0
print(f"size={len(data)} pe64={magic == 0x20B} clr_header={'yes' if clr_size else 'no'}")
for i in range(nsec):
    name, vsize, va, rsize, rptr = struct.unpack_from("<8sIIII", data, sec + i * 40)
    print(f"  section {name.rstrip(b'\0').decode(errors='replace'):8} raw={rsize:>9} ptr={rptr:#x}")
    end = max(end, rptr + rsize)
print(f"overlay bytes after sections: {len(data) - end}")
if len(data) > end:
    print(f"overlay head: {data[end:end + 16]!r}")

seen = set()
def emit(kind, s):
    if (not pat or pat.search(s)) and s not in seen:
        seen.add(s)
        print(f"[{kind}] {s}")

for m in re.finditer(rb"[\x20-\x7e]{6,}", data):
    emit("a", m.group().decode())
for m in re.finditer(rb"(?:[\x20-\x7e]\x00){6,}", data):
    emit("w", m.group().decode("utf-16le"))
