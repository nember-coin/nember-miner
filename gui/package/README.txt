Nember Miner (graphical launcher, beta)
=======================================

Start here:  Nember Miner GUI.exe
  Paste your Nember address, press "Start mining". That is all.
  "Choose for me" picks a working pool. You need no account there.
  "Widget on the desktop" shows the card and the mining in a small window.

The other files:
  nember-miner.exe      the miner itself. The launcher starts it for you.
  start-mining.bat      the classic way, in a black window. Use it if the
                        launcher does not open. It uses the same settings.
  nember-miner.conf     your settings (address, pool, name, GPU load).
                        Created the first time. Not secret.
  nvrtc*.dll            needed by the miner for NVIDIA cards. Keep them.

Updating: unpack the new version into a new folder and open
"Nember Miner GUI.exe". Your last settings are filled in for you.

Only download from https://github.com/nember-coin and compare the SHA256
listed on the release page. The launcher never downloads anything itself.

Guide:  https://nember.org/docs/mining/
Help:   #mining-help on the Nember Discord (link in the launcher's Help)

Mining turns electricity into heat; it is not a way to earn money.

Open source. The launcher (Nember Miner GUI.exe) is MIT licensed,
Copyright (c) 2026 Nember developers. The miner (nember-miner.exe) is
GPL-3.0 (LICENSE) with ethash under Apache-2.0 (LICENSE-ethash.txt).
Libraries inside the launcher: THIRD-PARTY-LICENSES.txt.
