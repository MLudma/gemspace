#!/usr/bin/env bash
# The content-update loop: push code, rebuild whelp on the VPS, reinstall.
# No wyrm daemon restart needed (each gemini request execs whelp fresh).
#
# Run from anywhere on your laptop:
#     ./republish.sh
#
# Override the SSH host via env var:
#     WYRM_HOST=otheralias ./republish.sh
#
# For wyrm daemon updates (not whelp content), edit and re-run install.sh on the VPS,
# then `sudo systemctl restart wyrm`.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

HOST="${WYRM_HOST:-pulao}"

# 1. push the code
"$SCRIPT_DIR/push.sh"

# 2. rebuild + reinstall whelp on the VPS
echo "[republish] rebuilding whelp on $HOST"
ssh -t "$HOST" '
set -euo pipefail
cd ~/gemspace
. "$HOME/.cargo/env" 2>/dev/null || true
cargo build --release -p whelp
sudo install -o wyrm -g wyrm -m 0755 target/release/whelp /var/lib/wyrm/whelp
'

echo "[republish] done. next gemini request runs the new whelp."

read -p "[republish] Do you want to signal Antenna to fetch the updated RSS feed? (y/n) " -n 1 -r
echo ""
if [[ $REPLY =~ ^[Yy]$ ]]; then
    echo "[republish] Signaling Antenna..."
    FEED_URL="gemini://i-am.love/rss.xml"

    if command -v gemget &> /dev/null; then
        gemget "gemini://warmedal.se/~antenna/submit?$FEED_URL" > /dev/null 2>&1
    else
        # Encode URL for query parameter (simple percent encoding)
        ENCODED=$(printf "%s" "$FEED_URL" | sed 's/:/%3A/g; s/\//%2F/g')
        curl -s "https://portal.mozz.us/gemini/warmedal.se/~antenna/submit?$ENCODED" > /dev/null
    fi

    if [ $? -eq 0 ]; then
        echo "[republish] Antenna signalled successfully."
    else
        echo "[republish] Failed to signal Antenna (check network or client)."
    fi
else
    echo "[republish] Skipping Antenna signal."
fi
