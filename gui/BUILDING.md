# Nember Miner (graphical launcher): how it is built and tested

`Nember Miner GUI.exe` is a small window around `nember-miner.exe`. It does not mine
by itself and does not change the miner. The classic `nember-miner.exe` and
`start-mining.bat` keep working exactly as before; both read and write the same
`nember-miner.conf`.

Status: **beta** (`0.3.0-beta`). English texts are reviewed; the other
languages are marked "beta" until a native speaker has checked them.

## What it does

- Address, pool, computer name and GPU load, checked the same way as in
  `start-mining.bat` (the address checksum is verified, so a typo is caught).
- Start / Stop. It starts the miner with the same command line as the `.bat`,
  plus `--api-bind 127.0.0.1:-PORT` (local and read-only), `--nocolor` and
  `--no-update-check`.
- Status from the miner's local API every 2 s: speed, temperature, power,
  accepted / rejected shares, one row per card when there are several.
- Miner log (page Card): the miner's own log lines (last 1000).
  The two lines the miner writes each time
  the launcher asks for its status ("New API session from 127.0.0.1",
  "miner_getstatdetail requested") are left out; any other API line is kept.
  The status lines leave out each card's sensors (`67C 69%`), which the window
  already shows in its own box.
  "Copy log" copies them
  with your address shortened, so it can be pasted into `#mining-help`.
- Heat guard: the miner is started with `--tstop 85 --tstart 70`, so it pauses a
  card at 85 °C and mines again at 70 °C (also in the classic window). The
  launcher learns about it from the API (`"pause_reason": "Overheating"`), not by
  guessing: the card number turns red, the status says the card is too hot, a
  note gives what to check (fans, dust, air, lower load), the log gets a line,
  and after it cooled a note says how many times it happened since Start. The
  temperature is the driver's own sensor (NVML / ADL), the same one nvidia-smi
  shows; a card without a sensor (0) never raises the alarm. Fake miner: `hot`.
- "Classic miner window": runs the miner in its normal console window instead.
- If the miner stops by itself it is started again after 15 s, 1, 5 and 30 minutes
  (`src/guard.rs`). When it falls a fifth time within 6 hours and had not mined for 10 minutes,
  the launcher gives up and says so; one that does mine in between is started again every
  30 minutes. The same goes for a miner that runs but for 10 minutes gives no status, or is
  connected and calculates nothing without a reason. A pool that sends no work for 15 minutes
  is changed; if the next one is silent too, the wait doubles, up to an hour. The time the
  computer slept does not count. Fake miner: `crash`, `mute`, `zero`, `frozen`, `notemp`.
  Known errors (no card, old driver, not enough memory, no network, address
  refused) show a short hint and a link to the FAQ.
- When the launcher closes, the miner closes too (a Windows job object), even
  if the launcher is killed.
- Only one launcher can run at a time.
- "Start with Windows and begin mining": one value under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, removed when unticked.
  It starts the launcher minimized with `--autostart`.
- Version notice from `https://nember.org/miner-version.json` at start and every
  6 hours: up to date, new version (yellow) or important update (red). It only
  opens the release page in the browser. It never downloads or installs anything.
  Only the version numbers and `important` are read from the file: the link and the
  words are built in, so `url`, `gui_url` and `important_note` matter to older versions only.
- "NEMB on your address": the coins on the address now, from
  `https://explorer.nember.org/api/address/<address>`, asked at the same moments as
  "Blocks found" below, but with any pool. Never rounded up. Coins a pool still
  keeps are not among them, and no value in money is shown.
- "Log" is a page of its own. A page that goes on below the window fades out at its
  lower edge, has a scroll bar that is always seen, and until it is scrolled a
  button says "More below".
