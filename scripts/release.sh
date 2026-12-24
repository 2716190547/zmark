#!/bin/bash
# Publishes the artifacts from one successful desktop build (or replaces only
# the macOS bundle with a verified local arm64 build via --local-macos). The
# private key stays outside the repository.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$DIR"
LOCAL_MACOS=false
POSITIONAL=()
while [ "$#" -gt 0 ]; do
    case "$1" in
        --local-macos)
            LOCAL_MACOS=true
            shift
            ;;
        --)
            shift
            POSITIONAL+=("$@")
            break
            ;;
        -*)
            echo "usage: scripts/release.sh [--local-macos] <version> <build-desktop-run-id>" >&2
            exit 1
            ;;
        *)
            POSITIONAL+=("$1")
            shift
            ;;
    esac
done
if [ "${#POSITIONAL[@]}" -ne 2 ]; then
    echo "usage: scripts/release.sh [--local-macos] <version> <build-desktop-run-id>" >&2
    exit 1
fi
VERSION="${POSITIONAL[0]}"
RUN_ID="${POSITIONAL[1]}"
SOURCE_REPO="2716190547/zmark"
RELEASES_REPO="${ZMARK_RELEASES_REPO:-$SOURCE_REPO}"
RELEASE_KEY="${ZMARK_RELEASE_KEY:-$HOME/.config/zmark/release.key}"
RELEASE_NOTES="${ZMARK_RELEASE_NOTES:-$DIR/docs/releases/v$VERSION.md}"

if [ -z "$VERSION" ] || [[ ! "$RUN_ID" =~ ^[0-9]+$ ]]; then
    echo "usage: scripts/release.sh [--local-macos] <version> <build-desktop-run-id>" >&2
    exit 1
fi
if $LOCAL_MACOS; then
    HOST_OS="$(uname -s)"
    HOST_ARCH="$(uname -m)"
    if [ "$HOST_OS" != "Darwin" ] || [ "$HOST_ARCH" != "arm64" ]; then
        echo "error: --local-macos requires macOS arm64 (got $HOST_OS $HOST_ARCH)" >&2
        exit 1
    fi
fi

CARGO_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$DIR/crates/zmark_app/Cargo.toml" | head -n1)"
if [ "$VERSION" != "$CARGO_VERSION" ]; then
    echo "error: $VERSION does not match crates/zmark_app/Cargo.toml ($CARGO_VERSION)" >&2
    exit 1
fi
CHANNEL_ARGS=()
MACOS_FEED=latest.json
WINDOWS_FEED=latest-windows.json
FEED_ROUTE=latest/download
if [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+-beta\.[1-9][0-9]*$ ]]; then
    CHANNEL_ARGS=(--prerelease --latest=false)
    MACOS_FEED=beta.json
    WINDOWS_FEED=beta-windows.json
    FEED_ROUTE=download/beta
