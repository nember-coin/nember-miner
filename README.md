# Nember miner

This is the GPU miner for **Nember (NEMB)**. It mines **EmberPow**, Nember's
own KawPow variant with a fixed 2.5 GB DAG, so 4 GB cards keep working.
NVIDIA cards mine through CUDA, AMD cards through OpenCL (beta).

- **Nember changes, tests and quick start:** [NEMBER.md](NEMBER.md)
- **Downloads:** the [Releases](https://github.com/nember-coin/nember-miner/releases)
  page, each file with its SHA256 checksum
- **Prefer a window?** Nember Miner GUI (beta) for Windows and Linux has this
  miner inside: [download](https://nember.org/miner),
  [guide with pictures](https://nember.org/docs/nember-miner-gui/), code in
  [gui/](gui)
- **Guides:** <https://nember.org>
- **Security problems:** [SECURITY.md](SECURITY.md)

> **New name from 1.2.7:** the program is now `nember-miner` (`nember-miner.exe`
> on Windows) instead of `kawpowminer(.exe)`, and it shows
> `nember-miner 1.2.7` on screen and to the pool. The options are unchanged.
> If you start the miner from your own script, change the file name there;
> the included `start-mining.bat` / `start-mining.sh` already use the new one.

## Less heat and noise

Nember is meant to run quietly on old cards and warm a room. Three ways to
turn it down:

- **`--gpu-load N`** (10 to 100, default 100): the GPU computes about N% of
  the time and rests in between. Hashrate, power and heat drop roughly in
  proportion: `--gpu-load 70` gives about 70% of the hashrate and heat. A new
  job from the pool still starts at once. Works with NVIDIA (CUDA) and AMD
  (OpenCL) cards.
  ```
  nember-miner -P stratum+tcp://<your N address>.rig1@pool.nember.org:6364 --gpu-load 70
  ```
  The included `start-mining.bat` / `start-mining.sh` ask for it during setup
  (run them with `setup` to change it); files saved by older versions keep
  mining at 100%.
- **`--tstop T --tstart S`**: pause mining when the GPU reaches T °C and
  resume when it has cooled to S °C (S must be lower than T). Example:
  `--tstop 75 --tstart 65`.
- **Power limit (NVIDIA, best efficiency):** `nvidia-smi -pl 90` (run as
  administrator / root; the allowed range is shown by `nvidia-smi -q -d POWER`)
  caps the card's power in watts. Cards usually lose less hashrate than power
  this way, so you get more hashes per watt than with `--gpu-load`. The limit
  resets when the computer restarts.

## Update notice

At start and then once a day the miner reads
<https://nember.org/miner-version.json>. If a newer version exists it prints a
yellow notice with the download page; mining continues either way. It only
reads that small file: nothing is downloaded or installed, and nothing about
you or your miner is sent except the usual request (your IP address and the
`nember-miner/<version>` user agent). If the site cannot be reached the miner
stays silent. Turn it off with `--no-update-check`.

## Usage

`nember-miner` is a command-line program; `nember-miner --help` lists all
options. The public Nember solo pool has no fee and every block pays its finder
directly:

```
nember-miner -P stratum+tcp://<your N address>.rig1@pool.nember.org:6364
```

With several NVIDIA cards, set the environment variable
`CUDA_DEVICE_ORDER=PCI_BUS_ID` to keep their order the same at every start.

## Build

The release files are built by [GitHub Actions](.github/workflows/build.yml)
with CUDA 12.8. The Linux steps, inside the container
`nvidia/cuda:12.8.1-devel-ubuntu20.04`:

```sh
apt-get update
apt-get install -y git ca-certificates cmake make g++ perl python3 mesa-common-dev
git clone --recurse-submodules https://github.com/nember-coin/nember-miner.git
cd nember-miner
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release -DETHASHCL=ON -DETHASHCUDA=ON
cmake --build build -j"$(nproc)"
build/ethash/emberpow-test      # hash test vectors, no GPU needed
```

The program is then `build/kawpowminer/nember-miner`. The Windows build
(Visual Studio 2022 and vcpkg) is in the same workflow file, and the window
around the miner is described in [gui/BUILDING.md](gui/BUILDING.md).

## License and credits

Licensed under the [GNU General Public License, Version 3](LICENSE); the
vendored `ethash/` library is under the [Apache License 2.0](ethash/LICENSE).
The window around the miner (`gui/`) is a separate program under the
[MIT license](gui/package/README.txt); it only starts the miner.

You may change and share the code under these licenses. If you publish a changed
version, please give it a name of its own and do not present it as an official
Nember release.

The signature on `SHA256SUMS` (since 1.2.8, see [SECURITY.md](SECURITY.md#verifying-releases))
confirms only the files that this project published on the Releases page. It does
not cover changed copies or files from other sites.

Nember is an independent project, not affiliated with or endorsed by Home Assistant
or evcc, which the window can read if the user chooses so.

`nember-miner` is a fork of
[kawpowminer](https://github.com/RavenCommunity/kawpowminer), which comes from
ethminer. Its authors are listed in the
[original README](docs/README.kawpowminer.md#maintainers--authors). Thank you to
all of them.