- "Blocks found": how many blocks in the chain paid this address, from
  `https://explorer.nember.org/api/mined/<address>` (public, read-only; only the
  address is sent, and it is public anyway). Asked once when a valid address is
  entered, right after Start and every 2 minutes while mining (after an error 1, 2, 5, 10
  and then every 30 minutes, as with every question to Nember's servers); never while
  stopped. Shown only for a main-network address on the Nember solo pool, because
  that pool pays each block straight to the miner's address; another pool may
  pay later in a normal transaction. It is the same number as "Blocks found" on
  the explorer's address page and the "Mined" entries for that address in the
  wallet. "(n this session)" counts from the last Start (an automatic restart
  after a crash keeps counting) and never goes below zero after a chain
  reorganisation. A new block is marked "Block found! #height" for 10 minutes
  (a still amber border, nothing blinks); if a reorganisation takes it away,
  the mark goes too. When the explorer cannot be reached, the last number
  stays, greyed out, with its age in the tooltip. Help explains why a wallet
  can show another number (other addresses, still syncing, immature for 100
  blocks, a block that lost the race is counted nowhere).
- The window is fitted to the screen at start: a saved or default height that
  is taller than the screen above the task bar is made shorter.
- Pools (`src/pools.rs`): "Choose for me" (shared or solo), "I choose" (the
  list) or "My own pool". The addresses are built in; a new pool needs a new
  release. `https://nember.org/miner-pools.json` may only correct a fee, take a
  pool out of "Choose for me" or switch it off
  (`{"pools":{"kobold":{"fee":1.0,"auto":false,"off":false}}}`); without the file
  the built-in values hold. "Choose for me" takes the lowest fee among pools that
  answer and find at most 33 % of the blocks (day and week, from the explorer's
  `/api/network`), and keeps the last pool while its fee is within 0.5 points.
  It never moves a running miner for a better fee.
- Is the pool alive: a TCP connection and a stratum `mining.subscribe`, without an
  address, every 5 minutes (15 while mining). Contacted are the best four for
  "Choose for me", the shown list for "I choose", none for "My own pool". These
  pools see the computer's IP address, as any pool does.
- Backup pools: up to two of the same kind are given to the miner as further
  `-P` with `--farm-retries 3 --failover-timeout 30`; the miner changes over by
  itself. A pool that stays connected but sends no work for 15 minutes is
  avoided for 30 minutes and the miner is started again.
- The average NEMB a day (shared) or time per block (solo) comes from the card's
  last measured speed, the network speed and the pool's fee.
- Pages (`src/pages.rs`, not released yet): Today, When, Card, Pool, History, Settings and
  Help. The menu is at the top when the names of the pages fit there in the chosen language,
  otherwise at the bottom. The light or dark look is chosen with the button at the top right
  or in Settings (`light` in `nember-miner-gui.conf`; `src/theme.rs` has every colour). A page
  only draws and notes what was clicked; `App::act` in `main.rs` does it after the frame.
  Without a saved address the first page asks for it. A settings file from before the pages
  opens the window at 1160 x 760 once (`layout` in `nember-miner-gui.conf`).
- Look (`src/ring.rs`, `src/look.rs`, `src/chart.rs`, `src/icons.rs`): the day is a ring of
  96 heatsink fins, one for each quarter of an hour, midnight at the top. Hours worked glow,
  a lower fin is planned, a short grey one is rest. Hours are chosen by clicking or dragging
  over the ring, or with the arrow keys and the space bar; on Today only hours still ahead.
  With readings from the home the hours are not known before, so none are drawn as planned.
  Nothing moves, so nothing is redrawn for looks. The address, pool and load are locked while
  mining; the hours are not.
- History (`src/history.rs`): `history.toml` in `%APPDATA%\Nember Miner`, 60 days: seconds
  worked in each quarter of an hour, the energy the card itself reported, shares, and what
  started or stopped. No address is in it and it is sent nowhere. Saved every 5 minutes, at
  every event and on closing. A break of more than 10 s (the computer slept) is not counted
  as work. A file that cannot be read is renamed to `history.unreadable`, not written over.
  The temperature line covers three hours and is kept in memory only.
- When to mine (not released yet; `src/schedule.rs` the rules, `src/ring.rs` the ring):
  "Always", as before, or "At set hours": a week of 7 × 24 hours by the computer's
  clock. Outside the hours the miner is ended, not paused, and started again at the
  next hour; the window says "Resting" and when mining starts. Start and Stop belong to
  the user: nothing starts before Start (or "Start with Windows") or after Stop, and
  after an error that a restart cannot cure nothing is tried again at the next hour.
  "Mine now for 1 hour" works outside the hours. A card that was too hot when the
  rest began stays off for at least 5 minutes. Shares and running time add up over the
  rests. While the card mines, Windows is asked not to go to sleep (the
  screen may); while it rests it may sleep, and the hour is read again after waking.
  Closing the window then asks first. The classic window cannot be used with set hours.
  Test clock (test build only): `NEMBER_GUI_TEST_CLOCK="0 21 12"` starts on Monday at 21
  and makes an hour 12 seconds long.
- Readings of the home (`src/readings.rs`, optional): mine on spare solar power, while the
  electricity price is within a limit, or while the user's own switch is on; and rest
  when the room is warmer than a limit, whatever the choice. The sensors are read every
  30 s, only with `GET`. The rules are in `src/heater.rs`, without network or window, so
  the tests can run whole days. A missing, unknown or old reading means the card rests,
  and the window names the sensor. The card's own power counts as free solar power, or it
  would switch itself off. With a home battery, choose its sensor too.
  Each reading has a source of its own, chosen by the user: a sensor of Home Assistant
  (`src/homeassistant.rs`), evcc (`GET /api/state`, no key), or any address that answers with
  a number or JSON (`src/web.rs`; the user picks the value). The program has no source of
  prices built in and recommends none. The address of a price is entered on the
  When page, with the steps to find one; so are the
  meter for solar power and the room thermometer. All readings are also in the settings, under
  "Extra devices", closed until one is in use. Addresses with a password are not supported yet.
  An address gives no time with its value, so a value that stays exactly the same is taken as
  old after 5 minutes for power (a battery at 0: 12 hours), 3 hours for the room and 4 days
  for a price. A thermometer that shows only whole degrees may stand still that long in an even
  room: then the card rests until the number changes.
  A switch never grows old, so a stuck one is noticed by the time: after 12 hours of work (the
  user chooses 1 to 24) without the switch having been off, the card rests until it has been off
  once, for at least one reading (30 s). Pressing Start, or starting the program again, counts
  from the beginning.
- Safety notice: what needs a reading does not start the card before the user has confirmed the
  notice on the When page once (`safety_read`). With set hours it is shown but stops nothing, as
  they were in use before it. It stays readable at the bottom of the page.
  `tools/fake-home.py` is a pretend home for trying the window by hand; `NEMBER_GUI_TEST_HOME="address key"` fills in the two fields (test build only).
- Widget (`src/widget.rs`): a second small window without a frame, drawn again only
  when a number changes. It keeps running while the main window is minimized.
- Links open only NVIDIA's driver page (exact address), nember.org, explorer.nember.org, github.com/nember-coin, the
  Nember Discord invite and the listed pools' own pages.
- It never shows a price of the coin, a value in money or a profit estimate. The only
  price in the window is the electricity price from the source the user chose.

Settings stay next to the `.exe` (or in `%APPDATA%\Nember Miner` if that folder
is read-only): `nember-miner.conf` (shared with the `.bat`) and
`nember-miner-gui.conf` (language, window size, classic window, hours, widget).

A copy of the last settings is kept in `%APPDATA%\Nember Miner`
(`last-used.conf`, `last-used-gui.conf`). A new version unpacked into a new
folder is filled in from it, writes it into the new folder (so
`start-mining.bat` there uses it too) and shows "Filled in from the settings
you used last. Check that the address is yours." The copy is only used when its
address checksum is valid. If "Start with Windows" still starts a launcher in
another folder, a bar asks which one it should be; when that other launcher is
gone, the entry is pointed at the one that was opened.

## Languages

Texts are in `lang/<code>.toml`: `en`, `et`, `ru`, `de`, `uk`, `pl`, `es`, `fr`.
The first start is in English on every computer; the first page and Settings offer
the others, and the choice is saved.
They are built into the `.exe`. A file `lang/<code>.toml` next to the `.exe`
overrides the built-in one, so a translator can test a fix without building.

To add a language: copy `lang/en.toml`, translate the values (keep the
`{placeholders}`), add it to `LANGS` in `src/i18n.rs` with `reviewed: false` (shown as "beta"
until a native speaker has checked it), run the tests.
The tests check that every language has every key and placeholder, and that no
text speaks about money or profit.

Before a release, check the texts with a spelling and grammar tool (LanguageTool;
Vabamorf for Estonian) and translate them back into English with a local
translation model. This finds typos and wrong meanings, but does not replace a
native speaker, so such a language stays "beta".

## Tools (pinned)

| Tool | Version |
| --- | --- |
| Docker base image | `rust:1.100.1-slim-trixie@sha256:391b75c3…a578` (Debian 13) |
| Rust | 1.100.1 (`rust-toolchain.toml`) |
| MinGW-w64 GCC | 14 (Debian `gcc-mingw-w64-x86-64`) |
| eframe / egui | 0.38.0 (OpenGL through `glow`) |
| Other crates | locked in `Cargo.lock` |

Fonts: Inter and Space Grotesk (SIL Open Font License, see `assets/LICENSE-*`).
Icon: the Nember B1 coin. Menu icons: Lucide (ISC, `assets/LICENSE-Lucide.txt`).

## Build

The Windows `.exe` is cross-built on Linux in Docker (WSL2 works), so nothing
needs to be installed on Windows itself:

```sh
cd gui
./build.sh test      # unit tests (Linux)
./build.sh windows   # dist/Nember Miner GUI.exe and dist/fake-miner.exe, prints SHA256
./build.sh linux     # dist/nember-miner-gui, prints SHA256
./build.sh linux-test              # the same with the test hooks
./build.sh windows-test            # test build only, see "Blocks found" below
ZOOM=1.5 ./build.sh windows-test   # the same with the interface zoomed to 150 %
```

The first run builds the image `nember-gui-builder:1.100.1` from `Dockerfile`.
Cargo downloads go into the Docker volume `nember-gui-cargo`, build output into
`nember-gui-target`. `--locked` makes the build fail instead of silently
updating a dependency.

The Linux program is built on Ubuntu 20.04 (`Dockerfile.linux`), like the miner, so it needs
glibc 2.30 or newer. It loads the window libraries of the desktop when it starts. On X11 one of
them, `libxkbcommon-x11`, may be missing from a small installation (Debian and Ubuntu:
`libxkbcommon-x11-0`); the program then ends with a message that names it. Wayland does not need it.

Without Docker: install Rust 1.100.1 with the `x86_64-pc-windows-gnu` target and
MinGW-w64, then `cargo build --locked --release --target x86_64-pc-windows-gnu`.

## Test without a graphics card

`examples/fake-miner.rs` pretends to be `nember-miner`: it prints log lines and
answers the API. Put `dist/fake-miner.exe` into a test folder as
`nember-miner.exe`, next to `Nember Miner GUI.exe`. The computer name chooses the
situation:

| Computer name | What happens |
| --- | --- |
| anything else | connects, prepares the card, mines, a share every 5 s |
| `nogpu` | "No usable mining devices found", exits |
| `driver` | "Insufficient CUDA driver", exits |
| `crash` | mines 8 s, then exits with code 3 (tests the restart) |
| `nonet` | cannot reach the pool |
| `auth` | pool refuses the address |
| `memory` | card paused: not enough memory |
| `spam` | 200 log lines a second (load test) |

`FAKE_MINER_VERSION=1.2.6` makes it report an old version, so the "new version"
notice appears.

### Checked with the fake miner (December 2026, Windows 11)

- Start → preparing → mining; speed, temperature, power and shares shown.
- Stop, and 5 quick Start/Stop rounds: no miner left running.
- Closing the window, and killing the launcher: the miner stops too.
- Crash: waits, shows "1 of 3", starts again.
- No card, old driver, memory, no network, address refused, missing
  `nember-miner.exe`: the right hint is shown, no endless restarts.
- Classic window: the miner runs in its own console, status still shown, Stop
  closes it.
- Copy log: address shortened.
- Address check: typo, not an address, Ravencoin address, spaces around it.
- All 8 languages drawn, including Cyrillic.
- Version notice with the live file; second launcher shows a message instead.
- Start with Windows: registry value added and removed; `--autostart` starts
  mining with the window minimized.
- Smallest window: 420 × 520 (Windows refuses to drag it smaller); the content
  scrolls. A window taller than the screen is made shorter at start.

Not yet checked: real display scaling 150 % / 200 % (only the interface zoom of
the test build), sleep and wake.

### "Blocks found" without the real explorer

`./build.sh windows-test` builds `dist/Nember Miner GUI (test build).exe`. It is
the same program, except that it asks `http://127.0.0.1:18799/api/mined/`
every 5 s instead of the real explorer every 2 minutes (fixed when it is built;
the release build has no way to change the address). It is never released.
`tools/fake-explorer.py` answers there; `state.json` next to it chooses the
answer: `{"blocks": 3, "last": 48210, "mode": "ok"}`, with `mode` one of `ok`,
`down` (connection closed), `slow` (20 s), `garbage` (HTML), `503`, `other`
(an answer about another address).

Checked (December 2026, Windows 11, test build with the fake miner):

- 0 → 1 block: "Block found! #48 210" with an amber border, "(1 this session)";
  still shown 17 s later (it stays 10 minutes).
- 3 → 2 (reorganisation): the mark goes away, the session does not go negative.
- Explorer closed, HTML, 503, another address: the last number stays, greyed;
  back to normal with the next good answer. A 20 s answer does not hold up the
  window.
- Stop: the session part goes, the total stays, no questions while stopped.
  Start again: "(0 this session)".
- Miner crash and automatic restart: the session keeps counting.
- Own pool, address with a typo: no row, no question.
- No duplicate question at Start.
- All 8 languages at 420 × 690 (a 1366 × 768 laptop) and 420 × 640, English,
  German and Russian at 700 × 800 and 1600 × 1000, and at zoom 1.5 and 2: one
  row when there is room, otherwise the second part wraps; nothing is cut.
- Release build with the live explorer: the same number as the address page.
- Windows Defender: the release and test builds scan clean. (An earlier test
  build that read the explorer address from an environment variable at run
  time was flagged by Defender's machine-learning check as
  `Trojan:Win32/Bearfoos.A!ml`; the address is now fixed at build time.)

### Pools and widget without real pools

The test build knows five pools on 127.0.0.1 instead of the real ones, and calls
a pool frozen after 40 s. `tools/fake-explorer.py` also answers for them. Fake
miner: `failover` moves to the second pool after 12 s, `frozen` gets no new work.

Checked (22 December 2026, Windows 11):

- Test build: list with a dead pool, the pool above 33 % not chosen, change to a
  backup shown in the window and the widget, a frozen pool replaced after 40 s,
  the widget still updating while the main window is minimized, its saved place
  used, a place off the screen ignored.
- nember-miner 1.2.8 itself: a dead first pool is left after 3 tries (3 s), and the
  backup gets the right login and password.
- Release build with an RTX 3050 on a real shared pool, about 2 minutes: 11 shares
  accepted, 0 rejected, no visible difference in speed with and without the widget.
- Windows Defender (signatures 1.467.106.0) removed earlier 0.2.0-beta builds as
  `Trojan:Win32/Bearfoos.A!ml`, a machine-learning verdict, minutes after a manual scan
  had found nothing. The final build was not flagged in its first minutes (1.467.113.0),
  which proves little. Report the final file to Microsoft before a release.
- Load on the computer with the new look (test build): 1.2 % of one core with the window
  open, 0.3 % with only the widget, about 90 MB of memory.

### Pages (25 December 2026, Windows 11, test build, fake miner)

- All pages at 1160 x 760, 480 x 860 and 420 x 520; German, Russian, Ukrainian, Polish
  and Spanish at 420 x 520, English at 1160 x 760, Estonian at both larger sizes.
- Start, rest, extra hour, rest again, Stop; no card, crash near the end of the hours, too
  hot at the end of the hours; the question on closing: as before the pages.
- Settings of 0.2.0 open in the large window; a broken `history.toml` is put aside.
- "Blocks found" on the solo pool, with a new block, on Today and History.
- RTX 4060 on the Nember pool at set hours: 15.4 MH/s, off at the end of the hours, on for
  the extra hour.
- Load: 1.3 % of one core with Today open while mining, 0.8 % with Card, about 95 MB.

Not yet checked: days of real use, a real sleep and wake, a change to summer time, marking
hours with a real mouse (a unit test covers the drag).

Not yet checked: Win+D, two monitors with different scaling, several cards.

### Home Assistant (26 December 2026, Windows 11, test build, fake miner, `fake-home.py`)

- Solar power comes, goes for a short and for a long time, and comes back; price over and
  under the limit; room too warm and cool again; the switch; extra hour and Stop.
- Sensor removed, reading from yesterday, Home Assistant stopped and started again.
- Wrong key: asked once, not again. Forget the key removes the file. The saved key works
  after a restart and is not readable in any file.
- 8 languages at 1160 x 760 and 480 x 800.

### A real Home Assistant (28 December 2026, version 2026.12.3 in Docker, Windows 11, test build, fake miner)

The key of a plain user, not an administrator. The sensors were real entities with simulated values.

- Solar with a short and a long cloud, home battery emptying, price over, under and below zero,
  room limit, own switch: each as the rules say, with the shortest work and rest times.
- Sensor "unavailable", Home Assistant not answering and back again: the card rests and goes on
  by itself.
- User switched off in Home Assistant: the window says the key is not accepted. Home Assistant
  deletes the keys of such a user, so a new key is needed; with one it connects again.
- The lists for the room and for the grid offer only sensors with a fitting unit.
- Found and fixed: Home Assistant does not renew `last_reported` of helpers and template sensors
  while the value stays the same. A battery standing at 0 stopped solar mining after 5 minutes
  and a night tariff stopped mining by price after 2 hours. Now exactly 0 from the battery is
  good for 12 hours and a price for 24 hours.

A real card (same day, before the other sources were added, RTX 4060, nember-miner 1.2.9, test build, local test pool, `fake-home.py`):
started on spare solar power, 15.4 MH/s, a short cloud did not stop it, a long one did, started
again, the room limit stopped it while it was preparing. The miner ended each time and the card's
memory was free again. The driver (621.47) gave no power reading, so the user's guess was used.

Not yet checked: real solar panels, a real battery and real thermometers, measured card power
with these choices. A price that stays the same for over 24 hours (a weekend tariff)
makes the card rest; for "My own switch" see the longest work above.

### A missing library (29 December 2026, Windows 11, test build, fake miner that names the library)

The miner cannot start without `nvrtc64_*.dll`, or compile without `nvrtc-builtins64_*.dll`. The window
looks for both before it runs the miner, also when it only asks for the version, and names the
missing file in the user's language. Tried: all files there, either one missing, Start pressed with one
missing (nothing starts), the files put back and "Check again". A copy on the PATH is accepted.

### The Linux window (29 December 2026)

- Starts, up to the "no display" message, on Ubuntu 20.04 and 22.04, Debian 12, Fedora 43 and Arch.
- All pages, buttons and choices clicked through with a fake miner in a Debian container on X11.
- A read-only program folder (settings go to `~/.config/nember-miner`), a second window (refused),
  `kill -9` (the miner ends too), opening again after that, closing (no miner left).
- RTX 4060 under WSL2, nember-miner 1.2.9: 13.5 MH/s, card temperature and fan shown, shares
  accepted when the same miner ran without the window. WSL2 gave no power reading.
- Wayland (Weston, and minimized under WSLg): the set hours go on while the window is minimized. At rest the
  window used 13 % of a core, because it kept asking for its place, which Wayland never tells;
  now it stops asking after two seconds and uses nothing.

Different from Windows: the program does not keep the computer awake and does not start with the
system, there is no classic window, and the Home Assistant key is a file that only the user can read.

Not yet checked: a real GNOME or KDE desktop, the widget there, an AMD card, days of real use.

### Without Home Assistant (28 December 2026, Windows 11, test build, fake miner)

- evcc 0.321.1 in Docker with its demo home: grid, battery and price read, one request for all three.
- `fake-home.py` as a device of its own: the card follows the switch and the room limit, rests
  when the value disappears and goes on when it is back.
- The page filled in with mouse and keyboard: evcc, another program on evcc's port, an address
  with a password, an address outside the home, picking a value and the meaning of its sign.
- Settings of the version before, with Home Assistant (`fake-home.py`), work unchanged.

Not yet checked: a real evcc home, real devices, a real card with these sources.

### What goes online (28 December 2026, Linux build in a container, fake miner)

Recorded with `strace` and `tcpdump` from the start, while mining, at rest and mining again:

- Normal build, "Choose for me", readings from an address: connections only to `nember.org`,
  `explorer.nember.org`, four pools of the list, the address of the readings and the miner's
  own API on `127.0.0.1`; UDP only to the DNS server; no broadcast or multicast. The content
  of `https` cannot be seen in this recording.
- Test build, where the explorer is a local `http` one, so the content can be read: the
  readings' values, the sensor names and the Home Assistant key were in no request to the
  explorer, and not in the miner's command line. The key went only to Home Assistant. The
  explorer got the Nember address only with the Nember solo pool (since then the coins on the
  address are asked with every pool).

The Windows build was not recorded this way; it is made from the same source.

## Load on the computer

Measured on 4 December 2026 (Windows 11, 12 logical processors, fake miner,
"Show details" open). CPU is the launcher process only, not the miner.

| Situation | Time | CPU (one core) | CPU (whole PC) | Memory (working set / private) |
| --- | --- | --- | --- | --- |
| Stopped, window open | 5 min | 0.09 % | 0.007 % | 72 / 64 MB |
| Mining, window open | 10 min | 0.36 % | 0.030 % | 81 / 72 MB |
| Mining, minimized | 5 min | 0.10 % | 0.009 % | 80 / 72 MB |
| 200 log lines a second | 5 min | 1.15 % | 0.096 % | 81 / 75 MB |
| Mining + "Blocks found", window open (test build, asks every 5 s) | 10 min | 0.33 % | 0.027 % | 85 / 83 MB |
| Mining + "Blocks found", minimized (test build) | 5 min | 0.10 % | 0.008 % | 86 / 87 MB |

The CPU goal (under 1 % of the PC) is met easily. Memory is above the 60 MB
first aimed for: most of it is the graphics driver's OpenGL libraries, which
every OpenGL window loads; it does not grow while mining. The screen was
locked during the test, so Windows may have drawn less than with the window in
front; check again on the real card.

"Blocks found" was measured with the test build, which asks the explorer every
5 s (182 questions in 15 min) instead of every 2 min, so the real cost is lower.
The few MB more come from the HTTP client; the miner log is capped at 1000 lines.

The window and taskbar icon is the B1 coin with a small flame in the corner, so
the launcher is not mistaken for the Nember wallet. Source:
`assets/icon-badge.svg` over the coin; `assets/nember.ico` (16–256 px) and
`assets/icon64.png`.

### Alerts to Telegram and Discord (30 December 2026, Windows 11, test build, fake miner)

Against a small server on this computer (`notify.rs` uses 127.0.0.1:18798 in the test build), not the real services:

- Telegram: a wrong key is refused, code from a private chat connects, test message, deleted status message is made anew.
- Discord: webhook connects, test message, status message without a sound, its time stays readable for Discord.
- Alerts when the card is too hot, the miner stops by itself and no pool answers; after a restart of the program the connection is still there; on closing the status says so within half a second.
- The status message is changed every 1, 5, 15 or 60 minutes (5 at first), as chosen in Settings; a change of state does not wait. Shortened to seconds in the test build.
- Discord refuses to change a message older than an hour too often (code 30046): it is taken back and a new one without a sound takes its place. A service that asks the status to wait does not hold up alerts.
- Neither key is readable in any file of the program.
- Also with the real Telegram and Discord (release build). Not tried there: the replacement of an old Discord message, alerts for heat, pool and blocks. Linux was not started.

## Security

What the launcher does about attacks known from other miners:

| Known attack on miners | Here |
| --- | --- |
| Remote control through the miner API (Claymore, CVE-2018-1000049) | The API is read-only (negative port) and listens on `127.0.0.1` only. |
| Payout address changed in a config file (Hive OS case) | The address is always shown in the window and checked (checksum); the Explorer link opens that address. Anyone who can write files as the user can still change it: that is the computer's security, not the launcher's. |
| A link leads somewhere else | Only `nember.org`, `explorer.nember.org`, `github.com/nember-coin/` and the Discord invite open; `..`, `%2e` and `\` are refused. A download link from `miner-version.json` may only go to `github.com/nember-coin/` or `nember.org`. |
| Fake "update" that installs something | The launcher never downloads or installs; it only opens the release page. |
| The Home Assistant key is stolen or sent to a stranger | Kept in its own file, encrypted for the Windows user (Linux: readable only by the user), never in the settings or the log. It is tied to one address, sent without redirects or proxy, and over plain `http` only inside the home network. A program running as the same user could still read it, so the window advises a separate user without administrator rights. |
| An address typed for a reading is misused | Only `GET`, without redirects, proxy, key or password; plain `http` only inside the home network; at most 2 MB is read. An address that switches something when it is opened would be opened again and again: the window warns about it, the program cannot know. |
| The program searches the home network for devices | It does not: no UDP, broadcast or discovery. It connects only to built-in addresses and to those the user typed (test `nothing_searches_the_network`). |
| Readings of the home reach somebody else | They are asked for only at the addresses the user typed and are in no other request. The texts `privacy_*` in `lang/` say what does go online; change them together with the code. |
| The key of the user's Telegram bot or Discord webhook is stolen, or the program is ordered about through it | Kept like the Home Assistant key (`notify.rs`), sent only to api.telegram.org or discord.com, without redirects; the address with the key is never in a log or an error. The program reads the bot only while connecting, to find the private chat in which a random code was written, and obeys nothing. The Nember address is not sent. |
| Fake copies on other sites, clipboard address swappers | No program can stop these: download only from `github.com/nember-coin`, compare the SHA256, and compare the first and last characters of the address with the wallet. |

Known limit: like most portable programs, Windows looks for a few system DLLs
(`opengl32`, `dwmapi`, `uxtheme`, `bcrypt`) in the program folder first, so a
DLL planted next to the `.exe` would run. The release zip contains only our
files, so this needs someone who can already write into that folder. Planned
together with code signing: load flags that search only `System32`.

## Release

The launcher is a separate download, `nember-miner-gui-<version>-windows-x64.zip`
(`Nember Miner GUI.exe`, `nember-miner.exe`, its DLLs, `start-mining.bat`,
`package/README.txt`, which says which file to open, and
`THIRD-PARTY-LICENSES.txt`), so the classic package does not change. Each
release lists its SHA256. Before a release the `.exe` is checked on VirusTotal.
For Linux it is `nember-miner-gui-<version>-linux-x86_64.tar.gz` (`nember-miner-gui`,
`nember-miner`, `start-mining.sh`, `package/README-linux.txt` as `README.txt`, the licences).

The miner, its DLLs and licences are taken unchanged from the official miner
release files, so they are byte for byte the files on that release page:

Release files are built on GitHub (`.github/workflows/gui.yml`, by hand on `main`, with the
tag of the miner release): tests, build, the signature and checksum of the miner, the packages.
The workflow then signs a build attestation, so anybody can check that a file was built there
from this public code: `gh attestation verify <file> --repo nember-coin/nember-miner`.
For a package it means that the workflow put it together; the miner inside is the published one.
The same by hand; the programs hold no build time, so the same code built in the
same image gives the same file:

```sh
./build.sh windows      # dist/Nember Miner GUI.exe
./build.sh linux        # dist/nember-miner-gui
./build.sh licenses     # dist/THIRD-PARTY-LICENSES.txt
python3 package/make-package.py <folder with the miner's .zip, .tar.gz and SHA256SUMS>
```

`THIRD-PARTY-LICENSES.txt` holds the licence of every Rust library in the
`.exe` and the Linux program (made by cargo-about 0.9.3 from `Cargo.lock`; `about.toml` lists the
licences allowed, all permissive, and the build fails on any other), the two
fonts and the icons in `assets/`, and the MinGW-w64 runtime (winpthreads, C startup code)
that the Windows build links in statically.
