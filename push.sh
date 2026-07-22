#!/usr/bin/env bash
# Push the gemspace workspace from your laptop to the VPS.
# Code only; build artefacts and git history excluded.
#
# Run from anywhere on your laptop:
#     ./push.sh
#
# Override the SSH host via env var:
#     WYRM_HOST=otheralias ./push.sh

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

HOST="${WYRM_HOST:-pulao}"
DEST="${WYRM_DEST:-~/gemspace/}"

echo "[push] $REPO_ROOT  →  $HOST:$DEST"

rsync -av --delete \
    --exclude target \
    --exclude .git \
    "$REPO_ROOT/" \
    "$HOST:$DEST"

echo "[push] done."
