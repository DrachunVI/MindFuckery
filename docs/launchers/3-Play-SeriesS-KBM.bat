@echo off
setlocal
title GTA VI - MindFuckery Series S (Keyboard + Mouse)
set "MINDFUCKERY_ROOT=%~dp0"
if "%MINDFUCKERY_ROOT:~-1%"=="\" set "MINDFUCKERY_ROOT=%MINDFUCKERY_ROOT:~0,-1%"

if not exist "%MINDFUCKERY_ROOT%\game-dir.txt" (
    echo ERROR: game-dir.txt not found!
    echo Please run 1-Select-Game-Folder.bat first to choose your GTA VI folder.
    pause
    exit /b 1
)

set /p "MINDFUCKERY_GAME_DIR="<"%MINDFUCKERY_ROOT%\game-dir.txt"
set "MINDFUCKERY_GAME_DIR=%MINDFUCKERY_GAME_DIR:"=%"
if "%MINDFUCKERY_GAME_DIR:~-1%"=="\" set "MINDFUCKERY_GAME_DIR=%MINDFUCKERY_GAME_DIR:~0,-1%"
set "MINDFUCKERY_GAME_EXE=%MINDFUCKERY_GAME_DIR%\game_scarlett_master.exe"

if not exist "%MINDFUCKERY_GAME_EXE%" (
    echo ERROR: game_scarlett_master.exe not found at:
    echo   %MINDFUCKERY_GAME_EXE%
    echo Please re-run 1-Select-Game-Folder.bat and pick the correct folder.
    pause
    exit /b 1
)

if not exist "%MINDFUCKERY_ROOT%\cache" mkdir "%MINDFUCKERY_ROOT%\cache"
if not exist "%MINDFUCKERY_ROOT%\data" mkdir "%MINDFUCKERY_ROOT%\data"
if not exist "%MINDFUCKERY_ROOT%\logs" mkdir "%MINDFUCKERY_ROOT%\logs"
if not exist "%MINDFUCKERY_ROOT%\mods" mkdir "%MINDFUCKERY_ROOT%\mods"

set "MINDFUCKERY_CACHE_DIR=%MINDFUCKERY_ROOT%\cache"
set "MINDFUCKERY_DATA_DIR=%MINDFUCKERY_ROOT%\data"
set "MINDFUCKERY_DLSS_PATH=%MINDFUCKERY_ROOT%\bin\dlss"
set "MINDFUCKERY_FSR_PATH=%MINDFUCKERY_ROOT%\bin\fsr"
set "MINDFUCKERY_SHADER_REPLACE=%MINDFUCKERY_ROOT%\bin\shader-replace"
set "MINDFUCKERY_CONTROLS=mnk"
set "MINDFUCKERY_CONTROLS_INI=%MINDFUCKERY_ROOT%\controls.ini"
set "MINDFUCKERY_PROMPTS=keys"
set "MINDFUCKERY_MOUSE_CAMERA=direct"
set "MINDFUCKERY_KEYBOARD_DRIVING=1"
set "MINDFUCKERY_VEHICLE_AUTO_CENTER=0"
set "MINDFUCKERY_DISPLAY_MODE=borderless"
set "MINDFUCKERY_PRELOAD_THREADS=high"

echo Starting GTA VI - MindFuckery (Series S, Keyboard + Mouse)...
echo Game:     %MINDFUCKERY_GAME_DIR%
echo Mode:     Keyboard + Mouse (PC key prompts, direct 1:1 mouse, keyboard driving)
echo Data:     %MINDFUCKERY_DATA_DIR%
echo Cache:    %MINDFUCKERY_CACHE_DIR%
echo In-game:  F1 = Settings, F3 = Overlay, F7 = 1st-Person, Alt+Enter = Fullscreen
echo.

pushd "%MINDFUCKERY_ROOT%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$log = Join-Path (Join-Path $env:MINDFUCKERY_ROOT 'logs') ('mindfuckery-seriess-kbm-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date)); Write-Host ('Log: ' + $log); & (Join-Path $env:MINDFUCKERY_ROOT 'bin\mindfuckery.exe') run $env:MINDFUCKERY_GAME_EXE --console series-s --execute 2>&1 | Tee-Object -FilePath $log; exit $LASTEXITCODE"
set "RC=%ERRORLEVEL%"
popd
if not "%RC%"=="0" pause
exit /b %RC%