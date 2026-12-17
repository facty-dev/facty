#!/usr/bin/env bash
#
# Purpose: wake the workspace's Multipass VM and re-emit the SSH connection, so
#          Orca reconnects to the address the VM came back on. This is the
#          `resume` step of the multipass-workspace recipe.
#
# Usage:   called by Orca with the lifecycle payload on stdin.
#
# Env:     ORCA_VM_INSTANCE_ID  instance name, set by Orca
#
# Stdout:  exactly one recipe-result object, with the address the VM reports now.
#          A resumed VM can come back on a different IPv4 address, so the block
#          is rebuilt rather than reused.

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib.sh
. "$script_dir/lib.sh"

repo_dir="$(orca_repo_dir "$script_dir")"
root="/home/ubuntu/$(orca_project_name "$repo_dir")"

name="$(orca_vm_name)"
key="$(orca_multipass_key)"

if ! multipass info "$name" >/dev/null 2>&1; then
  die "$name is gone; delete this workspace or re-run create"
fi

info "starting $name"
multipass start "$name" >&2

ip="$(orca_multipass_ip "$name")"
ok "$name is awake at $ip"

orca_emit_ssh_connection "$root" "$name" "$ip" "$key"
