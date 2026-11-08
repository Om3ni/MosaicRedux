"""Read-only: find x64 `call [rip+rel32]` sites for process-creation and window-show imports in a
PE file, and print the constant stores (`mov dword/word [rsp|rbp+disp], imm`) in the bytes before
each call, where STARTUPINFO fields and CreateProcess's stack arguments are set up.
Usage: python -I pespawn.py <file>"""
import struct
import sys

data = open(sys.argv[1], "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
optsz = struct.unpack_from("<H", data, pe + 20)[0]
opt = pe + 24
secs = []
for i in range(nsec):
    name, vsize, va, rsize, rptr = struct.unpack_from("<8sIIII", data, opt + optsz + i * 40)
    secs.append((name.rstrip(b"\0").decode(), va, vsize, rptr, rsize))


def rva2off(rva):
    for _, va, vs, rp, rs in secs:
        if va <= rva < va + max(vs, rs):
            return rp + rva - va
    raise ValueError(hex(rva))


WANT = {"CreateProcessA", "CreateProcessW", "ShellExecuteA", "ShellExecuteExA", "ShellExecuteW", "ShellExecuteExW"}
imp_rva = struct.unpack_from("<I", data, opt + 112 + 8)[0]
iat = {}
d = rva2off(imp_rva)
while True:
    oft, _, _, name_rva, ft = struct.unpack_from("<IIIII", data, d)
    if not name_rva:
        break
    thunk = oft or ft
    i = 0
    while True:
        v = struct.unpack_from("<Q", data, rva2off(thunk) + i * 8)[0]
        if not v:
            break
        if not v & (1 << 63):
            fn = data[rva2off(v & 0x7FFFFFFF) + 2:].split(b"\0", 1)[0].decode()
            if fn in WANT:
                iat[ft + i * 8] = fn
        i += 1
    d += 20
print("imports found:", sorted(set(iat.values())))

text = next(s for s in secs if s[0] == ".text")
_, tva, tvs, trp, trs = text
code = data[trp:trp + trs]
WINDOW = 400


def stores(back, base):
    """Constant stores to the stack frame, by pattern, newest last."""
    found = []
    for j in range(len(back) - 4):
        # mov dword [rsp+disp8], imm32: C7 44 24 d8 imm32
        if back[j:j + 3] == b"\xC7\x44\x24" and j + 8 <= len(back):
            found.append((base + j, f"mov dword [rsp+{back[j+3]:#x}], {struct.unpack_from('<I', back, j + 4)[0]:#x}"))
        # mov dword [rbp+disp8], imm32: C7 45 d8 imm32
        if back[j:j + 2] == b"\xC7\x45" and j + 7 <= len(back):
            disp = struct.unpack_from("<b", back, j + 2)[0]
            found.append((base + j, f"mov dword [rbp{disp:+#x}], {struct.unpack_from('<I', back, j + 3)[0]:#x}"))
        # mov word [rsp+disp8], imm16: 66 C7 44 24 d8 imm16
        if back[j:j + 4] == b"\x66\xC7\x44\x24" and j + 7 <= len(back):
            found.append((base + j, f"mov word [rsp+{back[j+4]:#x}], {struct.unpack_from('<H', back, j + 5)[0]:#x}"))
        # mov word [rbp+disp8], imm16: 66 C7 45 d8 imm16
        if back[j:j + 3] == b"\x66\xC7\x45" and j + 6 <= len(back):
            disp = struct.unpack_from("<b", back, j + 3)[0]
            found.append((base + j, f"mov word [rbp{disp:+#x}], {struct.unpack_from('<H', back, j + 4)[0]:#x}"))
    return found


for i in range(len(code) - 6):
    if code[i] == 0xFF and code[i + 1] == 0x15:
        rel = struct.unpack_from("<i", code, i + 2)[0]
        fn = iat.get(tva + i + 6 + rel)
        if not fn:
            continue
        print(f"\n{fn} at rva {tva + i:#x}")
        start = max(0, i - WINDOW)
        for at, text_ in stores(code[start:i], tva + start):
            print(f"    {at:#x}: {text_}")
