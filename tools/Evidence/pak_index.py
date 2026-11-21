"""Read-only probe of an Unreal .pak's footer and index, to find modinfo.json through the index.

Usage: python -I pak_index.py [--list] <pak> [<pak> ...]
Reads the files as data; writes nothing. Prints the footer, the index's shape, every entry whose
path ends in modinfo.json, and that entry's bytes parsed as JSON (name and Workshop ids only).
"""
import json
import struct
import sys

MAGIC = 0x5A6F12E1
LIST = "--list" in sys.argv[1:]


def read_fstring(buf, pos):
    (n,) = struct.unpack_from("<i", buf, pos)
    pos += 4
    if n == 0:
        return "", pos
    if n > 0:
        raw = buf[pos:pos + n]
        return raw.rstrip(bytes(1)).decode("utf-8", "replace"), pos + n
    raw = buf[pos:pos + (-n) * 2]
    return raw.decode("utf-16-le", "replace").rstrip(chr(0)), pos + (-n) * 2


def footer(f, size):
    f.seek(max(0, size - 1024))
    tail = f.read()
    at = tail.rfind(struct.pack("<I", MAGIC))
    if at < 0:
        raise SystemExit("no pak magic in the last 1024 bytes")
    magic_off = size - len(tail) + at
    version, index_offset, index_size = struct.unpack_from("<iqq", tail, at + 4)
    encrypted = tail[at - 1]
    guid = tail[at - 17:at - 1]
    names = []
    rest = tail[at + 4 + 4 + 16 + 20:]
    # v8+ compression method names: up to 5 fixed 32-byte ANSI slots after the hash (v9 adds a frozen byte first).
    for i in range(5):
        slot = rest[i * 32:(i + 1) * 32]
        if len(slot) < 32:
            break
        name = slot.split(b"\0", 1)[0].decode("ascii", "replace")
        if name:
            names.append(name)
    return {"magic_at": magic_off, "from_end": size - magic_off, "version": version, "index_offset": index_offset,
            "index_size": index_size, "encrypted_index": encrypted, "guid_zero": guid == b"\0" * 16, "compression": names}


def decode_entry(enc, pos, version):
    """An encoded pak entry (version 10+): a 32-bit bitfield then the fields it says are there."""
    (bits,) = struct.unpack_from("<I", enc, pos)
    pos += 4
    compression_block_size = (bits & 0x3F)
    blocks = (bits >> 6) & 0xFFFF
    encrypted = (bits >> 22) & 1
    compression = (bits >> 23) & 0x3F
    size_32 = (bits >> 29) & 1
    uncompressed_32 = (bits >> 30) & 1
    offset_32 = (bits >> 31) & 1
    if offset_32:
        (offset,) = struct.unpack_from("<I", enc, pos); pos += 4
    else:
        (offset,) = struct.unpack_from("<Q", enc, pos); pos += 8
    if uncompressed_32:
        (usize,) = struct.unpack_from("<I", enc, pos); pos += 4
    else:
        (usize,) = struct.unpack_from("<Q", enc, pos); pos += 8
    if compression:
        if size_32:
            (csize,) = struct.unpack_from("<I", enc, pos); pos += 4
        else:
            (csize,) = struct.unpack_from("<Q", enc, pos); pos += 8
    else:
        csize = usize
    return {"offset": offset, "size": csize, "uncompressed": usize, "compression": compression, "encrypted": encrypted,
            "blocks": blocks, "block_size_bits": compression_block_size}


def probe(path):
    with open(path, "rb") as f:
        f.seek(0, 2)
        size = f.tell()
        foot = footer(f, size)
        print(json.dumps({"pak": path, "size": size, **foot}))
        if foot["encrypted_index"]:
            print("  index encrypted: stop")
            return
        f.seek(foot["index_offset"])
        index = f.read(foot["index_size"])
        mount, pos = read_fstring(index, 0)
        (count,) = struct.unpack_from("<i", index, pos); pos += 4
        print(f"  mount point {mount!r}, {count} entries")
        if foot["version"] < 10:
            print("  version < 10: legacy index, not decoded by this probe")
            return
        (seed,) = struct.unpack_from("<Q", index, pos); pos += 8
        has_path_hash = struct.unpack_from("<i", index, pos)[0]; pos += 4
        if has_path_hash:
            pos += 8 + 8 + 20
        has_full_dir = struct.unpack_from("<i", index, pos)[0]; pos += 4
        full_dir = None
        if has_full_dir:
            full_dir = struct.unpack_from("<qq", index, pos); pos += 16 + 20
        (enc_size,) = struct.unpack_from("<i", index, pos); pos += 4
        encoded = index[pos:pos + enc_size]; pos += enc_size
        (unencoded,) = struct.unpack_from("<i", index, pos)
        print(f"  path-hash index {bool(has_path_hash)}, full directory index {bool(has_full_dir)}, encoded entries {enc_size} bytes, unencoded {unencoded}")
        if not full_dir:
            print("  no full directory index: stop")
            return
        f.seek(full_dir[0])
        d = f.read(full_dir[1])
        p = 0
        (dirs,) = struct.unpack_from("<i", d, p); p += 4
        found = []
        files_total = 0
        for _ in range(dirs):
            dname, p = read_fstring(d, p)
            (files,) = struct.unpack_from("<i", d, p); p += 4
            for _ in range(files):
                fname, p = read_fstring(d, p)
                (loc,) = struct.unpack_from("<i", d, p); p += 4
                files_total += 1
                if LIST: print(f"    {dname!r} {fname!r} loc {loc}")
                if fname.lower() == "modinfo.json":
                    found.append((dname + fname, loc))
        print(f"  directory index: {dirs} folders, {files_total} files")
        for name, loc in found:
            entry = decode_entry(encoded, loc, foot["version"])
            print(f"  {name}: {json.dumps(entry)}")
            if entry["compression"] or entry["encrypted"]:
                print("    compressed or encrypted: not read")
                continue
            # The entry's data follows its serialized header at `offset`; the header is the
            # legacy FPakEntry. Read past it by finding the JSON's opening brace close by.
            f.seek(entry["offset"])
            head = f.read(entry["size"] + 128)
            # The legacy FPakEntry header: offset, size, uncompressed size (8 each), compression (4),
            # SHA-1 (20), flags (1), block size (4) = 53 bytes, with no compression blocks.
            hoff, hsize, husize, hcomp = struct.unpack_from("<qqqi", head, 0)
            start = 53
            print(f"    header: offset {hoff} size {hsize} uncompressed {husize} compression {hcomp}; data starts with {head[start:start+1]!r}")
            body = head[start:start + entry["size"]]
            info = json.loads(body.decode("utf-8-sig"))
            print("    " + json.dumps({k: info.get(k) for k in ("name", "folderName", "steamPublishedFileId", "steamWorkshopFileIds", "versionMajor", "versionMinor", "versionBuild")}))


for each in [arg for arg in sys.argv[1:] if arg != "--list"]:
    probe(each)
