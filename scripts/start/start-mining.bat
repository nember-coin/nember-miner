@echo off
rem The folder is read before ! gets its special meaning, so its name may have one.
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem Nember: start mining with your own address.
rem The first run asks for your address and pool and saves them in
rem nember-miner.conf next to this file. Later runs start right away.
rem GPU load below 100% runs the card part of the time: less heat and noise.
rem Run "start-mining.bat setup" to change the saved values.

title Nember miner
set "CONF=nember-miner.conf"
set "ADDRESS="
set "POOL="
set "WORKER="
set "LOAD="
set "TRIES=0"

if exist "%CONF%" if /i not "%~1"=="setup" (
  for /f "usebackq eol=# tokens=1,* delims==" %%a in ("%CONF%") do (
    if /i "%%a"=="ADDRESS" set "ADDRESS=%%b"
    if /i "%%a"=="POOL" set "POOL=%%b"
    if /i "%%a"=="WORKER" set "WORKER=%%b"
    if /i "%%a"=="LOAD" set "LOAD=%%b"
  )
)

if not defined ADDRESS goto setup
if not defined POOL goto setup
goto run

:setup
echo.
echo  Nember miner setup
echo  ------------------
echo  Your Nember address is where every block reward goes.
echo  Open the Nember wallet, go to Receive and copy an address.
echo  Testnet addresses start with T, mainnet addresses with N.
echo.

:ask_address
set /a TRIES+=1
if !TRIES! gtr 5 goto give_up
set "ADDRESS="
set /p "ADDRESS= Your address: "
if not defined ADDRESS goto ask_address
set "ADDRESS=!ADDRESS: =!"
echo %ADDRESS%| findstr /r /x /c:"[TN][1-9A-HJ-NP-Za-km-z]*" >nul || (
  echo  That does not look like a Nember address. Try again.
  goto ask_address
)
if "!ADDRESS:~33,1!"=="" (
  echo  That address is too short. Try again.
  goto ask_address
)
if not "!ADDRESS:~34,1!"=="" (
  echo  That address is too long. Try again.
  goto ask_address
)

echo.
set "TRIES=0"
echo  The pool is a server address with a port, for example pool.nember.org:6364
echo  (the public solo pool) or 192.168.1.10:6364 for your own node and solo pool.
:ask_pool
set /a TRIES+=1
if !TRIES! gtr 5 goto give_up
set "POOL="
set /p "POOL= Pool (host:port): "
if not defined POOL goto ask_pool
set "POOL=!POOL: =!"
set "POOL=!POOL:stratum+tcp://=!"
echo %POOL%| findstr /r /x /c:"[0-9A-Za-z.-]*:[0-9][0-9]*" >nul || (
  echo  Use host:port, for example pool.nember.org:6364. Try again.
  goto ask_pool
)

echo.
set "WORKER="
set /p "WORKER= Name for this computer (optional, Enter to skip): "
if not defined WORKER goto ask_load
set "WORKER=!WORKER: =!"
echo %WORKER%| findstr /r /x /c:"[0-9A-Za-z_-]*" >nul || set "WORKER="

:ask_load
echo.
echo  GPU load: 100 runs the card all the time. Lower values (for example 70)
echo  run it part of the time: less hashrate, heat and noise.
set "LOAD="
set /p "LOAD= GPU load %% (10-100, Enter = 100): "
if defined LOAD set "LOAD=!LOAD: =!"
if defined LOAD set "LOAD=!LOAD:%%=!"
call :check_load

:save

(
  echo # Nember miner settings. Delete this file or run "start-mining.bat setup" to change them.
  echo ADDRESS=!ADDRESS!
  echo POOL=!POOL!
  echo WORKER=!WORKER!
  echo LOAD=!LOAD!
) > "%CONF%"
echo.
echo  Saved to %CONF%.

:run
if not exist "nember-miner.exe" (
  echo  nember-miner.exe was not found next to this file.
  echo  Keep start-mining.bat in the same folder as the miner.
  pause
  exit /b 1
)
set "LOGIN=!ADDRESS!"
if defined WORKER set "LOGIN=!ADDRESS!.!WORKER!"
call :check_load
set "EXTRA="
if !LOAD! lss 100 set "EXTRA=--gpu-load !LOAD!"
echo.
echo  Mining to !ADDRESS!
echo  Pool     !POOL!
echo  GPU load !LOAD!%%
echo  Press Ctrl+C to stop.
echo.
rem No -U or -G: NVIDIA cards mine with CUDA, AMD cards with OpenCL (beta).
rem AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them.
set "GPU_MAX_ALLOC_PERCENT=100"
set "GPU_SINGLE_ALLOC_PERCENT=100"
set "GPU_FORCE_64BIT_PTR=1"
.\nember-miner.exe -P stratum+tcp://!LOGIN!@!POOL! !EXTRA!
echo.
echo  The miner stopped. To change the address, pool or GPU load, run: start-mining.bat setup
pause
exit /b 0

:check_load
rem GPU load: whole number 10..100, anything else (or none, as in older files) means 100
set "LOADOK="
if defined LOAD echo !LOAD!| findstr /r /x /c:"[1-9][0-9]*" >nul && if "!LOAD:~3,1!"=="" set "LOADOK=1"
if defined LOADOK (
  set /a "LOADN=!LOAD!"
  if !LOADN! lss 10 set "LOADOK="
  if !LOADN! gtr 100 set "LOADOK="
)
if not defined LOADOK set "LOAD=100"
exit /b 0

:give_up
echo  No valid answer after 5 tries. Nothing was saved.
pause
exit /b 1
