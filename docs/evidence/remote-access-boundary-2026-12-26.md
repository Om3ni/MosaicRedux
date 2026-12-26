# Evidence: what a restricted Windows account could reach (2026-12-26)

Read-only checks for `docs/design/remote-access.md`, made after an outside review of it. No server ran
and nothing was changed.

1. **Every signed-in Windows account can change the server folders on this PC.** `icacls` on
   `C:\Mosaic`, `C:\Mosaic\Dev-Server`, its `Saved` and its `Config\WindowsServer` shows the same
   inherited entries: `Users` read, `Authenticated Users` **modify**. That covers the saves, the mods,
   the inis (which hold `RconPassword` and `AdminPassword`) and any program kept there. So a separate
   account for the Gangway protects none of it by itself. Whether a service's own account counts as
   `Authenticated Users` is *verify*. The live server's folders haven't been looked at.
2. **A program connecting to an Overwatch's pipe doesn't check who is answering.**
   `core/src/conduit/client.rs` opens the pipe by name and starts the handshake, and nothing in the repo
   asks for the pipe server's process or account. The Overwatch refuses to share a name already taken
   (`manager-pipe-security.md` §8), but while no Overwatch runs, another account's program could take the
   name first and answer the window. Read from the code, not tried.
3. **Write access to a pipe can include the right to create it.** Microsoft's older documentation says
   `FILE_APPEND_DATA` and `FILE_CREATE_PIPE_INSTANCE` are the same right, so `FILE_GENERIC_WRITE` grants
   both, and advises granting the individual rights. Taken from a search summary of Microsoft's "Named
   Pipe Security and Access Rights" page, not tried here.