elif [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "error: use X.Y.Z for stable releases or X.Y.Z-beta.N for Beta releases" >&2
    exit 1
fi
if [ ! -f "$RELEASE_KEY" ]; then
    echo "error: release key not found at $RELEASE_KEY" >&2
    exit 1
fi
if [ ! -s "$RELEASE_NOTES" ]; then
    echo "error: release notes not found or empty: $RELEASE_NOTES" >&2
    exit 1
fi
if ! gh auth status >/dev/null 2>&1; then
    echo "error: gh is not authenticated" >&2
    exit 1
fi
VISIBILITY="$(gh repo view "$RELEASES_REPO" --json visibility -q .visibility)"
if [ "$VISIBILITY" != "PUBLIC" ]; then
    echo "error: $RELEASES_REPO must be public (got $VISIBILITY)" >&2
    exit 1
fi

SOURCE_COMMIT="$(git rev-parse HEAD)"
if $LOCAL_MACOS; then
    CI_COMMIT="$(gh api "repos/$SOURCE_REPO/actions/runs/$RUN_ID" --jq '
        select(.path == ".github/workflows/build-desktop.yml"
            and .head_repository.full_name == .repository.full_name
            and (.status != "completed" or .conclusion == "success")) | .head_sha
    ')"
    if [ "$CI_COMMIT" != "$SOURCE_COMMIT" ]; then
        echo "error: build-desktop run $RUN_ID must have succeeded for commit $SOURCE_COMMIT" >&2
        exit 1
    fi
    JOBS_OK="$(gh api "repos/$SOURCE_REPO/actions/runs/$RUN_ID/jobs?per_page=100" --jq '
        def passed(n): any(.jobs[]; .name == n and .status == "completed" and .conclusion == "success");
        (passed("licenses")
            and passed("Linux x86_64 (package)")
            and passed("Linux x86_64 (native-checks)")
            and passed("Windows x86_64 (package)")
            and passed("Windows x86_64 (native-checks)")
            and all(.jobs[]; .status != "completed" or .conclusion == "success"))
    ')"
    if [ "$JOBS_OK" != "true" ]; then
        echo "error: build-desktop run $RUN_ID must pass licenses, Linux, and Windows jobs (with no failed jobs) for --local-macos" >&2
        exit 1
    fi
else
    CI_COMMIT="$(gh api "repos/$SOURCE_REPO/actions/runs/$RUN_ID" --jq '
        select(.path == ".github/workflows/build-desktop.yml" and .status == "completed"
            and .conclusion == "success" and .head_repository.full_name == .repository.full_name) | .head_sha
    ')"
    if [ "$CI_COMMIT" != "$SOURCE_COMMIT" ]; then
        echo "error: build-desktop run $RUN_ID must have succeeded for commit $SOURCE_COMMIT" >&2
        exit 1
    fi
fi
if ! git diff --quiet HEAD --; then
    echo "error: commit tracked changes before publishing $SOURCE_COMMIT" >&2
    exit 1
fi

TARGET_ARGS=()
if [ "$RELEASES_REPO" = "$SOURCE_REPO" ]; then
    TAG="refs/tags/v$VERSION"
    REMOTE_TAG="$(git ls-remote "https://github.com/$SOURCE_REPO.git" "$TAG" "$TAG^{}" |
        awk -v tag="$TAG" '$2 == tag { raw=$1 } $2 == tag "^{}" { peeled=$1 } END { print (peeled ? peeled : raw) }')"
    if [ -n "$REMOTE_TAG" ] && [ "$REMOTE_TAG" != "$SOURCE_COMMIT" ]; then
        echo "error: existing tag v$VERSION points to $REMOTE_TAG instead of $SOURCE_COMMIT" >&2
        exit 1
    fi
    TARGET_ARGS=(--target "$SOURCE_COMMIT")
fi

VERIFY_DIR="$(mktemp -d)"
trap 'rm -rf "$VERIFY_DIR"' EXIT
MACOS_DIR="$VERIFY_DIR/ZMark-macos"
LINUX_DIR="$VERIFY_DIR/ZMark-linux-x86_64"
LICENSES_DIR="$VERIFY_DIR/ZMark-licenses"
WINDOWS_ASSET="$VERIFY_DIR/ZMark-windows-x86_64/ZMark-$VERSION-setup.exe"
MACOS_ZIP="$MACOS_DIR/ZMark-$VERSION-macos.zip"
DMG="$MACOS_DIR/ZMark-$VERSION.dmg"
LINUX_DEB="$LINUX_DIR/ZMark-$VERSION-linux-x86_64.deb"
LINUX_TAR="$LINUX_DIR/ZMark-$VERSION-linux-x86_64.tar.gz"
if $LOCAL_MACOS; then
    echo "==> Downloading licenses, Linux, and Windows artifacts from run $RUN_ID ($SOURCE_COMMIT)..."
    gh run download "$RUN_ID" --repo "$SOURCE_REPO" --dir "$VERIFY_DIR" \
        --name ZMark-licenses --name ZMark-linux-x86_64 --name ZMark-windows-x86_64
    for LICENSE in LICENSE-MIT LICENSE-APACHE LICENSE-LUCIDE THIRD-PARTY-NOTICES.html; do
        if [ ! -s "$LICENSES_DIR/$LICENSE" ]; then
            echo "error: run $RUN_ID is missing license file $LICENSE" >&2
            exit 1
        fi
    done
    for ASSET in "$WINDOWS_ASSET" "$LINUX_DEB"; do
        if [ ! -s "$ASSET" ]; then
            echo "error: run $RUN_ID is missing $(basename "$ASSET")" >&2
            exit 1
        fi
    done
else
    echo "==> Downloading desktop artifacts from run $RUN_ID ($SOURCE_COMMIT)..."
    gh run download "$RUN_ID" --repo "$SOURCE_REPO" --dir "$VERIFY_DIR" \
        --name ZMark-macos --name ZMark-linux-x86_64 --name ZMark-windows-x86_64
    for ASSET in "$MACOS_ZIP" "$WINDOWS_ASSET" "$LINUX_DEB"; do
        if [ ! -s "$ASSET" ]; then
            echo "error: run $RUN_ID is missing $(basename "$ASSET")" >&2
            exit 1
        fi
    done
fi

GATE_RECORD="$(git rev-parse --git-path zmark-full-gate)"
if [ -f "$GATE_RECORD" ] && [ "$(cat "$GATE_RECORD")" = "$SOURCE_COMMIT" ]; then
    echo "==> Reusing delivery gates for commit $SOURCE_COMMIT"
