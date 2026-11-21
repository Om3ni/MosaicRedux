@echo off
rem Every gate, cheapest first, one exit code. A gate that exits 77 doesn't exist yet in
rem the build plan: it is listed as NOT RUN and never counted as passing.
setlocal
cd /d "%~dp0.." || exit /b 1
set "NOT_RUN="

call :gate "%~dp0Gates\check-layers.bat" || exit /b 1
call :gate "%~dp0Gates\check-helpers.bat" || exit /b 1
call :gate "%~dp0Gates\check-bindings.bat" || exit /b 1
call :gate py -3 "%~dp0Gates\tests\test-gates.py" || exit /b 1
call :gate "%~dp0Gates\clippy.bat" || exit /b 1
call :gate "%~dp0Gates\cargo-test.bat" || exit /b 1
call :gate "%~dp0Gates\svelte-check.bat" || exit /b 1
call :gate "%~dp0Gates\ui-test.bat" || exit /b 1
call :gate py -3 "%~dp0Gates\tests\test-toolchain-gates.py" || exit /b 1

if defined NOT_RUN (
  echo gate: every present gate passed. NOT RUN:%NOT_RUN%
  exit /b 0
)
echo gate: PASS
exit /b 0

:gate
call %*
rem Not "RC": Windows build tools read RC as the resource compiler to run (tauri-winres does).
set "GATE_EXIT=%errorlevel%"
if "%GATE_EXIT%"=="77" (
  set "NOT_RUN=%NOT_RUN% %~n1"
  exit /b 0
)
exit /b %GATE_EXIT%
