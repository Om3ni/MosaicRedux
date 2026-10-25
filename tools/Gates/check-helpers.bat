@echo off
py -3 "%~dp0check-helpers.py" %*
exit /b %errorlevel%
