# Conan: how the in-game admin panel writes the PvP hours (2026-12-12)

**Method.** On the live test install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`,
server started by Mosaic on 7777/27015, build CL 2203659), the user set PvP hours in the in-game
admin panel and saved. I then read `ConanSandbox\Saved\Config\WindowsServer\ServerSettings.ini`
(written 22:50:40 local). Before the change every hours key was `0` and every `PVPEnabled<Day>`
was `False`.

**What the user entered:** Monday 16:00–23:00, Tuesday 22:00–02:00, and Restrict PvP on.

**What the file held afterwards:**

```
RestrictPVPTime=True
PVPTimeMondayStart=1611
PVPTimeMondayEnd=2300
PVPTimeTuesdayStart=2200
PVPTimeTuesdayEnd=200
PVPEnabledMonday=False
PVPEnabledTuesday=False
```

## Findings

1. **The times are packed as HH×100+MM**, with no leading zero (`200` is 02:00). This confirms the
   original app's encoding (`ScheduleField.svelte` at `pz-frozen`) and the decision recorded in
   `docs/design/conan-settings-screen.md`, amendment of 2026-12-11.
2. **A window that runs past midnight is stored as typed:** the end is smaller than the start
   (`2200` → `200`). The file doesn't split it across two days. *Verify:* whether the server enforces
   it as an overnight window wasn't tested.
3. **The panel writes the file while the server runs** and tells the user the server needs a
   restart for the change to apply.
4. Monday's start read `1611`, not `1600`. *Verify* with the user whether 16:11 was typed.
   `PVPEnabled<Day>` stayed `False` for both days. *Verify* whether the panel has a per-day Active
   control at all, or whether those keys are only written by other tools.

Updated 2026-12-12: the user confirmed that he typed 16:11 on purpose, to test the minutes. So
`1611` is 16:11, and the minutes are packed in the last two digits as the encoding says. Finding 4's
first *verify* is closed.

Updated 2026-12-12: the user sent screenshots of the panel (Settings › Server › PVP). Each day has a
"PVP Allowed" checkbox beside its Start and End. The user left them unchecked, so finding 4's
`PVPEnabled<Day>=False` matches what the panel showed: those keys are that checkbox. The panel's
labels are "Time-Restrict PVP" and "Time-Restrict PVP Building Damage". It greys out a whole
schedule while its Time-Restrict box is off: the building-damage rows were greyed with that box
unchecked.
