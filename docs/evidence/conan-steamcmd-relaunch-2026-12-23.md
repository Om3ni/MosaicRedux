# SteamCMD outlives the process Mosaic watches when it updates itself — 2026-12-23

Observed on the DSL test install while switching its mod list to the live server's (2026-12-22,
local evening; times below are local, UTC−5, and the journal's UTC). Sources, read only:
Mosaic's journal (`journal.jsonl` in the install's quarters), SteamCMD's own
`steamcmd\logs\workshop_log.txt` in the same quarters, the file times of `steamcmd\package\` and
`steamapps\workshop\`. No process tree was captured at the time.

## 1. What was seen

1. **SteamCMD updated itself on that first run.** Its `package\` files (`steam_cmd_win64.*`,
   `steamcmd_bins_win64.zip.vz.*` and four more) were written at 20:25:34–20:25:35. The previous
   SteamCMD update was 12/21 17:04.
2. **The process Mosaic started and watched ended 3 s later, but the download went on.**
   - Journal: `workshop_mod_downloading` 3775395478, pid 25976, at 01:25:33Z (20:25:33); then
     `workshop_mod_failed` "didn't download as Steam named it" at 01:25:36Z.
   - SteamCMD's log: `Download item 3775395478 requested by app` at 20:25:38, and
     `Download item 3775395478 result : OK` at **20:26:54**: 78 s after Mosaic had declared it over.
   - So some SteamCMD process other than pid 25976 kept downloading into the install. Which one
     started it (a child of 25976, or one SteamCMD's bootstrapper started after its update) wasn't
     captured: *verify*.
3. **Meanwhile Mosaic started four more SteamCMDs against the same install,** each believing the
   install free: pid 28076 (01:25:52Z, the same item again; ended in 3 s, "failed"), 11136
   (01:25:57Z, 3723606644, verified at 01:26:14Z), 48292 (01:26:18Z, 3729154757 Beyond Decor:
   Rustic Edition, ended 01:26:55Z) and 14136 (01:26:59Z). None of their downloads appears in
   `workshop_log.txt` between 20:25:38 and 20:26:54; only the first item's lines do.
4. **Beyond Decor's 1.5 GB pak was left on disk with no entry in `appworkshop_440900.acf`.** Its
   pak (`Beyond_Decor_II.pak`, 1,536,961,771 bytes) was written at 20:26:22. pid 48292 ended at
   20:26:55, one second after the overlapping first download finished and its SteamCMD wrote the
   acf. Mosaic's check found no manifest for the item and refused it (`update_failed`), which was
   the safe reading. That two SteamCMDs rewrote the same acf, and the last write dropped the
   other's item, is an inference from the timing: *verify*.
5. Later runs that day, with SteamCMD already up to date, behaved: each SteamCMD Mosaic started
   ran its one item to the end (for example 3735110729, 20:27:01–20:27:03 in the log, verified at
   01:27:04Z).

## 2. What it means for Mosaic

- **"The SteamCMD I started has exited" is not "SteamCMD is done".** On a run where SteamCMD
  updates itself, another SteamCMD process carries the work on after the watched one exits.
  `watchkeeper/refitting.rs::alive` checks only the pid it started.
- **Two SteamCMDs then run against one install,** which nothing else in Mosaic allows. A start's
  update stage watches SteamCMD the same way, so the same update day could let a start verify
  and spawn the server while a SteamCMD is still writing mod files (*verify*: not observed, the
  server wasn't started during this).
- Valve updated SteamCMD on 12/16, 12/21 and 12/22, so this isn't rare.
