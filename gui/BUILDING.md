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
- "Show details": the miner's own log lines (last 1000). "Copy log" copies them
  with your address shortened, so it can be pasted into `#mining-help`.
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
- Links open only nember.org, explorer.nember.org, github.com/nember-coin and
  the Nember Discord invite.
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
- Smallest window: 420 × 600 (Windows refuses to drag it smaller).

Not yet checked: display scaling 150 % / 200 %, sleep and wake, and a real
graphics card (planned on an RTX 3050 with `pool.nember.org`).

## Load on the computer

Measured on 4 December 2026 (Windows 11, 12 logical processors, fake miner,
"Show details" open). CPU is the launcher process only, not the miner.

| Situation | Time | CPU (one core) | CPU (whole PC) | Memory (working set / private) |
| --- | --- | --- | --- | --- |
| Stopped, window open | 5 min | 0.09 % | 0.007 % | 72 / 64 MB |
| Mining, window open | 10 min | 0.36 % | 0.030 % | 81 / 72 MB |
| Mining, minimized | 5 min | 0.10 % | 0.009 % | 80 / 72 MB |
| 200 log lines a second | 5 min | 1.15 % | 0.096 % | 81 / 75 MB |

The CPU goal (under 1 % of the PC) is met easily. Memory is above the 60 MB
first aimed for: most of it is the graphics driver's OpenGL libraries, which
every OpenGL window loads; it does not grow while mining. The screen was
locked during the test, so Windows may have drawn less than with the window in
front; check again on the real card.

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

The launcher is a separate download, `nember-miner-gui-X-windows-x64.zip`
(`Nember Miner GUI.exe`, `nember-miner.exe`, its DLLs, `start-mining.bat` and
`package/README.txt`, which says which file to open), so the
classic package does not change. Each release lists its SHA256. Before a
release the `.exe` is checked on VirusTotal.
