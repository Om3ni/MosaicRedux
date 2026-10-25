@echo off
rem Strict TypeScript and Svelte diagnostics from the root tsconfig.json; warnings fail.
rem Usage: svelte-check.bat [project root] [extra svelte-check options]
setlocal
set "BIN=%~dp0..\..\node_modules\.bin\svelte-check.cmd"
if not exist "%BIN%" (
  echo svelte-check: NOT RUN - run npm install first
  exit /b 1
)
set "ROOT=%~1"
if "%ROOT%"=="" set "ROOT=%~dp0..\.."
call "%BIN%" --workspace "%ROOT%" --tsconfig "%ROOT%\tsconfig.json" --fail-on-warnings %2 %3
exit /b %errorlevel%
