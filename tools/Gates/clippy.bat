@echo off
rem Clippy across every workspace target, warnings denied. Lint levels live in Cargo.toml
rem [workspace.lints] and clippy.toml. Usage: clippy.bat [workspace root]
setlocal
set "ROOT=%~1"
if "%ROOT%"=="" set "ROOT=%~dp0..\.."
cargo clippy --manifest-path "%ROOT%\Cargo.toml" --workspace --all-targets -- -D warnings
exit /b %errorlevel%
