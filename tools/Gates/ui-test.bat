@echo off
rem The tests of ui/ and of each game's window, on Node's built-in test runner. Usage: ui-test.bat [project root]
py -3 "%~dp0ui-test.py" %*
exit /b %errorlevel%
