# Nember miner

This is the GPU miner for **Nember (NEMB)**. It mines **EmberPow**, Nember's
own KawPow variant with a fixed 2.5 GB DAG, so 4 GB cards keep working.
NVIDIA cards mine through CUDA, AMD cards through OpenCL (beta).

- **Nember changes, tests and quick start:** [NEMBER.md](NEMBER.md)
- **Downloads:** the [Releases](https://github.com/nember-coin/nember-miner/releases)
  page, each file with its SHA256 checksum
- **Guides:** <https://nember.org>
- **Security problems:** [SECURITY.md](SECURITY.md)

> **Experimental software.** Nember is new, and any coin it produces may be
> worth nothing.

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

The rest of this file is the upstream kawpowminer README, kept for its build
and usage notes. The options are the same; the program is now called
`nember-miner`.

---

# kawpowminer (ethminer fork with ProgPoW implementation)

> kawpow miner with OpenCL, CUDA and stratum support

**kawpowminer** is an ProgPoW GPU mining worker: with kawpowminer you can mine Ravencoin, which relies on an ProgPoW-based Proof of Work thus including Ethereum ProgPoW and others. This is the actively maintained version of kawpowminer. It originates from the [ethminer](https://github.com/ethereum-mining/ethminer) project. Check the original [ProgPoW](https://github.com/ifdefelse/progpow) implementation and [EIP-1057](https://eips.ethereum.org/EIPS/eip-1057) for specification.

## Features

* First commercial KawPow miner software for miners.
* OpenCL mining
* Nvidia CUDA mining
* realistic benchmarking against arbitrary epoch/DAG/blocknumber
* on-GPU DAG generation (no more DAG files on disk)
* stratum mining without proxy
* OpenCL devices picking
* farm failover (getwork + stratum)
* Ethereum-based ProgPoW implementations supported only, doesn't support previous ethash version or Bitcoin-based forks.


## Table of Contents

* [Install](#install)
* [Usage](#usage)
    * [Examples connecting to pools](#examples-connecting-to-pools)
* [Build](#build)
    * [Continuous Integration and development builds](#continuous-integration-and-development-builds)
    * [Building from source](#building-from-source)
* [Maintainers & Authors](#maintainers--authors)
* [Contribute](#contribute)
* [F.A.Q.](#faq)


## Install

Nember miner builds for *Linux* and *Windows* are on the [Releases] page of
this repository, each with its SHA256 checksum. Check the checksum, then unpack
the archive to a place accessible from the command line.

The upstream kawpowminer releases do **not** mine Nember: Nember uses EmberPow,
which only this miner supports.


If you have trouble with missing .dll or CUDA errors, [please install the latest version of CUDA drivers](https://developer.nvidia.com/cuda-downloads) or report to project maintainers.

## Usage

The **nember-miner** is a command line program. This means you launch it either
from a Windows command prompt or Linux console, or create shortcuts to
predefined command lines using a Linux Bash script or Windows batch/cmd file.
For a full list of available command, please run:

```sh
nember-miner --help
```

### Examples connecting to pools

Connecting to the public Nember solo pool (0% fee, every block pays the finder
directly):

`./nember-miner -P stratum+tcp://<your N address>.rig1@pool.nember.org:6364` or

`nember-miner.exe -P stratum+tcp://<your N address>.rig1@pool.nember.org:6364`

See [NEMBER.md](NEMBER.md) and <https://nember.org> for more.

## Build

After cloning this repository into `kawpowminer`, it can be built with commands like:

### Ubuntu / OSX
```
cd kawpowminer
git submodule update --init --recursive
mkdir build
cd build
cmake .. -DETHASHCUDA=ON -DETHASHCL=ON -DAPICORE=ON
make -sj $(nproc)
```


### Windows

### Prerequisites:
1. Install Visual Studios (2019) (with the additional installation package "C++ Cmake Tools for Windows)
2. Install latest perl to C:\Perl (https://www.perl.org/get.html)
   Follow the steps outlined and the default perl installtion should work

### Building via Visual Studios Command Line:
Open "Developer Command Prompt for VS 2019"
1. Open StartMenu and search for "Developer Command Prompt for VS 2019"
2. Follow these steps:
```
cd C:\Users\USER_NAME\PATH_TO_KAWPOW\kawpowminer
git submodule update --init --recursive
mkdir build
cd build
cmake -G "Visual Studio 16 2019" -A X64 -H. -Bbuild -DETHASHCL=ON -DETHASHCUDA=ON -DAPICORE=ON ..
cd build
cmake --build . --config Release
```
(Yes, two nested build/build directories.)

### Building via Visual Studios GUI (This build doesn't seem to work for some 20XX Nvidia cards)
   1. Open Visual Studios
   2. Open CMakeLists.txt file with File->Open->CMake
   3. Wait for intelligence to build the cache (this can take some time)
   4. Build the project (CTRL+SHIFT+B) or find the build command in the menu

ProgPoW can be tuned using the following parameters.  The proposed settings have been tuned for a range of existing, commodity GPUs:

* `PROGPOW_PERIOD`: Number of blocks before changing the random program
* `PROGPOW_LANES`: The number of parallel lanes that coordinate to calculate a single hash instance
* `PROGPOW_REGS`: The register file usage size
* `PROGPOW_DAG_LOADS`: Number of uint32 loads from the DAG per lane
* `PROGPOW_CACHE_BYTES`: The size of the cache
* `PROGPOW_CNT_DAG`: The number of DAG accesses, defined as the outer loop of the algorithm (64 is the same as Ethash)
* `PROGPOW_CNT_CACHE`: The number of cache accesses per loop
* `PROGPOW_CNT_MATH`: The number of math operations per loop

The value of these parameters has been tweaked between version 0.9.2 (live on the Gangnam testnet) and 0.9.3 (proposed for Ethereum adoption).  See [this medium post](https://medium.com/@ifdefelse/progpow-progress-da5bb31a651b) for details.

| Parameter             | 0.9.2 | 0.9.3 | KAWPOW |
|-----------------------|-------|-------|--------|
| `PROGPOW_PERIOD`      | `50`  | `10`  |  `3`   |
| `PROGPOW_LANES`       | `16`  | `16`  |  `16`  |
| `PROGPOW_REGS`        | `32`  | `32`  |  `32`  |
| `PROGPOW_DAG_LOADS`   | `4`   | `4`   |  `4`   |
| `PROGPOW_CACHE_BYTES` | `16x1024` | `16x1024` | `16x1024` |
| `PROGPOW_CNT_DAG`     | `64`  | `64`  | `64`  |
| `PROGPOW_CNT_CACHE`   | `12`  | `11`  | `11`  |
| `PROGPOW_CNT_MATH`    | `20`  | `18`  | `18`  |

KAWPOW_EPOCH_LENGTH = 7500

## Maintainers & Authors

These are the upstream kawpowminer authors. For Nember questions use the
channels linked on <https://nember.org>.

The list of current and past maintainers, authors and contributors to the kawpowminer project.
Ordered alphabetically. [Contributors statistics since 2015-08-20].

| Name                  | Contact                                                      |     |
| --------------------- | ------------------------------------------------------------ | --- |
| Jeremy Anderson       | [@Blondfrogs](https://github.com/Blondfrogs)     | --- |
| Traysi                | [@traysi](https://github.com/traysi)                         | --  |
| Andrea Lanfranchi     | [@AndreaLanfranchi](https://github.com/AndreaLanfranchi)     | ETH: 0xa7e593bde6b5900262cf94e4d75fb040f7ff4727 |
| EoD                   | [@EoD](https://github.com/EoD)                               |     |
| Genoil                | [@Genoil](https://github.com/Genoil)                         |     |
| goobur                | [@goobur](https://github.com/goobur)                         |     |
| Marius van der Wijden | [@MariusVanDerWijden](https://github.com/MariusVanDerWijden) | ETH: 0x57d22b967c9dc64e5577f37edf1514c2d8985099 |
| Paweł Bylica          | [@chfast](https://github.com/chfast)                         | ETH: 0x8FB24C5b5a75887b429d886DBb57fd053D4CF3a2 |
| Philipp Andreas       | [@smurfy](https://github.com/smurfy)                         |     |
| Stefan Oberhumer      | [@StefanOberhumer](https://github.com/StefanOberhumer)       |     |
| ifdefelse             | [@ifdefelse](https://github.com/ifdefelse)                   |     |
| Won-Kyu Park          | [@hackmod](https://github.com/hackmod)                       | ETH: 0x89307cb2fa6b9c571ab0d7408ab191a2fbefae0a |
| Ikmyeong Na           | [@naikmyeong](https://github.com/naikmyeong)                 |     |


## Contribute

All bug reports, pull requests and code reviews are very much welcome.


## License

Licensed under the [GNU General Public License, Version 3](LICENSE).


## F.A.Q

### Why is my hashrate with Nvidia cards on Windows 10 so low?

The new WDDM 2.x driver on Windows 10 uses a different way of addressing the GPU. This is good for a lot of things, but not for ETH mining.

* For Kepler GPUs: I actually don't know. Please let me know what works best for good old Kepler.
* For Maxwell 1 GPUs: Unfortunately the issue is a bit more serious on the GTX750Ti, already causing suboptimal performance on Win7 and Linux. Apparently about 4MH/s can still be reached on Linux, which, depending on ETH price, could still be profitable, considering the relatively low power draw.
* For Maxwell 2 GPUs: There is a way of mining ETH at Win7/8/Linux speeds on Win10, by downgrading the GPU driver to a Win7 one (350.12 recommended) and using a build that was created using CUDA 6.5.
* For Pascal GPUs: You have to use the latest WDDM 2.1 compatible drivers in combination with Windows 10 Anniversary edition in order to get the full potential of your Pascal GPU.

### Why is a GTX 1080 slower than a GTX 1070?

Because of the GDDR5X memory, which can't be fully utilized for ETH mining (yet).

### Are AMD cards also affected by slowdowns with increasing DAG size?

Only GCN 1.0 GPUs (78x0, 79x0, 270, 280), but in a different way. You'll see that on each new epoch (30K blocks), the hashrate will go down a little bit.

### Can I still mine ETH with my 2GB GPU?

Not really, your VRAM must be above the DAG size (Currently about 2.15 GB.) to get best performance. Without it severe hash loss will occur.

### What are the optimal launch parameters?

The default parameters are fine in most scenario's (CUDA). For OpenCL it varies a bit more. Just play around with the numbers and use powers of 2. GPU's like powers of 2.

### What does the `--cuda-parallel-hash` flag do?

[@davilizh](https://github.com/davilizh) made improvements to the CUDA kernel hashing process and added this flag to allow changing the number of tasks it runs in parallel. These improvements were optimised for GTX 1060 GPUs which saw a large increase in hashrate, GTX 1070 and GTX 1080/Ti GPUs saw some, but less, improvement. The default value is 4 (which does not need to be set with the flag) and in most cases this will provide the best performance.

### What is kawpowminer's relationship with [Genoil's fork]?

[Genoil's fork] was the original source of this version, but as Genoil is no longer consistently maintaining that fork it became almost impossible for developers to get new code merged there. In the interests of progressing development without waiting for reviews this fork should be considered the active one and Genoil's as legacy code.

### Can I CPU Mine?

No, use geth, the go program made for ethereum by ethereum.

### CUDA GPU order changes sometimes. What can I do?

There is an environment var `CUDA_DEVICE_ORDER` which tells the Nvidia CUDA driver how to enumerates the graphic cards.
The following values are valid:

* `FASTEST_FIRST` (Default) - causes CUDA to guess which device is fastest using a simple heuristic.
* `PCI_BUS_ID` - orders devices by PCI bus ID in ascending order.

To prevent some unwanted changes in the order of your CUDA devices you **might set the environment variable to `PCI_BUS_ID`**.
This can be done with one of the 2 ways:

* Linux:
    * Adapt the `/etc/environment` file and add a line `CUDA_DEVICE_ORDER=PCI_BUS_ID`
    * Adapt your start script launching kawpowminer and add a line `export CUDA_DEVICE_ORDER=PCI_BUS_ID`

* Windows:
    * Adapt your environment using the control panel (just search `setting environment windows control panel` using your favorite search engine)
    * Adapt your start (.bat) file launching kawpowminer and add a line `set CUDA_DEVICE_ORDER=PCI_BUS_ID` or `setx CUDA_DEVICE_ORDER PCI_BUS_ID`. For more info about `set` see [here](https://docs.microsoft.com/en-us/windows-server/administration/windows-commands/set_1), for more info about `setx` see [here](https://docs.microsoft.com/en-us/windows-server/administration/windows-commands/setx)

### nvrtc64_102_0.dll not found...

```text
Error: The code execution cannot be processed because nvrtc64_102_0.dll was not found.
or
error while loading shared libraries: libnvrtc.so.10.2: cannot open shared object file: No such file or directory
```

You have to upgrade your Nvidia drivers. Install cuda 10.2.


[Amazon S3 is needed]: https://docs.travis-ci.com/user/uploading-artifacts/
[AppVeyor]: https://ci.appveyor.com/project/RavenCommunity/kawpowminer
[cpp-ethereum]: https://github.com/ethereum/cpp-ethereum
[Contributors statistics since 2015-08-20]: https://github.com/RavenCommunity/kawpowminer/graphs/contributors?from=2015-08-20
[Genoil's fork]: https://github.com/Genoil/cpp-ethereum
[Gitter]: https://gitter.im/RavenCommunity/kawpowminer
[Releases]: https://github.com/nember-coin/nember-miner/releases
[Travis CI]: https://travis-ci.org/RavenCommunity/kawpowminer
