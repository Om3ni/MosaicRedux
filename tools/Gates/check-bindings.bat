@echo off
rem The protocol types and generated bindings arrive in slice 2.2. Until then this gate
rem exits 77, which gate.bat reports as NOT RUN, never as passing.
echo check-bindings: NOT RUN - protocol generator does not exist before slice 2.2
exit /b 77
