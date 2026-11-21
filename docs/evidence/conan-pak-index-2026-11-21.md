# Conan: a mod's `modinfo.json`, found through the `.pak`'s index (2026-11-21)

Step A4.4's evidence (`docs/design/conan-mods.md`, A4.3 opening, item 4, and `conan-dev-workflow.md`
decision 13). It answers the *verify* left by `conan-mods.md`'s update of 2026-11-17: "Locating
`modinfo.json` through it (pak version, index layout, whether entries can be compressed or
encrypted) is *verify*; a text search is evidence only, never the mechanism."

## 1. Method

`tools/Evidence/pak_index.py` (SHA-1 of the first copy `78d3d554…`, before its `--list` flag was
tidied), run 2026-11-21 with `python -I`, reading each file as data. Nothing was run, unpacked or
written. Fourteen paks:

- the user's three cooks, `C:\CEDevKit\CEUE5Devkit\UE4\Saved\Mods\<Mod>\Output\<Mod>.pak` (Sigil,
  TheDeadwood, VivariumAdminAssets), plus one staged per-platform pak (`Sigil-WindowsServer.pak`);
- the ten Workshop paks in the DSL test install's `steamapps\workshop\content\440900\<id>\`.

The layout read is Unreal's: the footer's magic `0x5A6F12E1`, then version, index offset and size;
the index's mount point, entry count, path-hash seed, the path-hash and full-directory sub-indexes
(each offset, size and SHA-1), and the encoded entries; the full directory index's folders, each
file's name and the offset of its encoded entry.

## 2. Findings

1. **Every footer sits 204 bytes from the end of the file,** with a zero encryption GUID, an
   unencrypted index (the flag byte 0) and no compression methods named, in all thirteen mod paks
   (`Output\` and Workshop). Pak version **11** (Sigil's cook, `DungeonMasterToolsEnhanced`) or
   **12** (the other eleven). Each index is 264 bytes.
2. **A mod pak is a container of the per-platform paks:** mount point `../../../ConanSandbox/Mods/`,
   eleven entries in one folder, `/`: `manifest.json`, `modinfo.json`, and the `.pak`, `.ucas` and
   `.utoc` of `-LinuxServer`, `-Windows` and `-WindowsServer`. The same eleven names in all thirteen,
   the mod's folder name in the nine platform files.
3. **`modinfo.json` is found by name in the full directory index,** in all thirteen. Its encoded entry
   says: not compressed (method 0), not encrypted, no compression blocks; its size from 496 to
   12,084 bytes.
4. **Its bytes follow a 53-byte entry header at the entry's offset:** offset, size and uncompressed
   size (8 bytes each), compression (4), SHA-1 (20), flags (1), block size (4). The header's own
   offset field is 0; its sizes equal the index's. The first data byte is `{` in all thirteen.
5. **It parses as JSON** in all thirteen, with `name`, `folderName`, `steamPublishedFileId`,
   `steamWorkshopFileIds.mainClient` and `versionMajor`/`Minor`/`Build`.
6. **`mainClient` is the Workshop item; `steamPublishedFileId` is not to be trusted for it.** For
   nine Workshop paks `mainClient` equals the id of the folder it came in; the tenth,
   `VivariumAdminAssets.pak` in `3822592757`, names `3808258565` as `conan-mods.md`'s update of
   2026-11-17 found. `steamPublishedFileId` is empty for six (the three cooks, `TotChat`,
   `DungeonMasterToolsEnhanced` and the shipped Vivarium), the same id for Pickup+, and a
   different one for the other six (`3036057084` for the Sudo mod in `3721090132`): the
   Legacy-era item, by its look (*verify*, not checked against Steam).
7. **The name is the server's own name for the mod:** `Tot ! Enhanced Sudo 1.3.88` here, as the
   build-26672347 mount line names a mod (`conan-mods.md`, update of 2026-11-19).
8. **The staged per-platform pak is different:** mount point `../../../ConanSandbox/Content/Mods/Sigil/`,
   one entry, Oodle named as its compression. It holds no `modinfo.json`. A `.pak` loaded into
   `modlist.txt` is the `Output\` container, never a staged one.

## 3. Not observed here

- A pak with an encrypted index, a compressed `modinfo.json`, or a version other than 11 and 12.
- A `modinfo.json` that isn't UTF-8 or begins with a byte-order mark (the probe allows one).
- Whether `steamPublishedFileId`, where set, is the item's Legacy-branch twin.
