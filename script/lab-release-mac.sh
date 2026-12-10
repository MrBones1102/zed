#!/usr/bin/env bash
# Builds a lab release of Zed for macOS as a DMG.
#
# Usage: script/lab-release-mac.sh lab-vX.Y.Z-N [--upload]
#
# Builds the commit the release tag points to, as the "preview" channel with auto-update
# disabled (so it runs next to official Zed and never replaces itself with an official
# release), for this Mac's architecture. The DMG is ad-hoc signed, not notarized.
#
# The DMG ends up in target/lab-release/. With --upload, it is attached to the existing
# GitHub release, which needs the GitHub CLI and write access to the fork.
#
# See MAC_BUILD.md for the one-time setup.

set -euo pipefail

repo="MrBones1102/zed"
tag="${1:-}"
upload=false
if [[ "${2:-}" == "--upload" ]]; then
    upload=true
fi

if [[ ! "$tag" =~ ^lab-v[0-9]+\.[0-9]+\.[0-9]+-[0-9]+$ ]]; then
    echo "Usage: $0 lab-vX.Y.Z-N [--upload]" >&2
    exit 1
fi
if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "This script only runs on macOS." >&2
    exit 1
fi

cd "$(dirname "$0")/.."

git fetch --quiet origin tag "$tag"
tag_commit=$(git rev-parse "$tag^{commit}")
# Build from lab/main rather than the tag itself, so this script and its docs are present,
# but only if the code is unchanged since the tag. That keeps the Mac and Windows builds of
# a release identical.
if ! git merge-base --is-ancestor "$tag_commit" HEAD; then
    echo "HEAD doesn't contain $tag. Run: git checkout lab/main && git pull" >&2
    exit 1
fi
changed_since_tag=$(git diff --name-only "$tag_commit" HEAD -- . ':(exclude)*.md' ':(exclude)script/lab-release*')
if [[ -n "$changed_since_tag" ]]; then
    echo "Code has changed since $tag, so this wouldn't match the release:" >&2
    echo "$changed_since_tag" >&2
    echo "Ask the fork maintainer which release to build." >&2
    exit 1
fi
if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
    echo "There are uncommitted changes. Commit or stash them first." >&2
    exit 1
fi

for tool in xcrun cargo rustup npm curl; do
    if ! command -v "$tool" > /dev/null; then
        echo "Missing '$tool'. See MAC_BUILD.md for the setup steps." >&2
        exit 1
    fi
done

case "$(uname -m)" in
    arm64) arch="aarch64" ;;
    x86_64) arch="x86_64" ;;
    *) echo "Unsupported Mac architecture $(uname -m)" >&2; exit 1 ;;
esac

# script/bundle-mac reads the channel from this file, not from the environment.
channel_file="crates/zed/RELEASE_CHANNEL"
cp "$channel_file" "$channel_file.lab-backup"
restore_channel() {
    mv "$channel_file.lab-backup" "$channel_file"
}
trap restore_channel EXIT
echo "preview" > "$channel_file"

# Compiled in: disables auto-update, which would otherwise install official Zed over this build.
export ZED_UPDATE_EXPLANATION="This is the lab build of Zed. Get new versions from https://github.com/$repo/releases"

script/bundle-mac

target_triple="${arch}-apple-darwin"
built_dmg="target/${target_triple}/release/Zed-${arch}.dmg"
output_dir="target/lab-release"
output_dmg="${output_dir}/zed-${tag}-macos-${arch}.dmg"
mkdir -p "$output_dir"
cp "$built_dmg" "$output_dmg"
echo "Packaged $output_dmg ($(du -h "$output_dmg" | cut -f1))"

if [[ "$upload" == true ]]; then
    gh release upload "$tag" "$output_dmg" --repo "$repo"
    echo "Uploaded to https://github.com/$repo/releases/tag/$tag"
else
    echo "Send this file to the fork maintainer, or re-run with --upload if you have write access."
fi
