#!/usr/bin/env bash
# Bump the version in Cargo.toml, push the commit and the annotated tag,
# then trigger the release pipeline via `gh`.
# This script is the ONLY place that creates the release tag.
# Requires: git, gh (authenticated).
set -euo pipefail

LEVEL="${1:-patch}"
CARGO_TOML="Cargo.toml"
WORKFLOW=".github/workflows/deploy.yml"

err() { echo -e "❌ $*" >&2; exit 1; }
[ -f "$CARGO_TOML" ] || err "Cargo.toml not found (run from the project root)"
command -v gh >/dev/null || err "gh CLI required (https://cli.github.com)"
command -v git >/dev/null || err "git required"

CURRENT=$(awk -F'"' '/^version[[:space:]]*=/ {print $2; exit}' "$CARGO_TOML")
[ -n "$CURRENT" ] || err "Version not found in $CARGO_TOML"

# Compute the next version
case "$LEVEL" in
  major) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%d.%s.%s", $1+1,0,0}') ;;
  minor) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%s.%d.%d", $1, $2+1,0}') ;;
  patch) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%s.%s.%d", $1,$2,$3+1}') ;;
  *)     NEXT="$LEVEL" ;;  # explicit version: 1.2.3
esac
if ! [[ "$NEXT" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]]; then
  err "Invalid version: '$NEXT' (expected X.Y.Z[-pre][+build] or patch|minor|major)"
fi

echo "   Current version: $CURRENT"
echo "-> Next version   : $NEXT (tag v$NEXT)"

# Git safety checks
git rev-parse --is-inside-work-tree >/dev/null || err "Not inside a git repository"
[ -z "$(git status --porcelain)" ] || err "Working tree is dirty — commit/stash first"

# The tag must not exist yet, neither locally nor on the remote
if git rev-parse -q --verify "refs/tags/v$NEXT" >/dev/null; then
  err "Tag v$NEXT already exists locally — pick a newer version"
fi
if git ls-remote --tags origin "refs/tags/v$NEXT" | grep -q .; then
  err "Tag v$NEXT already exists on origin — pick a newer version"
fi

BRANCH=$(git branch --show-current)
if [ "$BRANCH" != "main" ]; then
  read -rp "   Current branch is '$BRANCH' (expected main). Continue? [y/N] " ok
  [[ "${ok:-N}" =~ ^[Yy]$ ]] || err "Aborted on branch $BRANCH"
fi

read -rp "🚀 Release v$NEXT from '$BRANCH'? [y/N] " CONFIRM
[[ "$CONFIRM" =~ ^[Yy]$ ]] || err "Cancelled"

# Update Cargo.toml (compatible with GNU sed and BSD/macOS)
awk -v v="$NEXT" '/^version[[:space:]]*=/ {print "version = \"" v "\""; next} {print}' \
  "$CARGO_TOML" > "$CARGO_TOML.tmp" && mv "$CARGO_TOML.tmp" "$CARGO_TOML"

# Sync Cargo.lock if present (cargo-edit recommended)
if [ -f Cargo.lock ]; then
  if command -v cargo-set-version >/dev/null; then
    cargo set-version --workspace "$NEXT"
  else
    PKG=$(awk -F'"' '/^name[[:space:]]*=/ {print $2; exit}' "$CARGO_TOML")
    cargo update -p "$PKG" || true
  fi
fi

git add "$CARGO_TOML"
[ -f Cargo.lock ] && git add Cargo.lock
git commit -m "chore(release): bump version to $NEXT"

if ! git push origin "$BRANCH"; then
  err "Branch push failed (branch behind origin? Try: git pull --rebase && retry)"
fi

# Create and push the annotated tag BEFORE triggering the workflow;
# the release job fails if this tag is missing.
git tag -a "v$NEXT" -m "Release v$NEXT"
if ! git push origin "v$NEXT"; then
  err "Failed to push tag v$NEXT (branch was pushed; delete or push the tag manually)"
fi

echo "-> Triggering the release pipeline..."
gh workflow run "$WORKFLOW" --ref "$BRANCH"

REPO=$(gh repo view --json nameWithOwner -q .nameWithOwner)
echo ""
echo "📦 Once CI finishes, the release will be at:"
echo "   https://github.com/$REPO/releases/tag/v$NEXT"
echo ""
echo "ℹ️  On macOS, unsigned binaries will trigger a Gatekeeper warning."
echo "   Tell users to: right-click the file -> 'Open', or:"
echo "   sudo xattr -dr com.apple.quarantine /path/to/cnv-bichat-x86_64-apple-darwin"
