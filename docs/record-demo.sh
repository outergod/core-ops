#!/usr/bin/env bash
# Re-record the README demo: plan, apply and a converged re-plan of
# examples/01-caddy-whoami on a disposable Fedora CoreOS guest.
#
# Usage (inside `nix develop`, from the repository root):
#   docs/record-demo.sh <ssh-target>        # e.g. core@192.0.2.10
#
# The guest must allow passwordless sudo for the SSH user and reach the
# container registries. A retained verification guest works:
#   core-ops-verify run --scenario <boot-only scenario> --debug
# The script installs target/release/core-ops as /usr/local/bin/core-ops
# and copies the example to ~/demo on the guest, then writes
# docs/assets/core-ops-demo.cast and docs/assets/core-ops-demo.gif.
# Never point it at a host you care about: apply starts containers.

set -euo pipefail

target="${1:?usage: docs/record-demo.sh <ssh-target>}"
cd "$(dirname "${BASH_SOURCE[0]}")/.."

cast=docs/assets/core-ops-demo.cast
gif=docs/assets/core-ops-demo.gif
# Guests are disposable, so trust the host key on first use, per run.
known_hosts=$(mktemp)
script=$(mktemp)
binary=$(mktemp)
trap 'rm -f "$known_hosts" "$script" "$binary"' EXIT
ssh_opts=(-o StrictHostKeyChecking=accept-new -o "UserKnownHostsFile=$known_hosts" -o LogLevel=ERROR)

cargo build --release --locked --bin core-ops
cp target/release/core-ops "$binary"
# A dev-shell build loads glibc from /nix/store, which the guest lacks.
if [[ $(patchelf --print-interpreter "$binary") == /nix/* ]]; then
  patchelf --set-interpreter /lib64/ld-linux-x86-64.so.2 \
    --set-rpath /lib64:/usr/lib64 "$binary"
fi
scp "${ssh_opts[@]}" -q "$binary" "$target:/tmp/core-ops"
ssh "${ssh_opts[@]}" "$target" 'set -e
  sudo install -m 0755 /tmp/core-ops /usr/local/bin/core-ops
  core-ops --version
  rm -rf ~/demo && mkdir -p ~/demo/examples'
scp "${ssh_opts[@]}" -q -r examples/01-caddy-whoami "$target:demo/examples/"

# Each beat prints a fixed prompt, then runs the command on the guest
# with a TTY so core-ops colors its output.
cat >"$script" <<EOF
beat() {
  printf '\033[1mop@fcos\033[0m \$ %s\n' "\$1"
  sleep 1
  ssh ${ssh_opts[*]} -t -q $target "cd ~/demo && \$1"
  sleep 2
}
beat 'sudo core-ops plan --source-repo examples/01-caddy-whoami --host example'
beat 'sudo core-ops apply --source-repo examples/01-caddy-whoami --host example'
beat 'sudo core-ops plan --source-repo examples/01-caddy-whoami --host example'
beat 'systemctl is-active caddy whoami'
EOF

mkdir -p docs/assets
asciinema rec --overwrite --idle-time-limit=2 --rows=36 --cols=110 \
  --command "bash --noprofile --norc $script" "$cast"
# sudo on recent systemd emits OSC 3008 context markers carrying the
# guest's hostname, machine ID and boot ID; they render as nothing.
sed -i 's/\\u001b\]3008;[^\\]*\\u001b\\\\//g' "$cast"
agg --idle-time-limit 2 --last-frame-duration 5 "$cast" "$gif"
echo "Wrote $cast and $gif ($(wc -c <"$gif") bytes)"
