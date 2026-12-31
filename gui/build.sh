#!/bin/sh
# Builds the Nember Miner GUI in the pinned Docker image (see BUILDING.md).
#   ./build.sh test     run the tests (Linux)
#   ./build.sh windows  build "Nember Miner GUI.exe" into dist/
#   ./build.sh linux    build dist/nember-miner-gui for Linux
#   ./build.sh licenses dist/THIRD-PARTY-LICENSES.txt (licence texts for the release zip)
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
  linux|linux-test)
    # On an older system than the tests: a program built on a new one does not open on an old one.
    OLD=nember-gui-builder-linux:1.100.1
    docker image inspect $OLD >/dev/null 2>&1 || docker build -t $OLD -f Dockerfile.linux .
    RUN=$(echo "$RUN" | sed "s|$IMAGE|$OLD|")
    OUT=nember-miner-gui; FLAGS=
    [ "$1" = linux ] || { OUT="$OUT-test"; FLAGS="--features test-hooks"; }
    $RUN cargo build --locked --release $FLAGS --target-dir "/target/$1"
    mkdir -p dist
    $RUN cp "/target/$1/release/nember-miner-gui" "/src/dist/$OUT"
    sha256sum "dist/$OUT" ;;
  windows-test)
    # Test build only, never released: asks a fake explorer on 127.0.0.1:18799 every 5 s.
    # ZOOM=1.5 ./build.sh windows-test builds it with that zoom (layout check at 150 %).
    $RUN sh -c "NEMBER_GUI_TEST_ZOOM=${ZOOM:-} cargo build --locked --release --target x86_64-pc-windows-gnu --features test-hooks --target-dir /target/test-hooks"
    mkdir -p dist
    $RUN cp /target/test-hooks/x86_64-pc-windows-gnu/release/nember-miner-gui.exe "/src/dist/Nember Miner GUI (test build${ZOOM:+ zoom $ZOOM}).exe" ;;
  licenses)
    # Licence texts of every library inside the .exe (shipped in the release zip).
    # cargo-about is pinned and installed once into the target volume. Then the two
    # fonts in assets/, and the MinGW-w64 runtime (winpthreads, C startup code) that
    # the Windows build links in statically, from the build image's own copyright file.
    mkdir -p dist
    $RUN sh -c 'set -e
      test -x /target/tools/bin/cargo-about || cargo install --locked cargo-about --version 0.9.3 --features cli --root /target/tools
      F=dist/THIRD-PARTY-LICENSES.txt
      /target/tools/bin/cargo-about generate --locked --fail -c about.toml about.hbs -o $F
      for f in assets/LICENSE-Inter.txt assets/LICENSE-SpaceGrotesk.txt assets/LICENSE-Lucide.txt /usr/share/doc/mingw-w64-x86-64-dev/copyright; do
        printf "\n--------------------------------------------------------------------------------\n%s\n--------------------------------------------------------------------------------\n\n" "$(basename $(dirname $f))/$(basename $f)" >> $F
        cat $f >> $F
      done' ;;
  lock) $RUN cargo generate-lockfile ;;
  *) echo "usage: $0 test|windows|windows-test|linux|linux-test|licenses|lock"; exit 1 ;;
esac
