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
    'run download')
        while [ "$1" != '--dir' ]; do shift; done
        artifacts="$2"
        mkdir -p "$artifacts/ZMark-macos" "$artifacts/ZMark-linux-x86_64" "$artifacts/ZMark-windows-x86_64"
        printf fixture > "$artifacts/ZMark-macos/ZMark-$FIXTURE_VERSION-macos.zip"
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
export FIXTURE_HEAD=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa FIXTURE_VERSION="$VERSION"
run_preflight() {
    PATH="$TMP/bin:$PATH" ZMARK_RELEASE_KEY="$TMP/key" \
        FIXTURE_CI_COMMIT="${FIXTURE_CI_COMMIT-$FIXTURE_HEAD}" \
        bash "$ROOT/scripts/release.sh" "$VERSION" 12345 > "$TMP/output" 2>&1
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
echo 'release asset preflight: missing notes / failed run / wrong commit / wrong tag / missing artifacts OK'
