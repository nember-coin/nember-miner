#!/usr/bin/env bash
# The HiveOS agent sources this file and reads two variables:
#   khs    total hashrate in kH/s
#   stats  JSON: hs (kH/s per GPU), temp, fan, uptime, ver, ar, algo, bus_numbers
# Values come from the miner's read-only API (miner_getstatdetail). Temperature
# and fan come from HiveOS ($gpu_stats) by PCI bus, else from the miner.
# "kawpow" is the HiveOS algorithm name closest to EmberPow (KawPow family).

nember_hive_stats() {
  local dir detail gs
  dir=$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")
  # shellcheck source=/dev/null
  . "$dir/h-manifest.conf"

  detail=$(echo '{"id":0,"jsonrpc":"2.0","method":"miner_getstatdetail"}' \
    | nc -w "${API_TIMEOUT:-5}" 127.0.0.1 "$MINER_API_PORT" 2>/dev/null \
    | jq -c '.result // empty' 2>/dev/null)
  if [[ -z $detail ]]; then
    echo "nember-miner: no stats from 127.0.0.1:$MINER_API_PORT"
    khs=0
    stats=null
    return
  fi
  gs=$(jq -c 'if type == "object" then . else null end' <<< "${gpu_stats:-null}" 2>/dev/null)
  [[ -z $gs ]] && gs=null

  stats=$(jq -c --argjson gs "$gs" '
    def hex: ascii_downcase | ltrimstr("0x") | explode
      | reduce .[] as $c (0; . * 16 + (if $c >= 97 then $c - 87 else $c - 48 end));
    def sysidx($pci): if $gs == null or ($gs.busids | type) != "array" then null
      else ([$gs.busids[] | ascii_downcase] | index($pci | ascii_downcase)) end;
    [.devices[] | . as $d | sysidx($d.hardware.pci) as $i | {
      hs: ((($d.mining.hashrate | hex) / 1000 * 1000 | round) / 1000),
      temp: (if $i != null and $gs.temp[$i] != null then $gs.temp[$i] else $d.hardware.sensors[0] end),
      fan: (if $i != null and $gs.fan[$i] != null then $gs.fan[$i] else $d.hardware.sensors[1] end),
      bus: ($d.hardware.pci[0:2] | hex)
    }] as $g
    | {
      hs: [$g[].hs], hs_units: "khs",
      temp: [$g[].temp], fan: [$g[].fan],
      uptime: .host.runtime,
      ver: (.host.version | sub("^nember-miner-"; "")),
      ar: [.mining.shares[0], .mining.shares[1], .mining.shares[2]],
      algo: "kawpow",
      bus_numbers: [$g[].bus]
    }' <<< "$detail")
  if [[ -z $stats ]]; then
    khs=0
    stats=null
    return
  fi
  # shellcheck disable=SC2034  # read by the HiveOS agent
  khs=$(jq -r '[.hs[]] | add // 0' <<< "$stats")
}

nember_hive_stats
