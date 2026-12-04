#!/bin/sh
# Builds the Nember Miner GUI in the pinned Docker image (see BUILDING.md).
#   ./build.sh test     run the tests (Linux)
#   ./build.sh windows  build "Nember Miner GUI.exe" into dist/
set -e
cd "$(dirname "$0")"
IMAGE=nember-gui-builder:1.100.1
docker image inspect $IMAGE >/dev/null 2>&1 || docker build -t $IMAGE .
RUN="docker run --rm -v $PWD:/src -v nember-gui-cargo:/usr/local/cargo/registry -v nember-gui-target:/target -e CARGO_TARGET_DIR=/target -u $(id -u):$(id -g) -e HOME=/tmp $IMAGE"
case "$1" in
  test) $RUN cargo test --locked --release ;;
  windows)
    $RUN cargo build --locked --release --target x86_64-pc-windows-gnu
    mkdir -p dist
    $RUN cp /target/x86_64-pc-windows-gnu/release/nember-miner-gui.exe "/src/dist/Nember Miner GUI.exe"
    $RUN cargo build --locked --release --target x86_64-pc-windows-gnu --example fake-miner
    $RUN cp /target/x86_64-pc-windows-gnu/release/examples/fake-miner.exe /src/dist/fake-miner.exe
    sha256sum "dist/Nember Miner GUI.exe" ;;
  lock) $RUN cargo generate-lockfile ;;
  *) echo "usage: $0 test|windows|lock"; exit 1 ;;
esac
