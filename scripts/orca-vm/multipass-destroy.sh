#!/usr/bin/env bash
#
# Purpose: delete the workspace's Multipass VM and its disk. This is the
#          `destroy` step of the multipass-workspace recipe.
#
# Usage:   called by Orca with the lifecycle payload on stdin. A create that
#          never returned a recipe result still has an instanceId in the
#          payload, which is how a machine Orca only half knows about is
#          cleaned up: ORCA_VM_INSTANCE_ID first, then the payload.
#
# Env:     ORCA_VM_INSTANCE_ID  instance name, set by Orca

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib.sh
. "$script_dir/lib.sh"

name="${ORCA_VM_INSTANCE_ID:-}"
if [ -z "$name" ]; then
  name="$(orca_vm_payload_instance_id)"
fi
[ -n "$name" ] || die "no instance id in ORCA_VM_INSTANCE_ID or the stdin payload"

if ! multipass info "$name" >/dev/null 2>&1; then
  # Already gone is the state destroy exists to reach. Saying so and exiting 0
  # keeps Orca from reporting a leak that is not there.
  warn "$name is not here; nothing to delete"
  exit 0
fi

info "deleting $name"
multipass delete --purge "$name" >&2
ok "$name is gone"