else
    ./scripts/full_gate.sh
    if [ ! -f "$GATE_RECORD" ] || [ "$(cat "$GATE_RECORD")" != "$SOURCE_COMMIT" ]; then
        echo "error: delivery gates did not record a pass for $SOURCE_COMMIT" >&2
        exit 1
    fi
fi

if $LOCAL_MACOS; then
    echo "==> Building macOS bundle locally with CI licenses from run $RUN_ID..."
    ZMARK_PACKAGED_LICENSES="$LICENSES_DIR" "$DIR/scripts/bundle_macos.sh"
    if [ ! -d "$DIR/target/bundle/ZMark.app" ]; then
        echo "error: local build did not produce target/bundle/ZMark.app" >&2
        exit 1
    fi
    mkdir -p "$MACOS_DIR"
    ditto -c -k --sequesterRsrc --keepParent "$DIR/target/bundle/ZMark.app" "$MACOS_ZIP"
fi

ZIP="$VERIFY_DIR/ZMark-$VERSION.zip"
mv "$MACOS_ZIP" "$ZIP"
ditto -x -k "$ZIP" "$VERIFY_DIR"
codesign --verify --deep --strict "$VERIFY_DIR/ZMark.app"
PACKAGED_VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$VERIFY_DIR/ZMark.app/Contents/Info.plist")"
if [ "$PACKAGED_VERSION" != "$VERSION" ]; then
    echo "error: packaged version $PACKAGED_VERSION != $VERSION" >&2
    exit 1
fi

