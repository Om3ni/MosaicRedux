<!-- The Scheduled actions box, in the frozen app's order and words (`conan-automation.md`, amendment
     of 2026-12-25; `ScheduledActions.svelte` at `pz-frozen`): scheduled restarts with their times and
     warnings, the update check on its timer, the least uptime, and Save automation. This edits the
     schedule only: the Overwatch keeps it, checks it, and runs it with every window closed. What it
     decided (the next restart, a skip, a miss) is the snapshot's. -->
<script lang="ts">
  import type { OverwatchClient } from "@mosaic/ui/client.ts";
  import Button from "@mosaic/ui/components/Button.svelte";
  import Switch from "@mosaic/ui/components/Switch.svelte";
  import { run } from "@mosaic/ui/run.ts";
  import {
    formBar,
    formNote,
    formNoteWarn,
    hint,
    numberInput,
    quickLabel,
    quickRow,
    scheduleLabel,
    segment,
    segmentOn,
    segmented,
    textInput,
    timeInput,
    toggleRow,
    toggleTitle,
  } from "@mosaic/ui/theme/base.css.ts";

  import type { Methods } from "../../bindings/Methods";
  import type { Schedule } from "../../bindings/Schedule";
  import type { Snapshot } from "../../bindings/Snapshot";
  import { DAY_NAMES, emptyGrid, folded, type Grid, gridOf, minutesSeconds, sameSchedule, secondsOf, setLane, slotsOf, summary, WEEK, WEEKDAYS, WEEKEND } from "./watchbill.ts";

  type Props = { client: OverwatchClient<Methods, Snapshot>; snapshot: Snapshot };

  let { client, snapshot }: Props = $props();

  /** The schedule as the Overwatch keeps it; undefined until read, or when it couldn't be. */
  let kept = $state<Schedule | undefined>();
  let unread = $state(false);
  let saving = $state(false);
  let editing = $state(false);

  let restarts = $state(false);
  let split = $state(true);
  let grid = $state<Grid>(emptyGrid());
  /** Each warning's time as typed (m:ss) and its words. */
  let warnings = $state<{ at: string; message: string }[]>([]);
  let check = $state(false);
  let checkMinutes = $state(30);
  let restartOnUpdate = $state(true);
  let leastUp = $state(120);

  function fill(schedule: Schedule) {
    kept = schedule;
    restarts = schedule.restarts;
    split = schedule.split;
    grid = gridOf(schedule.slots);
    warnings = schedule.warnings.map((warning) => ({ at: minutesSeconds(warning.at_seconds), message: warning.message }));
    check = schedule.check;
    checkMinutes = schedule.check_minutes;
    restartOnUpdate = schedule.restart_on_update;
    leastUp = schedule.least_up_minutes;
  }

  async function read() {
    const schedule = await run(() => client.call("schedule", {}));
    unread = schedule === undefined;
    if (schedule) fill(schedule);
  }

  /** The form as a schedule, or why it can't be one yet. The Overwatch checks the rest. */
  const built = $derived.by((): Schedule | string => {
    const parsed = [];
    for (const warning of warnings) {
      const at_seconds = secondsOf(warning.at);
      if (at_seconds === undefined) return `"${warning.at}" isn't a time before the restart: write it as m:ss`;
      parsed.push({ at_seconds, message: warning.message.trim() });
    }
    if (!Number.isInteger(checkMinutes)) return "The check's interval is a whole number of minutes";
    if (!Number.isInteger(leastUp)) return "The least uptime is a whole number of minutes";
    return { restarts, split, slots: slotsOf(grid), warnings: parsed, check, check_minutes: checkMinutes, restart_on_update: restartOnUpdate, least_up_minutes: leastUp };
  });
  const dirty = $derived(kept !== undefined && (typeof built === "string" || !sameSchedule(built, kept)));
  const rconOff = $derived(snapshot.rcon.enabled !== true);
  const next = $derived(snapshot.schedule.next);

  async function save() {
    if (typeof built === "string") return;
    saving = true;
    const set = await run(() => client.call("set_schedule", { schedule: built }), { ok: "Automation saved" });
    saving = false;
    if (set) fill(set.schedule);
  }

  function useSplit(on: boolean) {
    if (on && !split) grid = folded(grid);
    split = on;
  }

  $effect(() => {
    void client;
    void read();
  });
</script>

