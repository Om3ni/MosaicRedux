// The tones the shared look speaks in. Plain types, so code that runs outside the styling (the
// toast store, the tests) can name a tone without loading a stylesheet.

/** A pill's tones: the state colours, and `quiet` for a state with nothing to say. */
export type Tone = "ok" | "warn" | "danger" | "info" | "quiet";

export type ToastTone = "ok" | "info" | "warn" | "danger";
