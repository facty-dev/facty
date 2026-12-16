#!/usr/bin/env bash
#
# Purpose: suspend the workspace's Multipass VM. This is the `suspend` step
#          of the multipass-workspace recipe.
#
# Usage:   called by Orca with the lifecycle payload on stdin. Suspending a VM
#          that is already stopped is not an error: the state Orca wants is the
#          one it already has.
#
# Env:     ORCA_VM_INSTANCE_ID  instance name, set by Orca

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib.sh
. "$script_dir/lib.sh"

name="$(orca_vm_name)"

if ! multipass info "$name" >/dev/null 2>&1; then
  warn "$name is not here; nothing to suspend"
  exit 0
fi

if multipass suspend "$name" >&2; then
  ok "$name is suspended"
else
  warn "$name could not be suspended; it may already be stopped"
fi
