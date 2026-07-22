#!/usr/bin/env bash
# wyrm + whelp installer for Rocky Linux 9.
# Idempotent. Safe to re-run.
#
# Usage:
#   On your laptop:
#     ./push.sh
#   On the VPS:
#     ssh pulao
#     cd ~/gemspace
#     ./install.sh

set -euo pipefail

HOSTNAME="${HOSTNAME_OVERRIDE:-i-am.love}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEPLOY_DIR="$REPO_ROOT/crates/wyrm/deploy"

cd "$REPO_ROOT"

log() { printf '[wyrm-install] %s\n' "$*" >&2; }

# --- privilege checks ---
if [[ $EUID -eq 0 ]]; then
    log "don't run this as root. use a regular user with sudo (cargo as root makes a mess of target/ ownership)."
    exit 1
fi

if ! sudo -v; then
    log "sudo access required. either get sudo for this user or run a privileged step manually."
    exit 1
fi

# Keep sudo cached for the rest of the run so the build doesn't get interrupted by a prompt.
( while true; do sudo -v; sleep 50; done ) &
SUDO_KEEPALIVE_PID=$!
trap 'kill "$SUDO_KEEPALIVE_PID" 2>/dev/null || true' EXIT

# --- prereq packages ---
log "installing dnf packages"
sudo dnf install -y git gcc openssl-devel rsync >/dev/null

# --- rust ---
if ! command -v cargo >/dev/null 2>&1; then
    log "installing rust toolchain"
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y >/dev/null
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
    log "cargo still not found after rust install; bailing"
    exit 1
fi

# --- build ---
log "building wyrm + whelp (release)"
cargo build --release --workspace

# --- /etc dirs ---
log "ensuring /etc dirs exist"
sudo mkdir -p /etc/sysusers.d /etc/tmpfiles.d /etc/wyrm

# --- systemd configs ---
log "installing systemd unit, sysusers, tmpfiles"
sudo install -m 0644 "$DEPLOY_DIR/wyrm.service"           /etc/systemd/system/wyrm.service
sudo install -m 0644 "$DEPLOY_DIR/sysusers.d/wyrm.conf"   /etc/sysusers.d/wyrm.conf
sudo install -m 0644 "$DEPLOY_DIR/tmpfiles.d/wyrm.conf"   /etc/tmpfiles.d/wyrm.conf

# --- create user + runtime dirs ---
log "applying systemd-sysusers + tmpfiles"
sudo systemd-sysusers
sudo systemd-tmpfiles --create

# --- binaries ---
log "installing wyrm binary"
sudo install -m 0755 target/release/wyrm /usr/local/bin/wyrm

log "installing whelp binary"
sudo install -o wyrm -g wyrm -m 0755 target/release/whelp /var/lib/wyrm/whelp

sudo mkdir -p /var/lib/wyrm/guestbook
sudo chown wyrm:wyrm /var/lib/wyrm/guestbook

# --- config (don't clobber if already there) ---
if [[ ! -f /etc/wyrm/config.toml ]]; then
    log "installing default config.toml"
    sudo install -o root -g wyrm -m 0644 "$DEPLOY_DIR/config.toml.example" /etc/wyrm/config.toml
else
    log "config.toml already exists, leaving alone"
fi

# --- TLS cert (don't regenerate if already there) ---
if [[ ! -f /etc/wyrm/cert.pem ]] || [[ ! -f /etc/wyrm/key.pem ]]; then
    log "generating self-signed TLS cert for $HOSTNAME"
    sudo /usr/local/bin/wyrm gen-cert --hostname "$HOSTNAME" --out-dir /etc/wyrm
    sudo chown wyrm:wyrm /etc/wyrm/cert.pem /etc/wyrm/key.pem
    sudo chmod 0640 /etc/wyrm/cert.pem /etc/wyrm/key.pem
else
    log "cert + key already present, leaving alone (delete them to regenerate)"
fi

# --- firewall ---
if command -v firewall-cmd >/dev/null 2>&1; then
    log "installing gemini firewalld service definition"
    sudo install -m 0644 "$DEPLOY_DIR/firewalld/gemini.xml" /etc/firewalld/services/gemini.xml

    log "reloading firewalld so it picks up the new service"
    sudo firewall-cmd --reload >/dev/null

    log "adding gemini service to the default zone"
    sudo firewall-cmd --permanent --add-service=gemini >/dev/null
    sudo firewall-cmd --reload >/dev/null
else
    log "firewalld not present, skipping firewall (open port 1965 yourself)"
fi

# --- enable + start ---
log "enabling and starting wyrm.service"
sudo systemctl daemon-reload
sudo systemctl enable --now wyrm.service

# --- summary ---
echo
log "done. quick checks:"
echo "  sudo systemctl status wyrm"
echo "  sudo journalctl -u wyrm -f"
echo
log "test from your laptop:"
echo "  gmni gemini://$HOSTNAME/"
echo
log "to push a content/code update later:"
echo "  rsync -av --exclude target --exclude .git ./ pulao:~/gemspace/"
echo "  ssh pulao 'cd ~/gemspace && cargo build --release -p whelp && sudo install -o wyrm -g wyrm -m 0755 target/release/whelp /var/lib/wyrm/whelp'"
echo
log "(or set up rrsync ingress per deploy/README.md for binary-only pushes)"
