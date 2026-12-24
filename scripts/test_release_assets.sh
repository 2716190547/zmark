#!/bin/bash
# Checks release preflight without building, signing, networking or publishing.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(awk '/^version = / {gsub(/\"/, "", $3); print $3; exit}' "$ROOT/crates/zmark_app/Cargo.toml")"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/bin"
printf fixture > "$TMP/key"
cat > "$TMP/bin/gh" <<'EOF'
#!/bin/bash
set -euo pipefail
case "$1 $2" in
    'auth status') ;;
    'repo view') printf 'PUBLIC\n' ;;
    'api repos/2716190547/zmark/actions/runs/12345') printf '%s\n' "$FIXTURE_CI_COMMIT" ;;
    'api repos/2716190547/zmark/actions/runs/12345/jobs?per_page=100') printf '%s\n' "${FIXTURE_JOBS_OK:-true}" ;;
    'run download')
        while [ "$1" != '--dir' ]; do shift; done
        artifacts="$2"
        mkdir -p "$artifacts/ZMark-linux-x86_64" "$artifacts/ZMark-windows-x86_64"
        if [ "${FIXTURE_LOCAL_MACOS:-0}" = 1 ]; then
            mkdir -p "$artifacts/ZMark-licenses"
            if [ "${FIXTURE_OMIT_LICENSE:-0}" != 1 ]; then
                for f in LICENSE-MIT LICENSE-APACHE LICENSE-LUCIDE THIRD-PARTY-NOTICES.html; do
                    printf fixture > "$artifacts/ZMark-licenses/$f"
                done
            fi
        else
            mkdir -p "$artifacts/ZMark-macos"
            printf fixture > "$artifacts/ZMark-macos/ZMark-$FIXTURE_VERSION-macos.zip"
        fi
        ;;
    *) echo "unexpected gh call: $1 $2" >&2; exit 1 ;;
esac
EOF
cat > "$TMP/bin/git" <<'EOF'
#!/bin/bash
case "$1 $2" in
    'rev-parse HEAD') printf '%s\n' "$FIXTURE_HEAD" ;;
    'diff --quiet') ;;
    'ls-remote https://github.com/2716190547/zmark.git')
        if [ -n "${FIXTURE_TAG:-}" ]; then printf '%s\t%s\n' "$FIXTURE_TAG" "$3"; fi
        ;;
    *) echo "unexpected git call: $1 $2" >&2; exit 1 ;;
esac
EOF
chmod +x "$TMP/bin/gh" "$TMP/bin/git"
cat > "$TMP/bin/uname" <<'EOF'
#!/bin/bash
case "${1:-}" in
    -s) printf '%s\n' "${FIXTURE_OS:-Darwin}" ;;
    -m) printf '%s\n' "${FIXTURE_ARCH:-arm64}" ;;
    *) /usr/bin/uname "$@" ;;
