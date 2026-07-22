# wyrm deployment

## Prerequisites

- Rocky Linux 9 VPS.
- `rsync` package installed (provides `rrsync` at `/usr/share/doc/rsync/support/rrsync`).
- DNS A and AAAA records for `i-am.love` pointing at the VPS.
- Port 1965/tcp open in firewalld (see Firewall section).
- Rust toolchain installed on the operator's local dev machine (for building whelp).

## Build

### Build wyrm (one-time, on the VPS)

```sh
# install Rust toolchain if not present
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

git clone <repo> gemspace && cd gemspace
cargo build --release -p wyrm
```

### Build whelp (on local dev machine)

On Linux:

```sh
cargo build --release -p whelp
```

From a non-Linux dev machine (cross-compile to the VPS target):

```sh
cross --target x86_64-unknown-linux-musl build --release -p whelp
```

Alternatively, clone the repo on the VPS and build whelp there once during initial setup, then switch to local cross-compilation for subsequent updates.

## Install

Run the following steps in order as root.

1. Copy the wyrm binary:

   ```sh
   install -o root -g root -m 0755 target/release/wyrm /usr/local/bin/wyrm
   ```

2. Install systemd unit:

   ```sh
   install -o root -g root -m 0644 deploy/wyrm.service /etc/systemd/system/wyrm.service
   ```

3. Install sysusers and tmpfiles snippets:

   ```sh
   install -o root -g root -m 0644 deploy/sysusers.d/wyrm.conf /etc/sysusers.d/wyrm.conf
   install -o root -g root -m 0644 deploy/tmpfiles.d/wyrm.conf /etc/tmpfiles.d/wyrm.conf
   ```

4. Create the wyrm system user and runtime directories:

   ```sh
   systemd-sysusers
   systemd-tmpfiles --create
   ```

5. Install config. Copy `deploy/config.toml.example` to `/etc/wyrm/config.toml` and edit as needed (at minimum, set `hostname`):

   ```sh
   mkdir -p /etc/wyrm
   install -o root -g wyrm -m 0644 deploy/config.toml.example /etc/wyrm/config.toml
   ```

6. Generate (or install) the TLS certificate and key (see Cert generation below):

   ```sh
   chown wyrm:wyrm /etc/wyrm/cert.pem /etc/wyrm/key.pem
   chmod 640 /etc/wyrm/cert.pem /etc/wyrm/key.pem
   ```

7. Install the initial whelp binary. Build locally (see Build section above), then push:

   ```sh
   rsync -av target/release/whelp wyrm@i-am.love:/whelp
   ```

   The path `/whelp` is relative to the rrsync chroot (`/var/lib/wyrm/`), so the binary lands at `/var/lib/wyrm/whelp`. This is the same command used for all subsequent content updates.

8. Drop the whelp public key into the authorized_keys file:

   ```sh
   # Copy deploy/authorized_keys.example, then replace the placeholder pubkey with the real one.
   install -o wyrm -g wyrm -m 0600 /dev/null /var/lib/wyrm/.ssh/authorized_keys
   # Append the actual key line:
   echo 'restrict,command="/usr/share/doc/rsync/support/rrsync -wo /var/lib/wyrm" ssh-ed25519 <PUBKEY> whelp@hostname' \
     >> /var/lib/wyrm/.ssh/authorized_keys
   ```

9. Install the sshd hardening snippet. Edit `deploy/sshd_config.d/10-wyrm-hardening.conf` first to replace `<admin-user>` with the operator's account name, then:

   ```sh
   install -o root -g root -m 0644 deploy/sshd_config.d/10-wyrm-hardening.conf \
     /etc/ssh/sshd_config.d/10-wyrm-hardening.conf
   systemctl reload sshd
   ```

10. Enable and start the daemon:

    ```sh
    systemctl daemon-reload
    systemctl enable --now wyrm
    ```

## Cert generation

Use the built-in subcommand:

```sh
wyrm gen-cert --hostname i-am.love --out-dir /etc/wyrm
chown wyrm:wyrm /etc/wyrm/cert.pem /etc/wyrm/key.pem
chmod 640 /etc/wyrm/cert.pem /etc/wyrm/key.pem
```

Fallback with openssl (ECDSA P-256, 10-year, self-signed):

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 \
  -keyout /etc/wyrm/key.pem -out /etc/wyrm/cert.pem \
  -days 3650 -nodes -subj "/CN=i-am.love" \
  -addext "subjectAltName=DNS:i-am.love"
chown wyrm:wyrm /etc/wyrm/cert.pem /etc/wyrm/key.pem
chmod 640 /etc/wyrm/cert.pem /etc/wyrm/key.pem
```

## Firewall

```sh
firewall-cmd --permanent --add-port=1965/tcp
firewall-cmd --reload
```

## Verification

Check service status and live logs:

```sh
systemctl status wyrm
journalctl -u wyrm -f
```

Probe the TLS endpoint (expect `Verify return code: 18 (self signed certificate)`):

```sh
openssl s_client -connect i-am.love:1965 -servername i-am.love
```

Test with a real Gemini client. The home page is baked into whelp, so after pushing the binary it should respond immediately:

```sh
gmni gemini://i-am.love/          # expect status 20 + body
gmni gemini://i-am.love/missing   # expect status 51
amfora gemini://i-am.love/
```

Test rsync ingress (interactive SSH must be refused):

```sh
ssh wyrm@i-am.love                              # must be refused
rsync -av target/release/whelp wyrm@i-am.love:/whelp   # must succeed
```

The `/whelp` path is relative to the rrsync chroot, landing at `/var/lib/wyrm/whelp`. After the rsync completes, the next request to wyrm execs the new binary.

## Updating content

Content lives in `crates/whelp/pages/` and in Rust handler functions under `crates/whelp/src/handlers/`. To publish a change:

1. Edit source files locally.
2. Rebuild whelp:

   ```sh
   cargo build --release -p whelp
   # or, cross-compiling from a non-Linux machine:
   cross --target x86_64-unknown-linux-musl build --release -p whelp
   ```

3. Push the binary:

   ```sh
   rsync -av target/release/whelp wyrm@i-am.love:/whelp
   ```

No daemon restart needed. Wyrm execs whelp fresh per request, so the next incoming request picks up the new binary automatically.
