// ToT Chat as the Logs screen's Chat view shows it, apart from the server log's chat (the user,
// 2026-12-23: "with a clear separation"). The Overwatch reads ToT's file (`scuttlebutt.rs`); this
// only lays out what it sent. ToT keeps no time for a message, so none is shown.

import type { TotChat } from "../../bindings/TotChat";

/** The pane's text: each channel's messages, oldest first, a notice set apart from what a player said. */
export function totText(chat: TotChat): string {
  switch (chat.kind) {
    case "absent":
      return "ToT Chat has written nothing on this install: ToT isn't loaded, or no one has used it yet.";
    case "unreadable":
      return `ToT Chat's file can't be read, so its chat isn't shown.\n${chat.why}\n${chat.file}`;
    case "read": {
      if (chat.channels.length === 0) return "ToT Chat's cache holds no channel.";
      const many = chat.channels.length > 1;
      return chat.channels
        .map((channel) => {
          const lines: string[] = [];
          if (many) lines.push(`Channel ${channel.channel}`);
          if (channel.earlier > 0) lines.push(`(${channel.earlier} older ${channel.earlier === 1 ? "message" : "messages"} not shown)`);
          for (const message of channel.messages) lines.push(message.from === null ? `· ${message.text}` : `${message.from}: ${message.text}`);
          if (channel.messages.length === 0) lines.push("No messages yet.");
          return lines.join("\n");
        })
        .join("\n\n");
    }
  }
}
