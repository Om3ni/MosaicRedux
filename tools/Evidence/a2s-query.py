"""Ask a game server Steam's server query (A2S) and print the answers, for evidence.

Read only: it sends A2S_INFO and A2S_PLAYER to one UDP address and prints what comes back. It
starts, stops and changes nothing. Player names are printed only with --names, and must never be
committed or pasted into evidence (`CLAUDE.md` §8): by default each name is shown as its length.

Usage: py -3 -I tools/Evidence/a2s-query.py <host> <query port> [--names]

The protocol is Valve's documented one (developer.valvesoftware.com, "Server queries"):
A2S_INFO is 0xFFFFFFFF 'T' "Source Engine Query\0", answered with 'I' or a challenge 'A';
A2S_PLAYER is 0xFFFFFFFF 'U' <challenge>, first with 0xFFFFFFFF to obtain one.
"""
import socket
import struct
import sys

HEADER = b"\xff\xff\xff\xff"
TIMEOUT = 3.0


def ask(sock, address, payload):
    sock.sendto(payload, address)
    data, _ = sock.recvfrom(65535)
    if not data.startswith(HEADER):
        raise ValueError(f"not a single-packet answer: {data[:8]!r}")
    return data[4:]


def cstring(data, at):
    end = data.index(b"\x00", at)
    return data[at:end].decode("utf-8", "replace"), end + 1


def info(sock, address):
    query = HEADER + b"TSource Engine Query\x00"
    answer = ask(sock, address, query)
    if answer[:1] == b"A":  # a challenge: ask again with it
        answer = ask(sock, address, query + answer[1:5])
    if answer[:1] != b"I":
        raise ValueError(f"unexpected A2S_INFO answer kind {answer[:1]!r}")
    at = 2  # kind, protocol
    fields = {}
    for key in ("name", "map", "folder", "game"):
        fields[key], at = cstring(answer, at)
    fields["app_id"] = struct.unpack_from("<H", answer, at)[0]
    fields["players"], fields["max_players"], fields["bots"] = answer[at + 2], answer[at + 3], answer[at + 4]
    return fields


def players(sock, address, show_names):
    answer = ask(sock, address, HEADER + b"U" + HEADER)
    if answer[:1] == b"A":
        answer = ask(sock, address, HEADER + b"U" + answer[1:5])
    if answer[:1] != b"D":
        raise ValueError(f"unexpected A2S_PLAYER answer kind {answer[:1]!r}")
    count, at, found = answer[1], 2, []
    for _ in range(count):
        at += 1  # index
        name, at = cstring(answer, at)
        score, seconds = struct.unpack_from("<if", answer, at)
        at += 8
        found.append({"name": name if show_names else f"<{len(name)} characters>", "score": score, "seconds": round(seconds, 1)})
    return {"count": count, "players": found}


def main():
    host, port = sys.argv[1], int(sys.argv[2])
    show_names = "--names" in sys.argv[3:]
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        sock.settimeout(TIMEOUT)
        for label, step in (("A2S_INFO", lambda: info(sock, (host, port))), ("A2S_PLAYER", lambda: players(sock, (host, port), show_names))):
            try:
                print(label, step())
            except (OSError, ValueError, IndexError, struct.error) as error:
                print(label, "failed:", type(error).__name__, error)


if __name__ == "__main__":
    main()
