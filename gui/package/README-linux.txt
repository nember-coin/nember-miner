Nember Miner (graphical launcher, beta)
=======================================

Start here:  ./nember-miner-gui   (in the unpacked folder)
  Paste your Nember address, press "Start mining". That is all.
  "Choose for me" picks a working pool. You need no account there.
  "Widget on the desktop" shows the card and the mining in a small window.

The other files:
  nember-miner          the miner itself. The launcher starts it for you.
  start-mining.sh       the classic way, in a terminal. Use it if the
                        launcher does not open. It uses the same settings.
  nember-miner.conf     your settings (address, pool, name, GPU load).
                        Created the first time. Not secret.

If the window does not open, start it from a terminal and read the message.
On Debian and Ubuntu with X11 this library may be missing:
  sudo apt install libxkbcommon-x11-0
The NVIDIA driver must be installed. The program does not keep the computer
awake and does not start with the system.

Updating: unpack the new version into a new folder and start
./nember-miner-gui there. Your last settings are filled in for you.

Only download from https://github.com/nember-coin and compare the SHA256
listed on the release page. The launcher never downloads anything itself.

What goes online:
  The pool sees your Nember address, the computer name you entered, your IP
  address and when the card mines. To see which pools answer, the launcher
  also contacts other pools in its list; they see your IP address.
  nember.org (new version?) and explorer.nember.org (numbers of the network,
  and with the Nember solo pool the blocks of your address) see your IP
  address and the launcher's version.
  Readings of your home, if you use them, are not sent to us or to a pool.
  They are asked for only at the addresses you entered.

Guide:  https://nember.org/docs/mining/
Help:   #mining-help on the Nember Discord (link in the launcher's Help)

Mining turns electricity into heat; it is not a way to earn money.

Open source. The launcher (nember-miner-gui) is MIT licensed,
Copyright (c) 2026 Nember developers. The miner (nember-miner) is
GPL-3.0 (LICENSE) with ethash under Apache-2.0 (LICENSE-ethash.txt).
Libraries inside the launcher: THIRD-PARTY-LICENSES.txt.
You may change and share it under these licenses. Please give a changed
version a name of its own. The signature on a release confirms only the files
that the Nember project published, not changed copies.

Nember is an independent project, not affiliated with or endorsed by
Home Assistant or evcc.
