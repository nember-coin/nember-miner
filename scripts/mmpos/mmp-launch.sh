#!/usr/bin/env bash
# mmpOS custom miner launcher for nember-miner (beta).
# The mmpOS agent starts it from the miner profile with its default arguments:
#   ./mmp-launch.sh --coin %coin% %pool_protocol% --pool %pool_server%:%pool_port% \
#     --user %user% --password %password% --api-port %api_port%
# %pool_protocol% is the bare word tcp or tls, the pool comes without a scheme
# and the user is ADDRESS.worker. Pools do not use a password and the miner
# knows only EmberPow, so --coin and --password are ignored. Any other
# argument is passed to the miner as it is, e.g. --gpu-load 70.

cd "$(dirname "$(readlink -f "$0")")" || exit 1
CONF=mmp-external.conf

proto=tcp
pool=
user=
port=
extra=()
while [[ $# -gt 0 ]]; do
  case $1 in
    # The value can be missing (an empty password): never shift more than there is,
    # and do not take the next option for it.
    --coin | --password) shift; [[ $# -gt 0 && $1 != --* ]] && shift ;;
    --pool) pool=${2-}; shift; [[ $# -gt 0 ]] && shift ;;
    --user) user=${2-}; shift; [[ $# -gt 0 ]] && shift ;;
    --api-port) port=${2-}; shift; [[ $# -gt 0 ]] && shift ;;
    tcp | tls) proto=$1; shift ;;
    *) extra+=("$1"); shift ;;
  esac
done

user=${user//[[:space:]]/}
if [[ -z $user ]]; then
  echo "nember-miner: set your Nember address as the pool user (e.g. %wallet_address%.%rig_name%)"
  exit 1
fi
if [[ ! $user =~ ^[TN][1-9A-HJ-NP-Za-km-z]{33}(\.[0-9A-Za-z_-]{1,32})?$ ]]; then
  echo "nember-miner: \"$user\" is not a Nember address with an optional .worker name"
  echo "nember-miner: the address has 34 characters and starts with N; worker names use letters, digits, _ and -"
  exit 1
fi

pool=${pool#*://}
pool=${pool%/}
if [[ ! $pool =~ ^[0-9A-Za-z.-]+:[0-9]{1,5}$ ]]; then
  echo "nember-miner: pool \"$pool\" should look like pool.nember.org:6364"
  exit 1
fi
scheme=stratum+tcp
[[ $proto == tls ]] && scheme=stratum+ssl

# Read-only API on localhost for mmp-stats.sh; the port is kept in the config.
[[ $port =~ ^[0-9]{1,5}$ && $port != 0 ]] || port=6366
if grep -q '^CUSTOM_API_PORT=' "$CONF" 2>/dev/null; then
  sed -i "s/^CUSTOM_API_PORT=.*/CUSTOM_API_PORT=$port/" "$CONF" 2>/dev/null || port=6366
else
  { echo "CUSTOM_API_PORT=$port" >> "$CONF"; } 2>/dev/null || port=6366
fi

# No -U or -G: NVIDIA cards mine with CUDA, AMD cards with OpenCL (beta).
# AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them.
export GPU_MAX_ALLOC_PERCENT=100 GPU_SINGLE_ALLOC_PERCENT=100 GPU_FORCE_64BIT_PTR=1
args=(-P "$scheme://$user@$pool" --api-bind "127.0.0.1:-$port" --HWMON 1 --nocolor ${extra[@]+"${extra[@]}"})
echo "Running: ./nember-miner ${args[*]}"
exec ./nember-miner "${args[@]}"
