@echo off
rem Export TypeScript from the Rust protocol types into a temporary directory and compare
rem every generated file with the bindings checked into the repository.
setlocal
cd /d "%~dp0..\.." || exit /b 1
py -3 "%~dp0check-bindings.py" %*
exit /b %errorlevel%
