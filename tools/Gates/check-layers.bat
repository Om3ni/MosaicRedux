@echo off
py -3 "%~dp0check-layers.py" %*
exit /b %errorlevel%
