@echo off
rem Build VillaWolf-Setup.exe: the program and the Finale reader in one file. Run tools\denigma\build.cmd first.
setlocal
cd /d "%~dp0..\.."
cargo build --release --locked || exit /b 1
if not exist target\release\denigma.exe (echo Run tools\denigma\build.cmd first. & exit /b 1)
cd packaging\windows
cargo build --release --locked --target-dir ..\..\target\setup || exit /b 1
echo target\setup\release\villawolf-setup.exe
