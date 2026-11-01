# Evidence: failed ledger replacement and force attribution (2026-11-01)

Read-only API and code trace before the correction. No live server or induced disk failure
was involved.

- Microsoft's `ReplaceFileW` documentation lists error 1176 with a null backup path as a
  case where the replaced name no longer exists and the replacement keeps its `.new` name.
  Error 1177 can move the old file to a different name. The existing `os::file::replace`
  passes a null backup path. Therefore `Watchkeeper::keep` cannot assume a returned error
  left `ledger.json` unchanged. Source:
  <https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew>.
- `Watchkeeper::keep` updates its in-memory ledger only on success, and leaves the previous
  one in memory on every error. If the target disappeared or moved during a failed replace,
  later decisions can use a ledger different from the one on disk.
- `force_stop` writes `stop.forced` before `TerminateProcess`. If Windows refuses and the
  rollback write also fails, `classify_exit` later uses that field as proof of force. The
  result can say `forced` despite a refused termination request.

The correction must reread the ledger after a failed write, fail closed when it cannot be
read, and distinguish a durable force intent from a confirmed OS call. A simulated file
layout tests the conservative reconciliation; no test claims to induce Windows errors
1176 or 1177, or to prove behavior on a real server.