{#if unread}
  <p class={formNoteWarn}>The schedule couldn't be read. <Button size="sm" onclick={() => void read()}>Read again</Button></p>
{:else if kept}
  <div class={toggleRow}>
    <span class={toggleTitle}>Scheduled restarts <span class={hint}>{restarts ? summary(grid, split) : "off"}</span></span>
    <Switch label="Scheduled restarts" bind:checked={restarts} />
  </div>
  {#if next}<p class={hint}>Next: {DAY_NAMES[next.weekday]} {next.date} {next.time}, server-local.</p>{/if}
  <div><Button size="sm" onclick={() => (editing = !editing)}>{editing ? "Hide" : "Edit times & warnings"}</Button></div>
  {#if editing}
    <div class={segmented}>
      <button type="button" class={[segment, split && segmentOn]} disabled={!restarts} onclick={() => useSplit(true)}>Weekday / Weekend</button>
      <button type="button" class={[segment, !split && segmentOn]} disabled={!restarts} onclick={() => useSplit(false)}>Every day</button>
    </div>
    {#if split}
      {#each [{ label: "Mon–Fri", days: WEEKDAYS, shown: 1 }, { label: "Sat–Sun", days: WEEKEND, shown: 6 }] as lane (lane.label)}
        <div class={quickRow}>
          <span class={scheduleLabel}>{lane.label}</span>
          {#each [0, 1] as field (field)}
            <input class={timeInput} type="time" aria-label={`${lane.label}, time ${field + 1}`} value={grid[lane.shown]?.[field] ?? ""} disabled={!restarts} onchange={(event) => setLane(grid, lane.days, field, event.currentTarget.value)} />
          {/each}
        </div>
      {/each}
    {:else}
      {#each WEEK as day (day)}
        <div class={quickRow}>
          <span class={scheduleLabel}>{DAY_NAMES[day]}</span>
          {#each [0, 1] as field (field)}
            <input class={timeInput} type="time" aria-label={`${DAY_NAMES[day]}, time ${field + 1}`} value={grid[day]?.[field] ?? ""} disabled={!restarts} onchange={(event) => setLane(grid, [day], field, event.currentTarget.value)} />
          {/each}
        </div>
      {/each}
    {/if}
    <p class={formNote}>Two times per day — leave one blank to skip it. Server-local, 24-hour.</p>
    <span class={quickLabel}>Warnings</span>
    <p class={formNote}>Broadcast before each restart; <code>{"{t}"}</code> is the time left. The largest is the lead: the restart arms that far ahead, and an update's restart uses the same lead.</p>
    {#each warnings as warning, index (index)}
      <div class={quickRow}>
        <input class={numberInput} aria-label="Time before the restart, m:ss" title="Time before the restart (m:ss)" bind:value={warning.at} disabled={!restarts} />
        <input class={textInput} aria-label="Warning message" placeholder="message…" bind:value={warning.message} disabled={!restarts} />
        <Button size="sm" title="Remove" disabled={!restarts} onclick={() => (warnings = warnings.filter((_, other) => other !== index))}>✕</Button>
      </div>
    {/each}
    <div><Button size="sm" disabled={!restarts} onclick={() => (warnings = [...warnings, { at: "1:00", message: "Server restarting in {t}." }])}>+ Add warning</Button></div>
  {/if}
  {#if (restarts || (check && restartOnUpdate)) && rconOff}<p class={formNoteWarn}>RCON is off: players won't be warned in-game. The restart still saves the world, by closing the server's window.</p>{/if}

  <div class={toggleRow}>
    <span class={toggleTitle}>Auto-check mods</span>
    <Switch label="Auto-check mods" bind:checked={check} />
  </div>
  <div class={quickRow}>
    <span class={hint}>every</span>
    <input class={numberInput} type="number" min="5" max="1440" aria-label="Check every, minutes" bind:value={checkMinutes} disabled={!check} />
    <span class={hint}>min</span>
    <Switch label="Restart on change" bind:checked={restartOnUpdate} disabled={!check} />
    <span class={hint}>restart on change</span>
  </div>
  {#if check}<p class={formNote}>Asks Steam about the server and the Workshop mods while the server runs, downloading nothing; an update found starts the restart countdown.</p>{/if}
  <div class={quickRow} title="A scheduled restart is skipped while the server process is younger than this: after a manual start, a crash recovery or another restart.">
    <span class={hint}>skip a scheduled restart if the server has been up less than</span>
    <input class={numberInput} type="number" min="0" max="1440" aria-label="Least uptime, minutes" bind:value={leastUp} />
    <span class={hint}>min (0 = never)</span>
  </div>
  {#if snapshot.schedule.notice}<p class={hint}>{snapshot.schedule.notice}</p>{/if}
  {#if snapshot.schedule.problem}<p class={formNoteWarn}>The schedule isn't running: {snapshot.schedule.problem}</p>{/if}
  {#if typeof built === "string"}<p class={formNoteWarn}>{built}</p>{/if}
  <div class={formBar}>
    <Button size="sm" variant="primary" disabled={!dirty || typeof built === "string" || saving} onclick={() => void save()}>Save automation</Button>
  </div>
{/if}
