@echo off
rem Every test in every workspace member. Usage: cargo-test.bat [workspace root]
setlocal
set "ROOT=%~1"
if "%ROOT%"=="" set "ROOT=%~dp0..\.."
cargo test --manifest-path "%ROOT%\Cargo.toml" --workspace
exit /b %errorlevel%
