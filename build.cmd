@echo off
setlocal
cd /d "%~dp0"
set "PATH=%CD%\mingw64\bin;%USERPROFILE%\.cargo\bin;%PATH%"
set TAURI_CONFIG={}
set "dest=Relay-Dev.exe"
set "profile=debug"
set "flags="
if /i "%~1"=="main" (
 set "dest=Relay.exe"
 set "profile=release"
 set "flags=--release"
) else if not "%~1"=="" if /i not "%~1"=="dev" exit /b 2
call npm.cmd run ui || exit /b 1
cargo build %flags% --features tauri/custom-protocol || exit /b 1
if not exist WebView2Loader.dll copy /y "target\%profile%\WebView2Loader.dll" WebView2Loader.dll
copy /y "target\%profile%\relay.exe" "%dest%" || (
 echo Could not update %dest%. If running, exit it when ready and rerun this command.
 exit /b 1
)
echo Updated %dest%
