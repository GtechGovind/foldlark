@echo off
rem Lets folders, drives and Win+E open again in whatever opened them before Foldlark took over.
rem Works without the app. Changes only what the app wrote, and only for the signed-in user.
rem Tests give another place in the registry than HKCU.
setlocal
set "ROOT=%~1"
if "%ROOT%"=="" set "ROOT=HKCU"
set "CLASSES=%ROOT%\Software\Classes"
set "BEFORE=%ROOT%\Software\Foldlark\Before"

call :give "Directory\shell\open" "Directory\shell"
call :give "Directory\shell\explore"
call :give "Drive\shell\open" "Drive\shell"
call :give "Drive\shell\explore"
call :give "CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow"
reg delete "%BEFORE%" /f >nul 2>&1

rem The choice of AutoPlay that starts the app when a camera is plugged in.
set "AUTOPLAY=%ROOT%\Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers"
reg delete "%AUTOPLAY%\Handlers\FoldlarkImport" /f >nul 2>&1
for %%E in (ShowPicturesOnArrival CameraMemoryOnArrival) do (
    reg delete "%AUTOPLAY%\EventHandlers\%%E" /v FoldlarkImport /f >nul 2>&1
)
reg delete "%AUTOPLAY%\EventHandlers\WPD\Source\{EF2107D5-A52A-4243-A26B-62D4176D7603}" /v FoldlarkImport /f >nul 2>&1

if "%~1"=="" (
    echo Folders open again as before. If one does not, sign out of Windows and in again.
    pause
)
exit /b 0

:give
rem %1 is the way to open a folder. %2 is the key that says which way a double-click uses.
reg query "%CLASSES%\%~1\command" /ve 2>nul | findstr /i /c:"\Foldlark.exe" >nul || exit /b 0
reg query "%BEFORE%\%~1" >nul 2>&1
if errorlevel 1 (
    reg delete "%CLASSES%\%~1" /f >nul
) else (
    reg delete "%CLASSES%\%~1\command" /ve /f >nul 2>&1
    reg delete "%CLASSES%\%~1\command" /v DelegateExecute /f >nul 2>&1
    reg delete "%CLASSES%\%~1" /v ProgrammaticAccessOnly /f >nul 2>&1
    reg query "%BEFORE%\%~1\command" >nul 2>&1 || reg delete "%CLASSES%\%~1\command" /f >nul 2>&1
    reg copy "%BEFORE%\%~1" "%CLASSES%\%~1" /s /f >nul
)
if "%~2"=="" exit /b 0
reg delete "%CLASSES%\%~2" /ve /f >nul 2>&1
reg query "%BEFORE%\%~2" >nul 2>&1 && reg copy "%BEFORE%\%~2" "%CLASSES%\%~2" /f >nul
exit /b 0
