# nember-miner for HiveOS (beta)

A HiveOS "Custom miner" package. It runs the same `nember-miner` binary as the
Linux release; only these scripts are added.

| File | Role |
| --- | --- |
| `h-manifest.conf` | name, version, log and API port |
| `h-config.sh` | turns the flight sheet into miner arguments |
| `h-run.sh` | starts the miner and writes the log |
| `h-stats.sh` | reads the miner's local, read-only API for the HiveOS dashboard |

## Flight sheet

- **Coin:** NEMB (create it in the flight sheet if needed)
- **Wallet:** your Nember address (starts with `N`)
- **Miner:** Custom, then **Setup Miner Config**:
  - Miner name: filled in from the URL (`nember-miner-hiveos`)
  - Installation URL: the `nember-miner-hiveos-X.Y.Z.tar.gz` link from the release page
  - Hash algorithm: `kawpow` (EmberPow belongs to the KawPow family)
  - Wallet and worker template: `%WAL%.%WORKER_NAME%`
  - Pool URL: `stratum+tcp://pool.nember.org:6364` (several, separated by spaces, are tried in order)
  - Pass: leave empty
  - Extra config arguments: optional, e.g. `--gpu-load 70`

## NVIDIA driver

The miner compiles its CUDA kernel with CUDA 12.8 when it starts, which needs
NVIDIA driver 570 or newer. Current HiveOS images ship 550; update it in Hive
Shell with `nvidia-driver-update 570` (or newer).

## Files on the rig

- Log: `/var/log/miner/nember-miner-hiveos/nember-miner.log`
- API: `127.0.0.1:6366`, read-only, never reachable from outside the rig.
