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
  windows-test)
    # Test build only, never released: asks a fake explorer on 127.0.0.1:18799 every 5 s.
    # ZOOM=1.5 ./build.sh windows-test builds it with that zoom (layout check at 150 %).
    $RUN sh -c "NEMBER_GUI_TEST_ZOOM=${ZOOM:-} cargo build --locked --release --target x86_64-pc-windows-gnu --features test-hooks --target-dir /target/test-hooks"
    mkdir -p dist
    $RUN cp /target/test-hooks/x86_64-pc-windows-gnu/release/nember-miner-gui.exe "/src/dist/Nember Miner GUI (test build${ZOOM:+ zoom $ZOOM}).exe" ;;
  lock) $RUN cargo generate-lockfile ;;
  *) echo "usage: $0 test|windows|windows-test|lock"; exit 1 ;;
esac