esac
EOF
chmod +x "$TMP/bin/uname"
export FIXTURE_HEAD=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa FIXTURE_VERSION="$VERSION"
run_preflight() {
    PATH="$TMP/bin:$PATH" ZMARK_RELEASE_KEY="$TMP/key" \
        FIXTURE_CI_COMMIT="${FIXTURE_CI_COMMIT-$FIXTURE_HEAD}" \
        bash "$ROOT/scripts/release.sh" "$VERSION" 12345 > "$TMP/output" 2>&1
}
run_local_macos_preflight() {
    PATH="$TMP/bin:$PATH" ZMARK_RELEASE_KEY="$TMP/key" \
        FIXTURE_LOCAL_MACOS=1 \
        FIXTURE_CI_COMMIT="${FIXTURE_CI_COMMIT-$FIXTURE_HEAD}" \
        bash "$ROOT/scripts/release.sh" --local-macos "$VERSION" 12345 > "$TMP/output" 2>&1
}
if ZMARK_RELEASE_NOTES="$TMP/missing.md" run_preflight; then echo 'missing notes unexpectedly accepted' >&2; exit 1; fi
grep -q 'release notes not found or empty' "$TMP/output"
if FIXTURE_CI_COMMIT='' run_preflight; then echo 'failed or unrelated run unexpectedly accepted' >&2; exit 1; fi
grep -q 'must have succeeded for commit' "$TMP/output"
if FIXTURE_CI_COMMIT=other run_preflight; then echo 'wrong source commit unexpectedly accepted' >&2; exit 1; fi
grep -q 'must have succeeded for commit' "$TMP/output"
if FIXTURE_TAG=other run_preflight; then echo 'wrong existing tag unexpectedly accepted' >&2; exit 1; fi
grep -q 'existing tag .* instead of' "$TMP/output"
if run_preflight; then echo 'missing artifacts unexpectedly accepted' >&2; exit 1; fi
grep -Fq "run 12345 is missing ZMark-$VERSION-setup.exe" "$TMP/output"
if FIXTURE_ARCH=x86_64 run_local_macos_preflight; then echo 'non-arm64 local macOS unexpectedly accepted' >&2; exit 1; fi
grep -q 'requires macOS arm64' "$TMP/output"
if FIXTURE_JOBS_OK=false run_local_macos_preflight; then echo 'failed jobs unexpectedly accepted for --local-macos' >&2; exit 1; fi
grep -q 'must pass licenses, Linux, and Windows jobs' "$TMP/output"
if FIXTURE_OMIT_LICENSE=1 run_local_macos_preflight; then echo 'missing licenses unexpectedly accepted for --local-macos' >&2; exit 1; fi
grep -q 'missing license file LICENSE-MIT' "$TMP/output"
if run_local_macos_preflight; then echo 'missing Windows artifact unexpectedly accepted for --local-macos' >&2; exit 1; fi
grep -Fq "run 12345 is missing ZMark-$VERSION-setup.exe" "$TMP/output"

python3 - "$ROOT" "$TMP" <<'PY'
import io
import pathlib
import subprocess
import sys
import tarfile

root = pathlib.Path(sys.argv[1])
tmp = pathlib.Path(sys.argv[2])
deb_work = tmp / "deb-work"
deb_work.mkdir()
data_tar = deb_work / "data.tar.xz"
with tarfile.open(data_tar, "w:xz") as tf:
    root_dir = tarfile.TarInfo("./")
    root_dir.type = tarfile.DIRTYPE
    root_dir.mode = 0o755
    tf.addfile(root_dir)
    usr_dir = tarfile.TarInfo("./usr/bin")
    usr_dir.type = tarfile.DIRTYPE
    usr_dir.mode = 0o755
    tf.addfile(usr_dir)
    payload = b"#!/bin/sh\necho zmark\n"
    bin_info = tarfile.TarInfo("./usr/bin/zmark_app")
    bin_info.size = len(payload)
    bin_info.mode = 0o755
    tf.addfile(bin_info, io.BytesIO(payload))

(deb_work / "debian-binary").write_text("2.0\n")
(deb_work / "control.tar.gz").write_bytes(b"")
deb_path = tmp / "ZMark-test-linux-x86_64.deb"
subprocess.run(
    ["ar", "rcS", str(deb_path), "debian-binary", "control.tar.gz", "data.tar.xz"],
    cwd=deb_work,
    check=True,
)

tar_out = tmp / "ZMark-test-linux-x86_64.tar.gz"
subprocess.run(["python3", str(root / "scripts/deb_to_tarball.py"), str(deb_path), str(tar_out)], check=True)
with tarfile.open(tar_out, "r:gz") as tf:
    names = tf.getnames()
    assert "." not in names and "./" not in names, f"unexpected root entry in {names}"
    assert "usr/bin/zmark_app" in names, f"missing usr/bin/zmark_app in {names}"
    member = tf.getmember("usr/bin/zmark_app")
    assert member.mode & 0o777 == 0o755, f"unexpected mode: {oct(member.mode)}"
    assert tf.extractfile(member).read() == b"#!/bin/sh\necho zmark\n"
PY
echo 'release asset preflight: missing notes / failed run / wrong commit / wrong tag / missing artifacts / local-macos guards / deb_to_tarball OK'
