// `run`: the one way a control asks the Overwatch for something (`gui-plumbing.md` §5). It awaits
// the call, says the Overwatch's typed error as it worded it, and says success only once the
// Overwatch has answered (`CLAUDE.md`: no success before it's confirmed). It replaces the old app's
// copied try/catch-and-toast blocks.

import { isConduitError } from "./client.ts";
import { toasts, type Toasts } from "./toasts.ts";

export type Said = {
  /** What to say once the Overwatch has accepted the request. A long operation's own outcome
   * arrives later, as its `op_done`; this only says it was taken. */
  ok?: string;
};

/** Runs `work`, a call to the Overwatch. Its typed error is shown with the Overwatch's message and
 * the result is `undefined`; anything else is a defect in this window, shown and rethrown. */
export async function run<T>(work: () => Promise<T>, said: Said = {}, shown: Toasts = toasts): Promise<T | undefined> {
  let result: T;
  try {
    result = await work();
  } catch (failure) {
    if (isConduitError(failure)) {
      shown.say("danger", failure.message);
      return undefined;
    }
    shown.say("danger", `This window failed unexpectedly: ${String(failure)}`);
    throw failure;
  }
  if (said.ok !== undefined) shown.say("ok", said.ok);
  return result;
}
