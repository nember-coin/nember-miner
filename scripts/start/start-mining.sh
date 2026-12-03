#!/usr/bin/env bash
# Nember: start mining with your own address.
# The first run asks for your address and pool and saves them in
# nember-miner.conf next to this file. Later runs start right away.
# Run "./start-mining.sh setup" to change the saved values.
set -u
cd "$(dirname "$(readlink -f "$0")")" || exit 1
CONF=nember-miner.conf
ADDRESS=""; POOL=""; WORKER=""

if [ -f "$CONF" ] && [ "${1:-}" != "setup" ]; then
  while IFS='=' read -r key value; do
    case "$key" in
      ADDRESS) ADDRESS=$value ;;
      POOL) POOL=$value ;;
      WORKER) WORKER=$value ;;
    esac
  done < <(grep -v '^#' "$CONF")
fi

ask() {  # ask PROMPT PATTERN ERROR -> REPLY
  local tries=0
  while :; do
    tries=$((tries + 1))
    if [ "$tries" -gt 5 ]; then echo " No valid answer after 5 tries. Nothing was saved."; exit 1; fi
    read -r -p "$1" REPLY || { echo; exit 1; }
    REPLY=${REPLY//[[:space:]]/}
    REPLY=${REPLY#stratum+tcp://}
    if [[ $REPLY =~ $2 ]]; then return 0; fi
    echo " $3"
  done
}

if [ -z "$ADDRESS" ] || [ -z "$POOL" ]; then
  echo
  echo " Nember miner setup"
  echo " ------------------"
  echo " Your Nember address is where every block reward goes."
  echo " Open the Nember wallet, go to Receive and copy an address."
  echo " Testnet addresses start with T, mainnet addresses with N."
  echo
  ask " Your address: " '^[TN][1-9A-HJ-NP-Za-km-z]{33}$' "That does not look like a Nember address (34 characters, starts with T or N). Try again."
  ADDRESS=$REPLY
  echo
  echo " The pool is a server address with a port, for example pool.nember.org:6364"
  echo " (the public solo pool) or 192.168.1.10:6364 for your own node and solo pool."
  ask " Pool (host:port): " '^[0-9A-Za-z.-]+:[0-9]+$' "Use host:port, for example pool.nember.org:6364. Try again."
  POOL=$REPLY
  echo
  read -r -p " Name for this computer (optional, Enter to skip): " WORKER || WORKER=""
  WORKER=${WORKER//[[:space:]]/}
  [[ $WORKER =~ ^[0-9A-Za-z_-]*$ ]] || WORKER=""
  {
    echo '# Nember miner settings. Delete this file or run "./start-mining.sh setup" to change them.'
    echo "ADDRESS=$ADDRESS"
    echo "POOL=$POOL"
    echo "WORKER=$WORKER"
  } > "$CONF"
  echo
  echo " Saved to $CONF."
fi

if [ ! -x ./nember-miner ]; then
  echo " nember-miner was not found next to this file."
  echo " Keep start-mining.sh in the same folder as the miner."
  exit 1
fi
LOGIN=$ADDRESS
[ -n "$WORKER" ] && LOGIN="$ADDRESS.$WORKER"
echo
echo " Mining to $ADDRESS"
echo " Pool     $POOL"
echo " Press Ctrl+C to stop."
echo
# No -U or -G: NVIDIA cards mine with CUDA, AMD cards with OpenCL (beta).
# AMD drivers may refuse the 2.5 GB DAG in one buffer without these; NVIDIA ignores them.
export GPU_MAX_ALLOC_PERCENT=100 GPU_SINGLE_ALLOC_PERCENT=100 GPU_FORCE_64BIT_PTR=1
exec ./nember-miner -P "stratum+tcp://$LOGIN@$POOL"
