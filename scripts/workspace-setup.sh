#!/usr/bin/env bash
#
# Purpose: prepare a fresh workspace checkout of this repository. This is the
#          scripts.setup entry in orca.yaml, run once per workspace with the
#          worktree root as the working directory.
#
# Usage:   run by Orca on workspace creation, and by
#            orca vm env doctor --run-setup
#          to check it still exits 0. To run it by hand, stand in the checkout
#          you want prepared.
#
# It installs no toolchain on a machine that has none. The environment image
# carries the compiler (provisioned from this repository's Cargo.toml), so a
# missing cargo means the workspace is running somewhere else, and the run
# should say so instead of spending minutes repairing a machine nobody
# provisioned.

set -euo pipefail

warn() { printf 'warn %s\n' "$*" >&2; }

if ! command -v cargo >/dev/null 2>&1; then
  printf 'cargo is not on PATH. This workspace is not running in a provisioned\n' >&2
  printf 'environment: run it on the Multipass workspace, or install the\n' >&2
  printf 'toolchain from rust-toolchain.toml on this machine.\n' >&2
  exit 1
fi

# rust-toolchain.toml names the channel. Cargo installs a missing one on first
# use, which is a minute of silence on a cold image, so say what is happening.
channel="$(awk -F'"' '/^[[:space:]]*channel[[:space:]]*=/{print $2; exit}' rust-toolchain.toml 2>/dev/null || true)"
if [ -n "$channel" ] && command -v rustup >/dev/null 2>&1; then
  if ! rustup toolchain list | grep -q "^$channel"; then
    printf 'installing the pinned toolchain %s\n' "$channel" >&2
    rustup toolchain install "$channel" --component rustfmt --component clippy
  fi
fi

# Fetch now so the first build in this workspace does not spend its first
# minute downloading crates.
cargo fetch --quiet

# The MCP server in .vibe/config.toml and every hook in .vibe/hooks.toml run
# ./facty, which execs target/{release,debug}/facty and stops with a build hint
# when neither is there. A fresh workspace has no target/ at all, and inside a
# session that reads as a server that failed to connect plus a session_start
# hook that failed — two errors with one cause, and the workspace looks broken
# when the only thing missing is the binary. So the binary is part of what a
# usable workspace needs. Debug, because this is a working checkout; cargo keeps
# it incremental, so a re-run costs about a second.
cargo build -p facty-cli

if ! command -v vibe >/dev/null 2>&1; then
  warn "no agent CLI on PATH; the workspace is ready for cargo but not for a session"
fi

# The Orca skills are how a session in this environment learns the tools around
# it: worktrees, terminals, orchestration, tickets. The CLI that ships them
# arrives with the Orca runtime, so this installs them when it is here and names
# the reason when it is not.
if command -v orca >/dev/null 2>&1; then
  if skills_log="$(orca skills install --all 2>&1)"; then
    printf 'orca skills installed for every agent CLI on this machine\n'
  else
    warn "orca skills did not install: $(printf '%s\n' "$skills_log" | tail -1)"
  fi
else
  warn "no orca command on PATH; the image did not install the CLI shim"
fi

printf 'workspace ready: %s\n' "$(cargo --version)"
