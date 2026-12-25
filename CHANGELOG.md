> **Changelog of ethminer, the origin of this program.** What changed in
> `nember-miner` is in the notes of each
> [release](https://github.com/nember-coin/nember-miner/releases).

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

## nember-miner 1.2.9

### Fixed

- NVIDIA: after a gap in the work (a pause, a lost pool connection, several
  blocks in a row) the card could go on with the kernel of the wrong period.
  All its shares were then wrong until the next gap.
- NVIDIA: when the pool sent the same job with a new target, the card searched
  the same nonces again. AMD: the new target was not used until the next job.
- NVIDIA: old kernels stayed in memory (about 480 a day).
- A card that fails is started again after a pause. If it is the only card and
  keeps failing, the miner ends with exit code 2, so scripts can restart it.
- A card without enough free memory tries again every 30 seconds, and with
  several cards each one is asked for its own memory.
- After a pause for heat or by the API mining goes on at once, not at the next
  job. A card whose temperature cannot be read is not started again.
- Pools: stricter handling of what a pool sends, and of connections that break
  or stay silent. The miner keeps running and tries again after 1, 2, 5, 10, 20
  and then every 30 seconds.
- An address without a scheme or a port is reported at the start.
- API: a request sent in pieces is answered, a used port is reported, and the
  read-only mode and the password apply everywhere.
- `--work-timeout` takes the values its help names, `--cl-global-work` works
  again, `--cu-devices` no longer starts the other NVIDIA cards with OpenCL.
- Log: thread names on Windows instead of `<unknown>`; API requests that only
  read are logged with `-v 4`; the power is shown as ` 130W`.
- mmpOS: an empty password no longer hangs the start script. HiveOS: extra
  options may be on several lines. Windows: the folder name may contain `!`.

This release also contains security fixes; details follow later, as described in
`SECURITY.md`.

### Changed

- jsoncpp 1.9.8 (was 1.9.6).
- `--response-timeout` is 10 seconds by default and `--work-timeout` 900.

## 0.16.1rc0

### Fixed

- Display interval correction [#1606](https://github.com/ethereum-mining/ethminer/pull/1606)

## 0.16.0rc0

### Fixed

- Eliminated duplicate solutions with stratum2 on difficulty changes.
- Restored proper behavior of `-P` argument to identify workernames and emails

### Added

- Basic API authentication to protect exposure of API port to the internet [#1228](https://github.com/ethereum-mining/ethminer/pull/1228).
- Add `ispaused` information into response of `miner_getstathr` API query [#1232](https://github.com/ethereum-mining/ethminer/pull/1232).
- API responses return "ethminer-" as version prefix. [#1300](https://github.com/ethereum-mining/ethminer/pull/1300).
- Stratum mode autodetection. No need to specify `stratum+tcp` or `stratum1+tcp` or `stratum2+tcp`
- Connection failed due to login errors (wrong address or worker) are marked Unrecoverable and no longer used
- Replaced OpenCL kernel with opensource jawawawa OpenCL kernel
- Added support for jawawawa AMD binary kernels
- AMD auto kernel selection. Try bin first, if not fall back to OpenCL.
- API: New method `miner_setverbosity`. [#1382](https://github.com/ethereum-mining/ethminer/pull/1382).
- Implemented fast job switch algorithm on AMD reducing switch time to 1-2 milliseconds.
- Added localization support for output number formatting.
- Changed the --verbosity option to allow individual enable/disable of logging features.
- Improved hash rate measurement accuracy.

### Removed

- Command line argument `--stratum-email`: any information needed to authenticate on the pool **MUST BE** set using the `-P` argument

## 0.15.0rc1

### Fixed

- Restore the ability to auto-config OpenCL work size [#1225](https://github.com/ethereum-mining/ethminer/pull/1225).
- The API server totally broken fixed [#1227](https://github.com/ethereum-mining/ethminer/pull/1227).


## 0.15.0rc0

### Added

- Add `--tstop` and `--tstart` option preventing GPU overheating [#1146](https://github.com/ethereum-mining/ethminer/pull/1146), [#1159](https://github.com/ethereum-mining/ethminer/pull/1159).
- Added information about ordering CUDA devices in the README.md FAQ [#1162](https://github.com/ethereum-mining/ethminer/pull/1162).

### Fixed

- Reconnecting with mining pool improved [#1135](https://github.com/ethereum-mining/ethminer/pull/1135).
- Stratum nicehash. Avoid recalculating target with every job [#1156](https://github.com/ethereum-mining/ethminer/pull/1156).
- Drop duplicate stratum jobs (pool bug workaround) [#1161](https://github.com/ethereum-mining/ethminer/pull/1161).
- CLI11 command line parsing support added [#1160](https://github.com/ethereum-mining/ethminer/pull/1160).
- Farm mode (get_work): fixed loss of valid shares and increment in stales [#1215](https://github.com/ethereum-mining/ethminer/pull/1215).
- Stratum implementation improvements [#1222](https://github.com/ethereum-mining/ethminer/pull/1222).
- Build fixes & improvements [#1214](https://github.com/ethereum-mining/ethminer/pull/1214).

### Removed

- Disabled Debug configuration for Visual Studio [#69](https://github.com/ethereum-mining/ethminer/issues/69) [#1131](https://github.com/ethereum-mining/ethminer/pull/1131).
