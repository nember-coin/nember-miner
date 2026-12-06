#!/usr/bin/env bash
# The mmpOS agent runs this every few seconds as: mmp-stats.sh DEVICE_COUNT LOG_FILE
# and reads one JSON object from stdout:
#   busid          PCI bus number per GPU (decimal)
#   hash, units    hashrate per GPU in kH/s
#   air            total shares: accepted, invalid, rejected
#   shares         the same per GPU
#   miner_name, miner_version
# Values come from the miner's local, read-only API (miner_getstatdetail),
# read with bash /dev/tcp so no extra tools besides jq are needed.

cd "$(dirname "$(readlink -f "$0")")" || exit 1
# shellcheck source=/dev/null
. ./mmp-external.conf
port=${CUSTOM_API_PORT:-6366}

# shellcheck disable=SC2016  # the inner script gets the port as $1
detail=$(timeout 5 bash -c '
  exec 3<>"/dev/tcp/127.0.0.1/$1" || exit 1
  printf "%s\n" "{\"id\":0,\"jsonrpc\":\"2.0\",\"method\":\"miner_getstatdetail\"}" >&3
  IFS= read -r line <&3; printf "%s\n" "$line"' _ "$port" 2>/dev/null \
  | jq -c '.result // empty' 2>/dev/null)
if [[ -z $detail ]]; then
  echo "Miner API connection failed"
  exit 0
fi

# Miner shares are [accepted, rejected, failed]; mmpOS wants accepted, invalid, rejected.
jq -c --arg name "$EXTERNAL_NAME" '
  def hex: ascii_downcase | ltrimstr("0x") | explode
    | reduce .[] as $c (0; . * 16 + (if $c >= 97 then $c - 87 else $c - 48 end));
  [.devices[] | {
    bus: (.hardware.pci[0:2] | hex),
    khs: ((((.mining.hashrate | hex) / 1000) * 1000 | round) / 1000),
    s: .mining.shares
  }] as $g
  | {
    busid: [$g[].bus],
    hash: [$g[].khs],
    units: "khs",
    air: [.mining.shares[0], .mining.shares[2], .mining.shares[1]] | map(tostring),
    shares: {
      accepted: [$g[].s[0]],
      invalid: [$g[].s[2]],
      rejected: [$g[].s[1]]
    },
    miner_name: $name,
    miner_version: (.host.version | sub("^nember-miner-"; ""))
  }' <<< "$detail"
