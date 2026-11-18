@echo off
rem Every test in every workspace member. Usage: cargo-test.bat [workspace root]
rem First under cargo; then every test marked #[ignore], directly, outside cargo's own job
rem (outside-cargo.py): an Overwatch starts a server only outside any job that could end it.
setlocal
set "ROOT=%~1"
if "%ROOT%"=="" set "ROOT=%~dp0..\.."
cargo test --manifest-path "%ROOT%\Cargo.toml" --workspace
if errorlevel 1 exit /b %errorlevel%
py -3 "%~dp0outside-cargo.py" "%ROOT%"
exit /b %errorlevel%
