# Nember Miner (graphical launcher): how it is built and tested

`Nember Miner GUI.exe` is a small window around `nember-miner.exe`. It does not mine
by itself and does not change the miner. The classic `nember-miner.exe` and
`start-mining.bat` keep working exactly as before; both read and write the same
`nember-miner.conf`.

Status: **beta** (`0.1.0-beta`). English texts are reviewed; the other
languages are marked "beta" until a native speaker has checked them.

## What it does

- Address, pool, computer name and GPU load, checked the same way as in
  `start-mining.bat` (the address checksum is verified, so a typo is caught).
- Start / Stop. It starts the miner with the same command line as the `.bat`,
  plus `--api-bind 127.0.0.1:-PORT` (local and read-only), `--nocolor` and
  `--no-update-check`.
- Status from the miner's local API every 2 s: speed, temperature, power,
  accepted / rejected shares, one row per card when there are several.
- "Show details": the miner's own log lines (last 1000). They open by themselves
  on Start (and on "Start with Windows"); hiding them is kept until the next Start,
  also across a restart after a crash. The two lines the miner writes each time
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
- If the miner stops by itself it is started again up to 3 times (15 s apart).
  Known errors (no card, old driver, not enough memory, no network, address
  refused) show a short hint and a link to the FAQ.
- When the launcher closes, the miner closes too (a Windows job object), even
  if the launcher is killed.
- Only one launcher can run at a time.
- "Start with Windows and begin mining": one value under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, removed when unticked.
  It starts the launcher minimized with `--autostart`.
- Version notice from `https://nember.org/miner-version.json` at start and once
  a day: up to date, new version (yellow) or important update (red). It only
  opens the release page in the browser. It never downloads or installs anything.
- "Blocks found": how many blocks in the chain paid this address, from
  `https://explorer.nember.org/api/mined/<address>` (public, read-only; only the
  address is sent, and it is public anyway). Asked once when a valid address is
  entered, right after Start and every 2 minutes while mining; never while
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
- Look (`src/look.rs`): that of the web wallet. The ember behind the coin is brighter
  while the card works. Nothing moves, so nothing is redrawn for looks. Start / Stop
  stays at the bottom of the window, outside the scrolling part. While mining, the
  settings are shown to read only.
- Widget (`src/widget.rs`): a second small window without a frame, drawn again only
  when a number changes. It keeps running while the main window is minimized.
- Links open only nember.org, explorer.nember.org, github.com/nember-coin, the
  Nember Discord invite and the listed pools' own pages.
- It never shows a price, a value in money or a profit estimate.

Settings stay next to the `.exe` (or in `%APPDATA%\Nember Miner` if that folder
is read-only): `nember-miner.conf` (shared with the `.bat`) and
`nember-miner-gui.conf` (language, window size, classic window, details).

A copy of the last settings is kept in `%APPDATA%\Nember Miner`
(`last-used.conf`, `last-used-gui.conf`). A new version unpacked into a new
folder is filled in from it, writes it into the new folder (so
`start-mining.bat` there uses it too) and shows "Filled in from the settings
you used last. Check that the address is yours." The copy is only used when its
address checksum is valid. If "Start with Windows" still starts a launcher in
another folder, it is pointed at the one that was opened.

## Languages

Texts are in `lang/<code>.toml`: `en`, `et`, `ru`, `de`, `uk`, `pl`, `es`.
They are built into the `.exe`. A file `lang/<code>.toml` next to the `.exe`
overrides the built-in one, so a translator can test a fix without building.

To add a language: copy `lang/en.toml`, translate the values (keep the
`{placeholders}`), add it to `LANGS` in `src/i18n.rs` with `reviewed: false` (shown as "beta"
until a native speaker has checked it), run the tests.
The tests check that every language has every key and placeholder, and that no
text speaks about money or profit.

## Tools (pinned)

| Tool | Version |
| --- | --- |
| Docker base image | `rust:1.100.1-slim-trixie@sha256:391b75c3…a578` (Debian 13) |
| Rust | 1.100.1 (`rust-toolchain.toml`) |
| MinGW-w64 GCC | 14 (Debian `gcc-mingw-w64-x86-64`) |
| eframe / egui | 0.38.0 (OpenGL through `glow`) |
| Other crates | locked in `Cargo.lock` |

Fonts: Inter and Space Grotesk (SIL Open Font License, see `assets/LICENSE-*`).
Icon: the Nember B1 coin.

## Build

The Windows `.exe` is cross-built on Linux in Docker (WSL2 works), so nothing
needs to be installed on Windows itself:

```sh
cd gui
./build.sh test      # unit tests (Linux)
./build.sh windows   # dist/Nember Miner GUI.exe and dist/fake-miner.exe, prints SHA256
./build.sh windows-test            # test build only, see "Blocks found" below
ZOOM=1.5 ./build.sh windows-test   # the same with the interface zoomed to 150 %
```

The first run builds the image `nember-gui-builder:1.100.1` from `Dockerfile`.
Cargo downloads go into the Docker volume `nember-gui-cargo`, build output into
`nember-gui-target`. `--locked` makes the build fail instead of silently
updating a dependency.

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
- All 7 languages drawn, including Cyrillic.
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
- All 7 languages at 420 × 690 (a 1366 × 768 laptop) and 420 × 640, English,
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

Not yet checked: Win+D, two monitors with different scaling, several cards.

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

## Security

What the launcher does about attacks known from other miners:

| Known attack on miners | Here |
| --- | --- |
| Remote control through the miner API (Claymore, CVE-2018-1000049) | The API is read-only (negative port) and listens on `127.0.0.1` only. |
| Payout address changed in a config file (Hive OS case) | The address is always shown in the window and checked (checksum); the Explorer link opens that address. Anyone who can write files as the user can still change it: that is the computer's security, not the launcher's. |
| A link leads somewhere else | Only `nember.org`, `explorer.nember.org`, `github.com/nember-coin/` and the Discord invite open; `..`, `%2e` and `\` are refused. A download link from `miner-version.json` may only go to `github.com/nember-coin/` or `nember.org`. |
| Fake "update" that installs something | The launcher never downloads or installs; it only opens the release page. |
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

The miner, its DLLs and licences are taken unchanged from the official miner
release zip, so they are byte for byte the files on that release page:

```sh
./build.sh windows      # dist/Nember Miner GUI.exe
./build.sh licenses     # dist/THIRD-PARTY-LICENSES.txt
```
```powershell
powershell -File package\make-package.ps1 -MinerZip <nember-miner-...-windows-x64-cuda12.8.zip>
```

`THIRD-PARTY-LICENSES.txt` holds the licence of every Rust library in the
`.exe` (made by cargo-about 0.9.3 from `Cargo.lock`; `about.toml` lists the
licences allowed, all permissive, and the build fails on any other), the two
fonts in `assets/`, and the MinGW-w64 runtime (winpthreads, C startup code)
that the Windows build links in statically.
