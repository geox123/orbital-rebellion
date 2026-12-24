@echo off
setlocal EnableExtensions DisableDelayedExpansion
pushd "%~dp0" || exit /b 1
if not exist "orbital-rebellion-game.exe" (
    echo Extract Compare-Graphics.cmd beside orbital-rebellion-game.exe first.
    popd
    exit /b 1
)
set "ORBITAL_CAPTURE="
set "ORBITAL_MOVIE="
set "ORBITAL_FRAME_TRACE="
set "ORBITAL_CPU_SKIN="
set "ORBITAL_VIEW="
set "ORBITAL_SHOT=paving"
set "ORBITAL_BENCHMARK=1"
set "report=Graphics-report-%RANDOM%-%RANDOM%.txt"
if exist "%report%" goto failed
>"%report%" echo Orbital Rebellion  /  Colonial Courtyard  /  %DATE% %TIME%
if errorlevel 1 goto failed
>>"%report%" echo Both presets follow the same camera path. The first 32 frames warm up the renderer.
>>"%report%" echo Average FPS measures app throughput. Median and p95 are wall times between presents.
>>"%report%" echo The p95 time covers 95 percent of frames. Lower times mean smoother pacing.
>>"%report%" echo STALL_TIMING shows the worst interval, its frame number and the count over 33.33 ms.
>>"%report%" echo Display synchronization can limit the result when present=Fifo.
echo Leave each game window visible. Press Esc to cancel.
for %%P in (high ultra) do (
    echo Running %%P...
    set "ORBITAL_PRESET=%%P"
    >>"%report%" echo.
    ".\orbital-rebellion-game.exe" --sector courtyard --smoke-test-frames 176 >>"%report%" 2>&1
    if errorlevel 1 goto failed
    if not errorlevel 0 goto failed
)
type "%report%"
echo Results saved beside the game in %report%
popd
exit /b 0

:failed
echo Comparison cancelled or incomplete. Check %report% for details.
popd
exit /b 1
