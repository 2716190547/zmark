#!/usr/bin/env python3
"""Losslessly repack a Debian .deb package's data archive into a .tar.gz tarball."""

from __future__ import annotations

import copy
import pathlib
import shutil
import subprocess
import sys
import tarfile
import tempfile


def extract_data_archive(deb_path: pathlib.Path, workdir: pathlib.Path) -> pathlib.Path:
    subprocess.run(["ar", "x", str(deb_path)], cwd=workdir, check=True)
    for name in ("data.tar.xz", "data.tar.gz", "data.tar.bz2", "data.tar"):
        candidate = workdir / name
        if candidate.is_file():
            return candidate
    zst_candidate = workdir / "data.tar.zst"
    if zst_candidate.is_file():
        zstd = shutil.which("zstd")
        if not zstd:
            raise RuntimeError("data.tar.zst requires `zstd` in PATH")
        raw_tar = workdir / "data.tar"
        with raw_tar.open("wb") as out:
            subprocess.run([zstd, "-dc", str(zst_candidate)], stdout=out, check=True)
        return raw_tar
    raise RuntimeError(f"no data.tar.* archive found inside {deb_path}")


def normalize_member_name(name: str) -> str | None:
    if name in (".", "./"):
        return None
    normalized = name[2:] if name.startswith("./") else name.lstrip("/")
    if normalized == "usr" or normalized.startswith("usr/"):
        return normalized
    return None


def deb_to_tarball(deb_path: pathlib.Path, out_path: pathlib.Path) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        workdir = pathlib.Path(tmp)
        data_tar = extract_data_archive(deb_path, workdir)
        tmp_out = out_path.with_suffix(".tmp.tar.gz")
        found_binary = False
        try:
            with tarfile.open(data_tar, "r:*") as src, tarfile.open(tmp_out, "w:gz") as dst:
                for member in src.getmembers():
                    norm_name = normalize_member_name(member.name)
                    if norm_name is None:
                        continue
                    out_member = copy.copy(member)
                    out_member.name = norm_name
                    out_member.uid = 0
                    out_member.gid = 0
                    out_member.uname = "root"
                    out_member.gname = "root"
                    if norm_name == "usr/bin/zmark_app" and out_member.isfile():
                        found_binary = True
                    fileobj = src.extractfile(member) if member.isfile() else None
                    dst.addfile(out_member, fileobj=fileobj)
                    if fileobj is not None:
                        fileobj.close()
            if not found_binary:
                raise RuntimeError(f"{deb_path} did not contain usr/bin/zmark_app")
            tmp_out.replace(out_path)
        finally:
            tmp_out.unlink(missing_ok=True)


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: deb_to_tarball.py <input.deb> <output.tar.gz>", file=sys.stderr)
        return 2
    deb_path = pathlib.Path(sys.argv[1]).resolve()
    out_path = pathlib.Path(sys.argv[2]).resolve()
    if not deb_path.is_file():
        print(f"error: .deb not found: {deb_path}", file=sys.stderr)
        return 1
    deb_to_tarball(deb_path, out_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
