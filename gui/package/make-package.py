#!/usr/bin/env python3
"""Builds the launcher's release files from the official miner release files, so the miner
inside is byte for byte the one on the release page (nothing is rebuilt here).

  ./build.sh windows ; ./build.sh linux ; ./build.sh licenses      (first, in gui/)
  python3 package/make-package.py <folder with the miner's windows .zip, linux .tar.gz and SHA256SUMS>

Check the signature of SHA256SUMS first (.github/workflows/gui.yml does).
Output in gui/dist/: nember-miner-gui-<version>-windows-x64.zip, ...-linux-x86_64.tar.gz and SHA256SUMS.
Times in them come from SOURCE_DATE_EPOCH, so the same files give the same packages.
"""
import fnmatch
import gzip
import hashlib
import io
import os
import pathlib
import re
import sys
import tarfile
import time
import zipfile

GUI = pathlib.Path(__file__).resolve().parent.parent
DIST = GUI / "dist"
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", time.time()))
# Exactly what the classic packages hold: a missing or an extra file is an error.
WINDOWS = ["LICENSE", "LICENSE-ethash.txt", "nember-miner.exe", "start-mining.bat",
           "nvrtc64_*_0.dll", "nvrtc64_*_0.alt.dll", "nvrtc-builtins64_*.dll"]
LINUX = ["LICENSE", "LICENSE-ethash.txt", "nember-miner", "start-mining.sh"]
PROGRAMS = ["nember-miner", "nember-miner-gui", "start-mining.sh"]


def read_zip(data):
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        return [(i.filename, z.read(i)) for i in z.infolist() if not i.is_dir()]


def read_tar(data):
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
        members = [m for m in t.getmembers() if not m.isdir()]
        if not all(m.isreg() for m in members):
            raise SystemExit("a link or a device in the miner package")
        return [(m.name, t.extractfile(m).read()) for m in members]


def miner_files(folder, pattern, wanted, read):
    found = list(folder.glob(pattern))
    if len(found) != 1:
        raise SystemExit(f"expected one {pattern} in {folder}")
    path = found[0]
    data = path.read_bytes()
    lines = (folder / "SHA256SUMS").read_text("utf-8").splitlines()
    listed = [[h.lower(), n.lstrip("*")] for h, n in (line.split() for line in lines if line.strip())]
    if [hashlib.sha256(data).hexdigest(), path.name] not in listed:
        raise SystemExit(f"{path.name}: the checksum is not in SHA256SUMS")
    files = {}
    for name, content in read(data):
        parts = name.replace("\\", "/").split("/")
        if len(parts) != 2 or parts[1] in files:
            raise SystemExit(f"unexpected path in the miner package: {name}")
        files[parts[1]] = content
    for want in wanted:
        if len(fnmatch.filter(files, want)) != 1:
            raise SystemExit(f"expected one {want} in {path.name}")
    if len(files) != len(wanted):
        raise SystemExit(f"unexpected files in {path.name}: {sorted(files)}")
    return files


def write_zip(name, files):
    out = DIST / f"{name}.zip"
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for f in sorted(files):
            info = zipfile.ZipInfo(f"{name}/{f}", time.gmtime(EPOCH)[:6])
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 0
            z.writestr(info, files[f])
    return out


def write_tar(name, files):
    out = DIST / f"{name}.tar.gz"
    with open(out, "wb") as raw, gzip.GzipFile("", "wb", 9, raw, EPOCH) as gz, tarfile.open(fileobj=gz, mode="w") as t:
        for f in sorted(files):
            info = tarfile.TarInfo(f"{name}/{f}")
            info.size, info.mtime = len(files[f]), EPOCH
            info.mode = 0o755 if f in PROGRAMS else 0o644
            t.addfile(info, io.BytesIO(files[f]))
    return out


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    folder = pathlib.Path(sys.argv[1])
    version = re.search(r'^version = "(.+)"', (GUI / "Cargo.toml").read_text("utf-8"), re.M)[1]
    licences = (DIST / "THIRD-PARTY-LICENSES.txt").read_bytes()
    sums = ""
    for system, pattern, wanted, read, program, readme, write in (
        ("windows-x64", "nember-miner-*-windows-x64-*.zip", WINDOWS, read_zip, "Nember Miner GUI.exe", "README.txt", write_zip),
        ("linux-x86_64", "nember-miner-*-linux-x86_64-*.tar.gz", LINUX, read_tar, "nember-miner-gui", "README-linux.txt", write_tar),
    ):
        files = miner_files(folder, pattern, wanted, read)
        files[program] = (DIST / program).read_bytes()
        files["README.txt"] = (GUI / "package" / readme).read_bytes()
        files["THIRD-PARTY-LICENSES.txt"] = licences
        for f in sorted(files):
            print(f"{len(files[f]):>10}  {hashlib.sha256(files[f]).hexdigest()}  {f}")
        out = write(f"nember-miner-gui-{version}-{system}", files)
        sums += f"{hashlib.sha256(out.read_bytes()).hexdigest()}  {out.name}\n"
    # LF line ending, so `sha256sum -c` also works on Linux.
    (DIST / "SHA256SUMS").write_bytes(sums.encode())
    print(sums, end="")


main()
