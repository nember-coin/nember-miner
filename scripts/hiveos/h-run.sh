#!/usr/bin/env bash
# HiveOS runs this to start the miner, after h-config.sh wrote the arguments.
cd "$(dirname "$(readlink -f "$0")")" || exit 1
# shellcheck source=/dev/null
. ./h-manifest.conf

if [[ ! -s $CUSTOM_CONFIG_FILENAME ]]; then
  echo "nember-miner: no settings in $CUSTOM_CONFIG_FILENAME; check the flight sheet"
  exit 1
fi
mapfile -t args < "$CUSTOM_CONFIG_FILENAME"
mkdir -p "$(dirname "$CUSTOM_LOG_BASENAME")"

# No -U or -G: NVIDIA cards mine with CUDA, AMD cards with OpenCL (beta).
# AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them.
export GPU_MAX_ALLOC_PERCENT=100 GPU_SINGLE_ALLOC_PERCENT=100 GPU_FORCE_64BIT_PTR=1
./nember-miner "${args[@]}" 2>&1 | tee --append "$CUSTOM_LOG_BASENAME.log"
