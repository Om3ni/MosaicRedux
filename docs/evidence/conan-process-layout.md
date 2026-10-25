# Evidence: where a Conan install's executables live (2026-10-25)

Method: read-only directory listing (`Get-ChildItem -Recurse -Depth 4 -Filter *.exe`) of
both installs on this machine, plus a read-only process query (`Win32_Process`, names
`ConanSandbox%`). Nothing was started, stopped or changed. Server build `25792439` in both
(build-plan check, 2026-10-18).

## Findings

| # | Finding |
|---|---|
| 1 | **The stub** is `<install>\ConanSandboxServer.exe` (332,648 bytes in both installs). |
| 2 | **The server** is `<install>\ConanSandbox\Binaries\Win64\ConanSandboxServer-Win64-Shipping.exe` (186,939,240 bytes in both installs). |
| 3 | **A third program can run from the install:** `<install>\Engine\Binaries\Win64\CrashReportClient.exe` (25,980,264 bytes). It's Unreal's crash reporter, so it runs after a crash, from the install folder, after the server process is gone. *Verify* when a crash is first observed. |
| 4 | The rest are installers under `<install>\_CommonRedist\` (DirectX, VC++ 2013/2015/2022). They aren't expected to run from the install during operation. |
| 5 | The layout is identical in `C:\Mosaic\ConanExilesDedicatedServer` and in the Funcom DSL install (`…\Downloads\DedicatedServerLauncher\ConanExilesDedicatedServer`). |
| 6 | No `ConanSandbox*` process was running at the time of the listing. |

## Not yet observed

- **That the Shipping process's parent is the stub.** The lifecycle doc states it, and the
  2026-10-17 sampler saw both exit in the same 0.5 s sample
  (`conan-official-launcher-shutdown.md`), but the parent PID wasn't recorded. *Verify* at
  slice 1.3 against a running server.
  - **Updated 2026-10-25:** observed. The server's parent is the stub, and the stub's parent
    is the DSL (`conan-boot-process-facts.md` §1).
- What the server's command line looks like when launched by the DSL, beyond the argument
  family in `conan-official-launcher-shutdown.md` finding 5.
