#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "Uso: ./scripts/release.sh <patch|minor|major|X.Y.Z> [\"Notas opcionales\"]"
  exit 1
fi

TARGET="$1"
NOTES="${2:-}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  echo "Error: tu árbol Git tiene cambios sin comitear. Haz commit o stash antes de lanzar una release."
  exit 1
fi

echo "==> Sincronizando origin/develop y origin/main..."
git fetch origin --tags
git checkout develop
git pull --ff-only origin develop

META="$(python3 scripts/prepare-release.py "$TARGET" --notes "$NOTES")"
echo "$META"
NEW_VERSION="$(echo "$META" | awk -F= '/^NEW_VERSION=/{print $2}')"
RELEASE_TAG="$(echo "$META" | awk -F= '/^RELEASE_TAG=/{print $2}')"

if git rev-parse -q --verify "refs/tags/${RELEASE_TAG}" >/dev/null; then
  echo "Error: el tag ${RELEASE_TAG} ya existe."
  git checkout -- .
  exit 1
fi

echo "==> Validando sintaxis JS, i18n y batería completa de tests..."
find gui/ui -name '*.js' -exec node --check {} +
node scripts/check-i18n.mjs
cargo test --workspace

echo "==> Comiteando release ${RELEASE_TAG} en develop..."
git add -u
git commit -m "release: ${RELEASE_TAG}"

echo "==> Integrando develop -> main..."
git checkout main
git pull --ff-only origin main
git merge --no-ff develop -m "Merge branch 'develop' for ${RELEASE_TAG}"

echo "==> Creando tag ${RELEASE_TAG} y subiendo a origin..."
git tag -a "$RELEASE_TAG" -m "Release ${RELEASE_TAG}"
git push origin develop main
git push origin "$RELEASE_TAG"

echo "==> Volviendo a develop..."
git checkout develop

echo "✅ Release ${RELEASE_TAG} lanzada. GitHub Actions generará y publicará los instaladores en Releases."
