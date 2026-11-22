// `run` and the toasts it speaks through: the Overwatch's typed error in its own words, success
// only after the answer, a defect shown and rethrown; and only success and information fade.
import assert from "node:assert/strict";
import { test } from "node:test";
import { get } from "svelte/store";

import { run } from "../src/run.ts";
import { FADES_AFTER_MS, createToasts } from "../src/toasts.ts";

/** Toasts whose fading the test holds, to run when it says. */
function held() {
  const pending: { run: () => void; ms: number }[] = [];
  const shown = createToasts((fade, ms) => void pending.push({ run: fade, ms }));
  return { shown, pending };
}

test("success is said only once the Overwatch has answered, with the result returned", async () => {
  const { shown } = held();
  let answered = false;
  const result = await run(async () => {
    assert.deepEqual(get(shown), [], "nothing said before the answer");
    answered = true;
    return 7;
  }, { ok: "Stop requested" }, shown);
  assert.equal(result, 7);
  assert.ok(answered);
  assert.deepEqual(get(shown).map(({ tone, text }) => [tone, text]), [["ok", "Stop requested"]]);
});

test("a typed error is said in the Overwatch's words and the result is undefined", async () => {
  const { shown } = held();
  const failure = { code: "not_running", params: {}, message: "No server is running from this install" };
  const result = await run(() => Promise.reject(failure), { ok: "never said" }, shown);
  assert.equal(result, undefined);
  assert.deepEqual(get(shown).map(({ tone, text }) => [tone, text]), [["danger", "No server is running from this install"]]);
});

test("a refusal the control asks about is handed to it by its code, and not said", async () => {
  const { shown } = held();
  const asked: string[] = [];
  const failure = { code: "needs_confirming", params: {}, message: "Send it again to confirm" };
  const result = await run(() => Promise.reject(failure), { asks: { needs_confirming: () => void asked.push("asked") } }, shown);
  assert.equal(result, undefined);
  assert.deepEqual(asked, ["asked"]);
  assert.deepEqual(get(shown), [], "nothing said: the control asks instead");
  await run(() => Promise.reject({ ...failure, code: "other" }), { asks: { needs_confirming: () => void asked.push("again") } }, shown);
  assert.deepEqual(asked, ["asked"], "any other refusal is said as always");
  assert.equal(get(shown).length, 1);
});

test("anything but a typed error is a defect: said, then thrown again", async () => {
  const { shown } = held();
  await assert.rejects(run(() => Promise.reject(new TypeError("x is undefined")), {}, shown), TypeError);
  assert.equal(get(shown)[0]?.tone, "danger");
});

test("success and information fade; a warning or a failure stays until dismissed", () => {
  const { shown, pending } = held();
  const ok = shown.say("ok", "done");
  shown.say("info", "note");
  const failed = shown.say("danger", "it failed");
  shown.say("warn", "careful");
  assert.deepEqual(pending.map(({ ms }) => ms), [FADES_AFTER_MS, FADES_AFTER_MS], "two fade, two stay");
  for (const fade of pending) fade.run();
  assert.deepEqual(get(shown).map(({ tone }) => tone), ["danger", "warn"]);
  shown.dismiss(failed);
  shown.dismiss(ok);
  assert.deepEqual(get(shown).map(({ tone }) => tone), ["warn"]);
});
