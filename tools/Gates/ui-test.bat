@echo off
rem ui/'s tests, on Node's built-in test runner. Usage: ui-test.bat [project root]
py -3 "%~dp0ui-test.py" %*
exit /b %errorlevel%
