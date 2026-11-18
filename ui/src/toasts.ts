// The window's toasts: short notes of what just happened, said once. Success and information
// fade by themselves; a warning or a failure stays until it's dismissed, so nothing that went
// wrong is gone before it's read. The fading is a display clock, never a decision (`CLAUDE.md` §2).

import { writable, type Readable } from "svelte/store";

import type { ToastTone } from "./theme/tones.ts";

export type Toast = { id: number; tone: ToastTone; text: string };

/** How long a toast that fades stays, in milliseconds. */
export const FADES_AFTER_MS = 4000;

export type Toasts = Readable<Toast[]> & {
  say(tone: ToastTone, text: string): number;
  dismiss(id: number): void;
};

/** `later` schedules a toast's fading: the browser's timer, or a test's. */
export function createToasts(later: (run: () => void, ms: number) => void = (run, ms) => void setTimeout(run, ms)): Toasts {
  const { subscribe, update } = writable<Toast[]>([]);
  let next = 1;
  const dismiss = (id: number) => update((shown) => shown.filter((toast) => toast.id !== id));
  return {
    subscribe,
    dismiss,
    say(tone, text) {
      const id = next++;
      update((shown) => [...shown, { id, tone, text }]);
      if (tone === "ok" || tone === "info") later(() => dismiss(id), FADES_AFTER_MS);
      return id;
    },
  };
}

/** The window's toasts, which `run` and the `Toasts` component share. */
export const toasts = createToasts();
