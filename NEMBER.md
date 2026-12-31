Nember miner
============

A GPU miner for Nember (NEMB), forked from
[RavenCommunity/kawpowminer](https://github.com/RavenCommunity/kawpowminer)
1.2.4 at commit `632f6ea0a5`. License: GPL-3.0 (see `LICENSE`), like upstream.

It mines **EmberPow**, Nember's own KAWPOW variant (stage 3 of the Nember
plan). It does not mine Ravencoin, and Ravencoin miners cannot mine Nember.

Nember changes
--------------

- **EmberPow** (same change as the node, `nember-coin/nember`,
  `doc/CHANGES.md` item 7):
  - signature `NEMBER-EMBERPOW` instead of Ravencoin's 15 letters, in the
    CPU library and in the CUDA and OpenCL kernels;
  - the epoch seed chain starts at keccak256("Nember");
  - the DAG has a fixed size of 2.5 GiB (the ethash size of epoch 192) and
    never grows, so 4 GB cards keep working;
  - ProgPoW maths, the 7500-block epoch and the header format are unchanged.
- The ethash/KAWPOW library is vendored in `ethash/` from
  [RavenCommunity/cpp-kawpow](https://github.com/RavenCommunity/cpp-kawpow)
  1.1.0 (Apache License 2.0, see `ethash/LICENSE`) instead of downloaded at
  build time. Compared with the upstream archive (SHA1
  `fff78f555a43900b6726c131305a71be769ef769`), only
  `lib/ethash/ethash.cpp` and `lib/ethash/progpow.cpp` are changed (EmberPow,
  and an unused include of an upstream test helper removed); `CMakeLists.txt`
  and `test/` are Nember's own. Upstream build files, tests and bindings are
  left out.
- `ethash/emberpow-cpp-kawpow.patch` is the EmberPow change as a patch for
  cpp-kawpow 1.1.0, for pool software with its own KawPow library. Applied to
  the upstream archive it gives the same 17 test vectors.
- `ethash/test/emberpow_test.cpp` checks the seed chain, the fixed DAG size
  and 17 hash test vectors copied from the node. CI runs it on Linux and
  Windows; the miner must match the node bit for bit.

- CUDA 12.8 builds for Linux and Windows (`.github/workflows/build.yml`):
  GTX 10-series (sm_61) up to RTX 50-series (sm_120). CUDA 13 dropped the
  GTX 10-series, so builds stay on CUDA 12.x.
- Windows uses vcpkg for Boost, OpenSSL and jsoncpp, because the bundled
  Hunter version does not support Visual Studio 2022. Linux still uses Hunter.
- OpenCL (AMD) is in the release builds, as a **beta** (see "AMD cards"
  below). The OpenCL kernel is fixed for OpenCL 2.0+ compilers (NVIDIA's
  OpenCL rejected a pointer passed between two Keccak functions). Windows gets
  the Khronos OpenCL SDK from vcpkg (static ICD loader, so no extra DLL), Linux
  gets it from Hunter. The kernel source is embedded in several string pieces
  (`cmake/txt2str.cmake`), because MSVC allows about 16 KB per string literal.
- The CUDA driver library (`nvcuda.dll`, `libcuda.so.1`) is no longer linked.
  The miner fetches the few driver functions it uses through the CUDA runtime
  when an NVIDIA card is found (`libethash-cuda/CUDADriverApi.h`). Before
  this, the miner did not even start on a computer without an NVIDIA driver,
  so AMD-only computers could not use the release packages.
- OpenCL platforms: AMD's own OpenCL, Mesa Clover and NVIDIA as upstream, and
  also Mesa **rusticl** (not yet stable, with a warning). The miner warns when
  the driver reports a single-buffer limit below the DAG size, and says which
  settings to try when creating the DAG fails.
- Linux: NVRTC (compiles the CUDA kernel at run time) is linked statically
  (`libnvrtc_static.a`, `libnvrtc-builtins_static.a`,
  `libnvptxcompiler_static.a`), so the package has no NVIDIA `.so` files.
  The CUDA EULA lists these static libraries as redistributable on Linux and
  does not allow changing NVIDIA's Linux `.so` files; an earlier package
  changed `libnvrtc.so.12`'s RUNPATH so that it found `libnvrtc-builtins`.
  Windows ships the NVRTC DLLs unchanged next to `kawpowminer.exe`, as the
  EULA allows.
- Faster OpenCL kernel, from
  [RavenCommunity/kawpowminer PR #124](https://github.com/RavenCommunity/kawpowminer/pull/124)
  (OpenCL part only): the ProgPoW loop body is pasted straight into the
  search kernel instead of a function that copied the mix through a
  `volatile` array (an old AMD compiler workaround that made newer drivers
  keep the mix in memory). The group's DAG offset has its own small local
  array. The generated CUDA code is unchanged, byte for byte. Not taken from
  that PR: the newer OpenCL C++ header and the DAG-generation changes for
  DAGs over 4 GB (Nember's DAG is fixed at 2.5 GB).

Old cards (4 GB and 3 GB)
-------------------------

Tested on 2026-11-28 without old cards: an RTX 4060 on Linux, with the rest
of its memory reserved by a helper program so that only as much was free as
on an old card, running the miner benchmark (`-M 1`), whose solutions are
checked on the CPU.

| Free video memory | Like | Result |
| --- | --- | --- |
| 3950 MiB | 4 GB card, Linux | mines |
| 3400 MiB | 4 GB card, Windows with a desktop | mines |
| 2950 MiB | 3 GB card (GTX 1060 3GB), Linux | mines |
| 2750 MiB | | mines |
| 2700 MiB | | refuses: "Epoch 0 requires 2.54 GB memory" |

The miner needs about 2750 MiB free: 2600 MiB for the DAG and light cache
plus the CUDA context. 4 GB cards work on Linux and Windows. 3 GB cards work
on Linux only, because Windows keeps several hundred MiB of video memory for
itself.

The same test cannot be done on Windows: the Windows driver moves an idle
program's video memory away, so the miner always finds enough.

The CUDA kernel also compiles for the GTX 10-series (sm_61): 70 registers and
16 KB shared memory. Through OpenCL on the RTX 4060, 10 of 10 solutions were
correct (this used a test build with a 1 GB DAG, because NVIDIA's OpenCL
allows at most 25% of the card's memory in one buffer).

Real GTX 10-series and RX 470–580 cards are still to be tested; results
from owners of these cards are welcome.

AMD cards (beta)
----------------

The same package mines on AMD cards through OpenCL, as kawpowminer did for
Ravencoin. It is a **beta**: the code is checked on NVIDIA's OpenCL, but no
real AMD card has run it yet. Results from RX 470–580 owners are welcome.

- **Start:** `start-mining.bat` / `start-mining.sh` pick CUDA for NVIDIA and
  OpenCL for AMD by themselves. By hand: `nember-miner -G -P ...` (`-G` =
  OpenCL only, `--cl-devices 0 1` = only these cards, `--list-devices -G`
  lists them).
- **Memory:** the DAG is 2.5 GB in one buffer. RX 470–580 drivers report
  about 3.4 GB (4 GB cards) and 4.2 GB (8 GB cards) as the largest buffer, so
  it fits. If the miner says "Creating DAG buffer failed", set these before
  starting it (the start scripts already do):

  ```
  GPU_MAX_ALLOC_PERCENT=100
  GPU_SINGLE_ALLOC_PERCENT=100
  GPU_FORCE_64BIT_PTR=1
  ```

  Windows `cmd`: `set GPU_MAX_ALLOC_PERCENT=100` and so on. Linux:
  `export GPU_MAX_ALLOC_PERCENT=100 ...`.
- **Windows driver:** AMD Adrenalin for Polaris/Vega (RX 470–580 and Vega
  are on AMD's maintenance branch; 26.5.2 from May 2026 is the newest). If it
  misbehaves, older drivers such as 22.5.1 are what miners used to run.
- **Linux driver:** current ROCm does not support RX 470–580. Use AMD's legacy
  OpenCL from AMDGPU-PRO 23.20 (`amdgpu-install --opencl=legacy --headless
  --no-dkms`), which is what Linux mining systems used. Mesa rusticl
  (`RUSTICL_ENABLE=radeonsi`) is accepted but not yet stable; Mesa Clover works
  but is very slow. The OpenCL loader is built into the miner, so only the
  driver itself is needed.
- **Speed:** other KAWPOW miners get about 11–13 MH/s on an RX 570/580. This
  miner uses the faster OpenCL kernel from kawpowminer PR #124, whose author
  measured about 2 → 22 MH/s on an RX 6700 XT. On NVIDIA's OpenCL (RTX 3050)
  it went from 0.9 to 10.1 MH/s, as fast as CUDA on the same card. Real
  RX 470–580 numbers are still to come.

Tested on 2026-11-29 with the Windows release build on an RTX 3050:

| Test | Result |
| --- | --- |
| OpenCL (`-G`), full 2.5 GB DAG | refused by NVIDIA's OpenCL (2 GB single-buffer limit); the miner shows both new hints |
| OpenCL (`-G`), local test build with a 1 GB DAG, benchmark checked on the CPU | 23 of 23 solutions correct |
| No `-U`/`-G` (as the start scripts run it), solo pool on a LAN server | CUDA only, no OpenCL device opened; 78 shares accepted, 0 rejected, ~10 MH/s |
| `start-mining.bat` with the new settings | saves the settings, mines with CUDA, ~10.5 MH/s |
| Windows `kawpowminer.exe` imports | `nvcuda.dll` no longer needed; CUDA still mines (108 accepted, 0 rejected) |
| Linux package in a clean Ubuntu 22.04 without any GPU driver | starts; says no NVIDIA driver / no OpenCL platform, then "No usable mining devices found" |
| Same, with a CPU OpenCL driver (pocl) installed | the built-in loader finds the platform (skipped, as it is not a GPU) |

Faster OpenCL kernel, tested on 2026-11-29 on the RTX 3050 (Windows), with
local test builds that use a 1 GB DAG (benchmark `-M`, every solution checked
on the CPU):

| Test | Before | After |
| --- | --- | --- |
| OpenCL (`-G`), block 1 (ProgPoW period 0) | ~0.90 MH/s, 13 correct | ~10.1 MH/s, 164 correct, 0 wrong |
| OpenCL (`-G`), block 4000 (period 1333) | | ~10.5 MH/s, 87 correct, 0 wrong |
| CUDA (`-U`), block 1 | | ~10.5 MH/s, 84 correct, 0 wrong (CUDA code unchanged) |

Antivirus
---------

Antivirus programs often flag crypto miners, honest ones too. On the test PC
Windows Defender quarantined the locally built `kawpowminer.exe` as
`Trojan:Win32/Bearfoos.B!ml` and `Trojan:Script/Wacatac.B!ml` (`!ml` = a
machine-learning guess, not a known virus). Check a download against its
SHA256 checksum first. A match shows that the file is the one this project
published, not that a program is safe. If you are not sure, do not allow it. If
you decide to allow it, allow only the program files `nember-miner.exe` and
`Nember Miner GUI.exe`. Never turn the antivirus off.
Since 1.2.8 the checksum list is signed (`SHA256SUMS.asc`); the program files
are not code-signed yet. Current status: https://nember.org/docs/antivirus/

Quick start
-----------

The release packages contain a start script next to the miner:
`start-mining.bat` on Windows (double-click it) and `start-mining.sh` on
Linux (`./start-mining.sh`). The first run asks for your Nember address
(where the rewards go), the pool (`host:port`), an optional name for the
computer and, from 1.2.7, the GPU load (10–100%, Enter = 100; lower means
less heat and noise), saves them in `nember-miner.conf` and starts mining. Later runs
start right away. Run the script with `setup` to change the saved values.
It runs `nember-miner -P stratum+tcp://ADDRESS.NAME@HOST:PORT`, the same
command you can type yourself; without `-U` or `-G` NVIDIA cards use CUDA and
AMD cards OpenCL.

HiveOS (beta)
-------------

From 1.2.7 each release also has `nember-miner-hiveos-X.Y.Z.tar.gz`, a HiveOS
"Custom miner" package with the same binary and the scripts in
[`scripts/hiveos/`](scripts/hiveos/README.md) (flight sheet values there).
It needs NVIDIA driver 570 or newer; HiveOS images up to 0.6-229 ship 550,
so run `nvidia-driver-update 570` first.

Tested on 2026-12-06 in Ubuntu 22.04 (the base of HiveOS 0.6-229 jammy) with
an RTX 3050: installed with HiveOS's own `custom-get` from a URL, the flight
sheet values (pool with and without a scheme, TLS, failover pools, extra
options, missing or wrong address, no shell expansion of extra options),
then 100 s of mining on an isolated testnet through the solo pool: 328 blocks,
all paid to the test address; `h-stats.sh` gave the hashrate (11.6 MH/s),
shares, uptime, version, PCI bus and the HiveOS temperature and fan of that
bus. The API listens only on 127.0.0.1. The same tests passed on a Linux
server with an RTX 4060 and NVIDIA driver 610.43 (PCI bus 5), and the package
then mined on the public pool `pool.nember.org:6364`, where its shares were
accepted. Its memory clock was locked low by another program on that machine,
so it mined at 1.3 MH/s instead of about 15.8 MH/s; `h-stats.sh` reported
the same 1.3 MH/s as the miner. Not yet run on a real HiveOS rig.

Mining on the Nember mainnet
----------------------------

The public solo pool `pool.nember.org:6364` pays each block straight to the
address that found it (0% fee):

```
nember-miner -P stratum+tcp://N...YOUR_ADDRESS.rig1@pool.nember.org:6364
```

Up to 1.2.6 the program was called `kawpowminer(.exe)`; from 1.2.7 it is
`nember-miner(.exe)`. For less heat and noise see `--gpu-load`, `--tstop` /
`--tstart` and `nvidia-smi -pl` in [README.md](README.md#less-heat-and-noise).

To mine on your own node instead, run a Nember node with the solo pool from
the node repository (`contrib/solo-pool/`, port 6364 on the mainnet, 16364 on
the testnet) and point the miner at it.

(`-U` = NVIDIA/CUDA only, `-G` = AMD/OpenCL only; without either the miner
uses every card it finds.)