if [ ! -s "$DMG" ] || [ ! -s "$DMG.sha256" ]; then
    echo "==> Building and verifying macOS DMG from verified ZMark.app..."
    DMG_STAGE="$VERIFY_DIR/dmg-stage"
    rm -rf "$DMG_STAGE"
    mkdir -p "$DMG_STAGE"
    ditto "$VERIFY_DIR/ZMark.app" "$DMG_STAGE/ZMark.app"
    ln -s /Applications "$DMG_STAGE/Applications"
    hdiutil create -volname "ZMark $VERSION" -srcfolder "$DMG_STAGE" \
        -ov -format UDZO "$DMG"
    hdiutil verify "$DMG"
    (cd "$MACOS_DIR" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
fi

if [ ! -s "$LINUX_TAR" ]; then
    echo "==> Repacking Linux tarball from $(basename "$LINUX_DEB")..."
    python3 "$DIR/scripts/deb_to_tarball.py" "$LINUX_DEB" "$LINUX_TAR"
fi
if [ ! -s "$LINUX_DIR/SHA256SUMS-linux" ]; then
    (cd "$LINUX_DIR" && shasum -a 256 "$(basename "$LINUX_DEB")" "$(basename "$LINUX_TAR")" > SHA256SUMS-linux)
fi

for ASSET in "$ZIP" "$WINDOWS_ASSET" "$DMG" "$DMG.sha256" "$LINUX_DEB" "$LINUX_TAR" "$LINUX_DIR/SHA256SUMS-linux"; do
    if [ ! -s "$ASSET" ]; then
        echo "error: release preparation is missing $(basename "$ASSET")" >&2
        exit 1
    fi
done
if [ "$(git rev-parse HEAD)" != "$SOURCE_COMMIT" ] || ! git diff --quiet HEAD --; then
    echo "error: the working tree changed during release preparation" >&2
    exit 1
fi

SHA256="$(shasum -a 256 "$ZIP" | awk '{print $1}')"
URL="https://github.com/$RELEASES_REPO/releases/download/v$VERSION/ZMark-$VERSION.zip"
PUBLISHED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
PAYLOAD="$VERIFY_DIR/payload.txt"
printf '%s\n%s\n%s\n%s' "$VERSION" "$URL" "$SHA256" "$PUBLISHED_AT" > "$PAYLOAD"
SIGNATURE="$(cargo run -q -p release_tool -- sign --key "$RELEASE_KEY" --payload-file "$PAYLOAD" | tr -d '\n')"
PUBLIC_KEY="$(cargo run -q -p release_tool -- pubkey --key "$RELEASE_KEY" | tr -d '\n')"
if [ "$PUBLIC_KEY" != "d2b3380214d08522d78227e369da57c19f6746ec96135cae65ae85e42053dda5" ]; then
    echo "error: release signing key does not match the app's public key" >&2
    exit 1
fi
cargo run -q -p release_tool -- verify --pubkey "$PUBLIC_KEY" --payload-file "$PAYLOAD" --sig "$SIGNATURE"

MANIFEST="$VERIFY_DIR/$MACOS_FEED"
cargo run -q -p release_tool -- manifest \
    --version "$VERSION" \
    --url "$URL" \
    --sha256 "$SHA256" \
    --published-at "$PUBLISHED_AT" \
    --signature "$SIGNATURE" > "$MANIFEST"

WINDOWS_SHA256="$(shasum -a 256 "$WINDOWS_ASSET" | awk '{print $1}')"
WINDOWS_URL="https://github.com/$RELEASES_REPO/releases/download/v$VERSION/ZMark-$VERSION-setup.exe"
printf '%s\n%s\n%s\n%s' "$VERSION" "$WINDOWS_URL" "$WINDOWS_SHA256" "$PUBLISHED_AT" > "$PAYLOAD"
WINDOWS_SIGNATURE="$(cargo run -q -p release_tool -- sign --key "$RELEASE_KEY" --payload-file "$PAYLOAD" | tr -d '\n')"
cargo run -q -p release_tool -- verify --pubkey "$PUBLIC_KEY" --payload-file "$PAYLOAD" --sig "$WINDOWS_SIGNATURE"
WINDOWS_MANIFEST="$VERIFY_DIR/$WINDOWS_FEED"
cargo run -q -p release_tool -- manifest --version "$VERSION" --url "$WINDOWS_URL" \
    --sha256 "$WINDOWS_SHA256" --published-at "$PUBLISHED_AT" --signature "$WINDOWS_SIGNATURE" > "$WINDOWS_MANIFEST"

RELEASE_ASSETS=(
    "$ZIP" "$MANIFEST" "$WINDOWS_ASSET" "$WINDOWS_MANIFEST"
    "$DMG" "$DMG.sha256" "$LINUX_DEB" "$LINUX_TAR" "$LINUX_DIR/SHA256SUMS-linux"
)
echo "==> Publishing v$VERSION to $RELEASES_REPO..."
gh release create "v$VERSION" \
    --repo "$RELEASES_REPO" \
    ${TARGET_ARGS[@]+"${TARGET_ARGS[@]}"} \
    ${CHANNEL_ARGS[@]+"${CHANNEL_ARGS[@]}"} \
    --title "ZMark v$VERSION" \
    --notes-file "$RELEASE_NOTES" \
    "${RELEASE_ASSETS[@]}"

echo "==> Verifying published release metadata..."
PUBLISHED_ASSETS="$(gh release view "v$VERSION" --repo "$RELEASES_REPO" --json assets \
    --jq '.assets[] | select(.state == "uploaded") | .name')"
for ASSET in "${RELEASE_ASSETS[@]}"; do
    if ! grep -Fxq "$(basename "$ASSET")" <<< "$PUBLISHED_ASSETS"; then
        echo "error: published release is missing $(basename "$ASSET")" >&2
        exit 1
    fi
done

if [ "$FEED_ROUTE" = download/beta ]; then
    echo "==> Updating the opt-in Beta feed..."
    if FEED_RELEASE="$(gh release view beta --repo "$RELEASES_REPO" --json isPrerelease,isDraft \
        --jq '.isPrerelease and (.isDraft | not)' 2>/dev/null)"; then
        if [ "$FEED_RELEASE" != true ]; then
            echo "error: existing beta feed release must be a public prerelease" >&2
            exit 1
        fi
        gh release upload beta "$MANIFEST" "$WINDOWS_MANIFEST" --repo "$RELEASES_REPO" --clobber
    else
        gh release create beta "$MANIFEST" "$WINDOWS_MANIFEST" --repo "$RELEASES_REPO" \
            ${TARGET_ARGS[@]+"${TARGET_ARGS[@]}"} --prerelease --latest=false \
            --title "ZMark Beta update feed" --notes "Signed update manifests for the opt-in ZMark Beta channel. Download installers from the matching versioned prerelease."
    fi
    FEED_ASSETS="$(gh release view beta --repo "$RELEASES_REPO" --json assets,isPrerelease,isDraft \
        --jq 'select(.isPrerelease and (.isDraft | not)) | .assets[] | select(.state == "uploaded") | .name')"
    for ASSET in "$MACOS_FEED" "$WINDOWS_FEED"; do
        if ! grep -Fxq "$ASSET" <<< "$FEED_ASSETS"; then
            echo "error: Beta feed is missing $ASSET" >&2
            exit 1
        fi
    done
fi
echo "==> ZMark v$VERSION published"
echo "    feed: https://github.com/$RELEASES_REPO/releases/$FEED_ROUTE/$MACOS_FEED"
echo "    zip:  $URL"
echo "    sha256: $SHA256"
echo "    assets: ${#RELEASE_ASSETS[@]} verified"
