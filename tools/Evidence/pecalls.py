"""Read-only: find x64 `call [rip+rel32]` sites for chosen imports and the
immediate loaded into EDX (2nd arg = Msg for PostMessage/SendMessage) just before.
Usage: python -I pecalls.py <file>"""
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

imp_rva = struct.unpack_from("<I", data, opt + 112 + 8)[0]  # PE32+ data dir #1
WANT = {"PostMessageA", "PostMessageW", "SendMessageA", "SendMessageW", "EnumWindows",
        "TerminateProcess", "AttachConsole", "FreeConsole", "GenerateConsoleCtrlEvent",
        "SetConsoleCtrlHandler", "GetWindowThreadProcessId", "CreateProcessA", "CreateProcessW"}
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
MSG = {0x10: "WM_CLOSE", 0x12: "WM_QUIT", 0x11: "WM_QUERYENDSESSION", 0x16: "WM_ENDSESSION",
       0x100: "WM_KEYDOWN", 0x101: "WM_KEYUP", 0x102: "WM_CHAR", 0x111: "WM_COMMAND", 0x112: "WM_SYSCOMMAND"}
for i in range(len(code) - 6):
    if code[i] == 0xFF and code[i + 1] == 0x15:
        rel = struct.unpack_from("<i", code, i + 2)[0]
        target = tva + i + 6 + rel
        fn = iat.get(target)
        if not fn:
            continue
        line = f"{fn:26} at rva {tva + i:#x}"
        if "Message" in fn:
            back = code[max(0, i - 48):i]
            # last `mov edx, imm32` (BA xx xx xx xx) before the call
            j = back.rfind(b"\xBA")
            while j != -1 and j + 5 > len(back):
                j = back.rfind(b"\xBA", 0, j)
            if j != -1:
                imm = struct.unpack_from("<I", back, j + 1)[0]
                line += f"  edx(Msg)={imm:#x} {MSG.get(imm, '')}"
            else:
                line += "  edx(Msg)=? (not an immediate)"
        print(line)
