"""Read-only probe of a Conan server's RCON, for step A6's evidence. My own code; sends only what
it's told to. The password is read from a file and never printed.

  python -I rcon_probe.py auth <port> <password-file|WRONG>
  python -I rcon_probe.py session <port> <password-file> <command> [<command> ...]
  python -I rcon_probe.py two <port> <password-file> <command>
"""
import socket
import struct
import sys
import time

AUTH, EXEC = 3, 2
T0 = time.monotonic()


def stamp():
    return f"{time.monotonic() - T0:7.3f}s"


def packet(ident, kind, body):
    raw = body.encode("utf-8")
    return struct.pack("<iii", 10 + len(raw), ident, kind) + raw + b"\0\0"


def read_packets(sock, window):
    """Every packet that arrives within `window` seconds of the last one, or until the peer closes."""
    out = []
    buf = b""
    sock.settimeout(window)
    closed = False
    while True:
        try:
            chunk = sock.recv(65536)
        except socket.timeout:
            break
        except ConnectionResetError:
            closed = "reset"
            break
        if not chunk:
            closed = "closed"
            break
        buf += chunk
        while len(buf) >= 4:
            (size,) = struct.unpack_from("<i", buf)
            if len(buf) < 4 + size:
                break
            ident, kind = struct.unpack_from("<ii", buf, 4)
            body = buf[12:4 + size - 2]
            out.append((ident, kind, body))
            buf = buf[4 + size:]
    if buf:
        out.append(("partial", len(buf), b""))
    return out, closed


def show(label, packets, closed):
    print(f"{stamp()} {label}: {len(packets)} packet(s){'; connection ' + closed if closed else ''}")
    for ident, kind, body in packets:
        text = body.decode("utf-8", "replace") if isinstance(body, bytes) else ""
        shown = text if len(text) <= 1200 else text[:1200] + f"... ({len(text)} chars)"
        print(f"    id={ident} type={kind} bytes={len(body) if isinstance(body, bytes) else '?'} body={shown!r}")


def password(arg):
    if arg == "WRONG":
        return "wrong-" + str(int(time.time()))
    return open(arg, encoding="utf-8").read().strip()


def connect(port):
    sock = socket.create_connection(("127.0.0.1", port), timeout=5)
    print(f"{stamp()} connected")
    return sock


def auth(sock, secret):
    sock.sendall(packet(7, AUTH, secret))
    packets, closed = read_packets(sock, 3)
    show("auth answer", packets, closed)
    return packets, closed


def run(sock, ident, command):
    sock.sendall(packet(ident, EXEC, command))
    packets, closed = read_packets(sock, 3)
    show(f"command {command!r}", packets, closed)
    return closed


def main():
    mode, port, secret_arg = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    secret = password(secret_arg)
    if mode == "auth":
        sock = connect(port)
        auth(sock, secret)
        sock.close()
    elif mode == "session":
        sock = connect(port)
        _, closed = auth(sock, secret)
        for n, command in enumerate(sys.argv[4:], start=10):
            if closed:
                print(f"{stamp()} reconnecting for {command!r}")
                sock = connect(port)
                _, closed = auth(sock, secret)
            closed = run(sock, n, command)
        sock.close()
    elif mode == "two":
        first, second = connect(port), connect(port)
        auth(first, secret)
        auth(second, secret)
        run(second, 20, sys.argv[4])
        run(first, 21, sys.argv[4])
        first.close()
        second.close()


main()
