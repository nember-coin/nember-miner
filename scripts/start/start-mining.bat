@echo off
setlocal EnableExtensions EnableDelayedExpansion
rem Nember: start mining with your own address.
rem The first run asks for your address and pool and saves them in
rem nember-miner.conf next to this file. Later runs start right away.
rem Run "start-mining.bat setup" to change the saved values.

cd /d "%~dp0"
title Nember miner
set "CONF=nember-miner.conf"
set "ADDRESS="
set "POOL="
set "WORKER="
set "TRIES=0"

if exist "%CONF%" if /i not "%~1"=="setup" (
  for /f "usebackq eol=# tokens=1,* delims==" %%a in ("%CONF%") do (
    if /i "%%a"=="ADDRESS" set "ADDRESS=%%b"
    if /i "%%a"=="POOL" set "POOL=%%b"
    if /i "%%a"=="WORKER" set "WORKER=%%b"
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
if not defined WORKER goto save
set "WORKER=!WORKER: =!"
echo %WORKER%| findstr /r /x /c:"[0-9A-Za-z_-]*" >nul || set "WORKER="

:save

(
  echo # Nember miner settings. Delete this file or run "start-mining.bat setup" to change them.
  echo ADDRESS=!ADDRESS!
  echo POOL=!POOL!
  echo WORKER=!WORKER!
) > "%CONF%"
echo.
echo  Saved to %CONF%.

:run
if not exist "%~dp0nember-miner.exe" (
  echo  nember-miner.exe was not found next to this file.
  echo  Keep start-mining.bat in the same folder as the miner.
  pause
  exit /b 1
)
set "LOGIN=!ADDRESS!"
if defined WORKER set "LOGIN=!ADDRESS!.!WORKER!"
echo.
echo  Mining to !ADDRESS!
echo  Pool     !POOL!
echo  Press Ctrl+C to stop.
echo.
rem No -U or -G: NVIDIA cards mine with CUDA, AMD cards with OpenCL (beta).
rem AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them.
set "GPU_MAX_ALLOC_PERCENT=100"
set "GPU_SINGLE_ALLOC_PERCENT=100"
set "GPU_FORCE_64BIT_PTR=1"
"%~dp0nember-miner.exe" -P stratum+tcp://!LOGIN!@!POOL!
echo.
echo  The miner stopped. To change the address or pool, run: start-mining.bat setup
pause
exit /b 0

:give_up
echo  No valid answer after 5 tries. Nothing was saved.
pause
exit /b 1
