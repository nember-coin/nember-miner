#!/usr/bin/env python3
"""Builds the launcher's release zip from the official miner release zip, so the miner
inside is byte for byte the one on the release page (nothing is rebuilt here).

  ./build.sh windows ; ./build.sh licenses      (first, in gui/)
  python3 package/make-package.py <nember-miner-...-windows-x64-cuda12.8.zip> <its SHA256SUMS>

Check the signature of SHA256SUMS first (.github/workflows/gui.yml does).
Output in gui/dist/: nember-miner-gui-<version>-windows-x64.zip and SHA256SUMS.
Times in the zip come from SOURCE_DATE_EPOCH, so the same files give the same zip.
"""
import fnmatch
import hashlib
import os
import pathlib
import re
import sys
import time
import zipfile

GUI = pathlib.Path(__file__).resolve().parent.parent
DIST = GUI / "dist"
# Exactly what the classic package holds: a missing or an extra file is an error.
MINER_FILES = ["LICENSE", "LICENSE-ethash.txt", "nember-miner.exe", "start-mining.bat",
               "nvrtc64_*_0.dll", "nvrtc64_*_0.alt.dll", "nvrtc-builtins64_*.dll"]


def miner_files(path, sums):
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    listed = [line.split() for line in sums.read_text("utf-8").splitlines() if line.strip()]
    if [digest, path.name] not in [[h.lower(), n.lstrip("*")] for h, n in listed]:
        raise SystemExit(f"{path.name}: the checksum is not in {sums}")
    files = {}
    with zipfile.ZipFile(path) as z:
        for info in z.infolist():
            if info.is_dir():
                continue
            parts = info.filename.replace("\\", "/").split("/")
            if len(parts) != 2:
                raise SystemExit(f"unexpected path in the miner zip: {info.filename}")
            files[parts[1]] = z.read(info)
    for want in MINER_FILES:
        if len(fnmatch.filter(files, want)) != 1:
            raise SystemExit(f"expected one {want} in the miner zip")
    if len(files) != len(MINER_FILES):
        raise SystemExit(f"unexpected files in the miner zip: {sorted(files)}")
    return files


def main():
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    version = re.search(r'^version = "(.+)"', (GUI / "Cargo.toml").read_text("utf-8"), re.M)[1]
    name = f"nember-miner-gui-{version}-windows-x64"
    files = miner_files(pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]))
    for own in (DIST / "Nember Miner GUI.exe", GUI / "package" / "README.txt", DIST / "THIRD-PARTY-LICENSES.txt"):
        files[own.name] = own.read_bytes()
    when = time.gmtime(int(os.environ.get("SOURCE_DATE_EPOCH", time.time())))[:6]
    out = DIST / f"{name}.zip"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(files):
            info = zipfile.ZipInfo(f"{name}/{f}", when)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 0
            z.writestr(info, files[f])
            print(f"{len(files[f]):>10}  {hashlib.sha256(files[f]).hexdigest()}  {f}")
    line = f"{hashlib.sha256(out.read_bytes()).hexdigest()}  {out.name}\n"
    # LF line ending, so `sha256sum -c` also works on Linux.
    (DIST / "SHA256SUMS").write_bytes(line.encode())
    print(line, end="")


main()
