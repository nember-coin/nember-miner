#!/usr/bin/env bash
# HiveOS sources this file before every start, with the flight sheet values:
#   CUSTOM_TEMPLATE     wallet and worker, e.g. %WAL%.%WORKER_NAME% (NADDRESS.rig1)
#   CUSTOM_URL          pool, e.g. stratum+tcp://pool.nember.org:6364 or
#                       pool.nember.org:6364; several pools separated by spaces
#                       are tried in order (failover)
#   CUSTOM_USER_CONFIG  extra miner options, e.g. --gpu-load 70
# It writes the miner arguments, one per line, to CUSTOM_CONFIG_FILENAME.
# Pools do not use a password, so CUSTOM_PASS is ignored.

nember_hive_config() {
  local dir login url scheme hostport
  local -a args=() extra=()
  dir=$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")
  # shellcheck source=/dev/null
  . "$dir/h-manifest.conf"

  login=${CUSTOM_TEMPLATE//[[:space:]]/}
  if [[ -z $login ]]; then
    echo "nember-miner: set \"Wallet and worker template\" in the flight sheet (e.g. %WAL%.%WORKER_NAME%)"
    return 1
  fi
  if [[ ! $login =~ ^[TN][1-9A-HJ-NP-Za-km-z]{33}(\.[0-9A-Za-z_-]{1,32})?$ ]]; then
    echo "nember-miner: \"$login\" is not a Nember address with an optional .worker name"
    echo "nember-miner: the address has 34 characters and starts with N; worker names use letters, digits, _ and -"
    return 1
  fi

  for url in $CUSTOM_URL; do
    if [[ $url == *://* ]]; then
      scheme=${url%%://*}
      hostport=${url#*://}
    else
      scheme=stratum+tcp
      hostport=$url
    fi
    hostport=${hostport%/}
    if [[ ! $scheme =~ ^stratum[0-9]?\+(tcp|ssl|tls|tls12)$ ]] || [[ ! $hostport =~ ^[0-9A-Za-z.-]+:[0-9]{1,5}$ ]]; then
      echo "nember-miner: pool \"$url\" should look like stratum+tcp://pool.nember.org:6364"
      return 1
    fi
    args+=(-P "$scheme://$login@$hostport")
  done
  if [[ ${#args[@]} -eq 0 ]]; then
    echo "nember-miner: set \"Pool URL\" in the flight sheet (e.g. stratum+tcp://pool.nember.org:6364)"
    return 1
  fi

  # Read-only API on localhost for h-stats.sh; temperatures and fans from the driver.
  args+=(--api-bind "127.0.0.1:-$MINER_API_PORT" --HWMON 1 --nocolor)
  # Extra options are split on spaces and lines; no shell expansion.
  read -r -d '' -a extra <<< "$CUSTOM_USER_CONFIG" || true
  args+=(${extra[@]+"${extra[@]}"})

  printf '%s\n' "${args[@]}" > "$CUSTOM_CONFIG_FILENAME"
}

nember_hive_config
