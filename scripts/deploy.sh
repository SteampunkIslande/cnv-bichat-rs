#!/usr/bin/env bash
# Incrémente la version dans Cargo.toml, pousse le commit et déclenche
# le pipeline de release via `gh`. Nécessite: git, gh authentifiés.
set -euo pipefail

LEVEL="${1:-patch}"
CARGO_TOML="Cargo.toml"
WORKFLOW=".github/workflows/deploy.yml"

err() { echo -e "❌ $*" >&2; exit 1; }
[ -f "$CARGO_TOML" ] || err "Cargo.toml introuvable (lancer depuis la racine du projet)"
command -v gh >/dev/null || err "gh CLI requis (https://cli.github.com)"

CURRENT=$(awk -F'"' '/^version[[:space:]]*=/ {print $2; exit}' "$CARGO_TOML")
[ -n "$CURRENT" ] || err "Version introuvable dans $CARGO_TOML"

# Calcul de la nouvelle version
case "$LEVEL" in
  major) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%d.%s.%s", $1+1,0,0}') ;;
  minor) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%s.%d.%d", $1, $2+1,0}') ;;
  patch) NEXT=$(echo "$CURRENT" | awk -F. '{printf "%s.%s.%d", $1,$2,$3+1}') ;;
  *)     NEXT="$LEVEL" ;;  # version explicite: 1.2.3
esac
if ! [[ "$NEXT" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]]; then
  err "Version invalide: '$NEXT' (attendu X.Y.Z[-pre][+build] ou patch|minor|major)"
fi

echo "   Version actuelle : $CURRENT"
echo "-> Nouvelle version : $NEXT (tag v$NEXT)"

# Garde-fous Git
git rev-parse --is-inside-work-tree >/dev/null || err "Pas dans un dépôt git"
[ -n "$(git status --porcelain)" ] && err "Arbre de travail sale — commit/stash d'abord"
BRANCH=$(git branch --show-current)
if [ "$BRANCH" != "main" ] && ! read -rp "   Branche courante = '$BRANCH' (attendu main). Continuer ? [y/N] " ok \
  || [[ ! "${ok:-N}" =~ ^[Yy]$ ]]; then
  err "Abandonné sur la branche $BRANCH"
fi

read -rp "🚀 Déployer v$NEXT depuis '$BRANCH' ? [y/N] " CONFIRM
[[ "$CONFIRM" =~ ^[Yy]$ ]] || err "Annulé"

# Mise à jour du Cargo.toml (compatible GNU sed et BSD/macOS)
awk -v v="$NEXT" '/^version[[:space:]]*=/ {print "version = \"" v "\""; next} {print}' \
  "$CARGO_TOML" > "$CARGO_TOML.tmp" && mv "$CARGO_TOML.tmp" "$CARGO_TOML"

# Synchronise le Cargo.lock si présent (cargo-edit recommandé)
if [ -f Cargo.lock ]; then
  if command -v cargo-set-version >/dev/null; then
    cargo set-version --workspace "$NEXT"
  else
    PKG=$(awk -F'"' '/^name[[:space:]]*=/ {print $2; exit}' "$CARGO_TOML")
    cargo update -p "$PKG" || true
  fi
fi

git add "$CARGO_TOML" Cargo.lock
git commit -m "chore(release): bump version to $NEXT"

if ! git push origin "$BRANCH"; then
  err "Échec du push (branche derrière l'origin ? Essaie: git pull --rebase && relance)"
fi

echo "-> Déclenchement du pipeline de release..."
gh workflow run "$WORKFLOW" --ref "$BRANCH" -f skip_confirm=true

REPO=$(gh repo view --json nameWithOwner -q .nameWithOwner)
echo ""
echo "📦 À l'issue du CI, la release sera ici :"
echo "   https://github.com/$REPO/releases/tag/v$NEXT"
echo ""
echo "ℹ️  Côté macOS, les binaires non notarisés déclencheront un avertissement Gatekeeper."
echo "   Instructions pour l'utilisateur : clic droit sur le fichier → 'Ouvrir', ou :"
echo "   sudo xattr -dr com.apple.quarantine /path/to/cnv-bichat-x86_64-apple-darwin"