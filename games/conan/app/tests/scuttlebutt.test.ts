import assert from "node:assert/strict";
import { test } from "node:test";

import { totText } from "../src/scuttlebutt.ts";

test("a player's message names them; ToT's own notices are set apart", () => {
  const text = totText({
    kind: "read",
    folder: "C:\\x\\D101BC41",
    channels: [
      {
        channel: "52",
        written_at: "2026-12-23T11:12:41Z",
        earlier: 0,
        messages: [
          { from: null, text: "Someone joined the server" },
          { from: "Someone", text: "HOLLLLLA" },
        ],
      },
    ],
  });
  assert.equal(text, "· Someone joined the server\nSomeone: HOLLLLLA");
});

test("older messages left out are counted, and several channels are named", () => {
  const channel = (name: string, earlier: number) => ({ channel: name, written_at: "", earlier, messages: [{ from: "A", text: "hi" }] });
  assert.equal(
    totText({ kind: "read", folder: "", channels: [channel("1", 3), channel("2", 1)] }),
    "Channel 1\n(3 older messages not shown)\nA: hi\n\nChannel 2\n(1 older message not shown)\nA: hi",
  );
});

test("a file that can't be read says so and why, never as an empty chat", () => {
  const text = totText({ kind: "unreadable", file: "C:\\x\\Channel_0_52.sav", why: "a FloatProperty, which isn't read" });
  assert.match(text, /can't be read/);
  assert.match(text, /FloatProperty/);
  assert.notEqual(totText({ kind: "absent" }), "");
});
