# nember-miner for mmpOS (beta)

An mmpOS "custom miner" package. It runs the same `nember-miner` binary as the
Linux release; only these scripts are added.

| File | Role |
| --- | --- |
| `mmp-external.conf` | name and version; the launcher adds the API port |
| `mmp-launch.sh` | turns the miner profile into miner arguments and starts the miner |
| `mmp-stats.sh` | reads the miner's local, read-only API for the mmpOS dashboard |

## Dashboard

1. **Wallets:** add your Nember address (starts with `N`). If NEMB is not in
   the mmpOS coin list yet, pick RVN (also KawPow) here and in the miner
   profile. The miner ignores the coin, so only the dashboard shows RVN.
2. **Pools:** hostname `pool.nember.org` (no `stratum+tcp://`), port `6364`,
   username `%wallet_address%.%rig_name%` (rig names: letters, digits, `_`, `-`).
3. **Miner profiles:** the same coin as the wallet, platform Linux / mmpOS,
   miner **Custom miner**, your Nember pool, and as the custom miner download URL the `nember-miner-mmpos-X.Y.Z.tar.gz` link from the release page.
   Keep the default arguments; extra miner options such as `--gpu-load 70` can
   be added at the end in the advanced settings.

mmpOS installs the package into a folder named after the download URL, so use
the exact release link.

## Drivers

The miner needs NVIDIA driver 570 or newer; current mmpOS images already ship
a newer one. Following mmpOS's own notes:

- GTX 10 series (Pascal): run `mmp nvidia-install dc`, because the standard
  drivers after 580 no longer support these cards.
- AMD RX 470–580 (Polaris, OpenCL beta): run `mmp opencl-install legacy`.

## Files on the rig

- Log: the miner's output in the mmpOS dashboard and its log file.
- API: `127.0.0.1:6366` (or the profile's API port), read-only, never reachable
  from outside the rig.
