#!/usr/bin/env bash
#
# Purpose: create one disposable Ubuntu LTS VM with Multipass and hand it back
#          to Orca as an SSH workspace host. This is the `create` step of the
#          multipass-workspace recipe in orca.yaml.
#
# Usage:   called by Orca. Run it by hand only to rebuild a VM, from this
#          folder and with an instance name:
#            ORCA_VM_INSTANCE_ID=orca-<uuid> ./scripts/multipass-create.sh
#
# Env:     ORCA_VM_INSTANCE_ID  instance name, set by Orca (required)
#          ORCA_REPO_PATH       the checkout Orca is creating a workspace for
#          ORCA_VM_CPUS         overrides 4
#          ORCA_VM_MEMORY       overrides 16G. The old 8G default OOM-killed rustc
#                               and ld during Rust builds; 16G leaves headroom.
#          ORCA_VM_DISK         overrides 80G. One worktree's target/ measured
#                               20G here, so 40G filled up with two of them.
#
# Stdout:  exactly one recipe-result object. Everything else goes to stderr.
#
# The VM clones the checkout's own branches from a bundle, then points origin at
# the real remote. A bundle clone carries work that has not been pushed yet,
# which is the point of a per-workspace environment; origin at the remote keeps
# `git push` a real push and the environment doctor's dry run meaningful.

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/lib.sh
. "$script_dir/lib.sh"

repo_dir="$(orca_repo_dir "$script_dir")"

# The VM's checkout is named after the primary checkout, not after the worktree
# this script happens to run from, so every workspace of one repository agrees
# on the path.
project="$(orca_project_name "$repo_dir")"
root="/home/ubuntu/$project"

name="$(orca_vm_name)"
key="$(orca_multipass_ensure_key)"
cpus="${ORCA_VM_CPUS:-4}"
memory="${ORCA_VM_MEMORY:-16G}"
disk="${ORCA_VM_DISK:-80G}"

remotes="$(git -C "$repo_dir" remote)"
grep -qx 'origin' <<<"$remotes" || die "the checkout at $repo_dir has no origin remote"
remote_url="$(git -C "$repo_dir" config --get remote.origin.url)"

# Git on the desktop holds its credential in gh, and a fresh VM has none. Read
# that token here and hand it over on stdin: it is never written to this
# checkout, to the recipe, to a state file, or to a log, and inside the VM gh
# keeps it in its own config on a disk that is deleted with the workspace.
github_token() {
  if [ -n "${GH_TOKEN:-}" ]; then
    printf '%s' "$GH_TOKEN"
  elif [ -n "${GITHUB_TOKEN:-}" ]; then
    printf '%s' "$GITHUB_TOKEN"
  elif command -v gh >/dev/null 2>&1; then
    gh auth token 2>/dev/null || true
  fi
}

as_ubuntu() {
  multipass exec "$1" -- "${@:2}"
}

# Without a credential a push stops at git's "could not read Username", so the
# workspace names who can fix that now instead of leaving the environment
# doctor to explain it later. A failure here is a warning: a workspace without
# push access still builds, tests and commits.
sign_in_git() {
  local token
  token="$(github_token)"
  if [ -z "$token" ]; then
    warn "no GitHub credential on this machine; the workspace starts without push access"
    return 0
  fi
  info "handing this machine's GitHub credential to the workspace"
  if ! printf '%s\n' "$token" | as_ubuntu "$name" gh auth login --with-token >&2; then
    warn "gh refused the credential; sign in inside the workspace with 'gh auth login --web'"
    return 0
  fi
  if as_ubuntu "$name" bash -lc "git -C '$root' push --dry-run --quiet origin HEAD" >&2; then
    ok "the workspace can push to origin"
  else
    warn "a dry-run push still fails; sign in inside the workspace with 'gh auth login --web'"
  fi
}

# Remove the half-built VM when any step below fails, so a crash does not leave
# a machine behind that nobody asked for. The flag is set only once the recipe
# result is about to be printed, because the trap also runs on success.
created=""
finished=""
bundle=""
cleanup() {
  [ -z "$bundle" ] || rm -f "$bundle"
  if [ -n "$created" ] && [ -z "$finished" ]; then
    warn "removing $name after a failed create"
    multipass delete --purge "$name" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

# A create that timed out may already have started the VM. Reuse it instead of
# launching a second machine under the same name.
if multipass info "$name" >/dev/null 2>&1; then
  info "$name already exists, reusing it"
else
  info "launching $name (Ubuntu 24.04, $cpus cpus, $memory, $disk)"
  printf '#cloud-config\nssh_authorized_keys:\n  - %s\n' "$(cat "$key.pub")" |
    multipass launch 24.04 --name "$name" --cpus "$cpus" --memory "$memory" --disk "$disk" --cloud-init - >&2
fi
created=1

info "waiting for cloud-init"
multipass exec "$name" -- bash -c 'cloud-init status --wait >/dev/null 2>&1 || true' >&2

# A bundle reaches the VM over stdin: the Multipass snap cannot read the host's
# temporary directory, and the bundle holds branches that were never pushed.
bundle="$(mktemp "${TMPDIR:-/tmp}/orca-multipass.XXXXXX")"
info "bundling local branches for the VM"
git -C "$repo_dir" bundle create "$bundle" --branches HEAD >&2
multipass transfer - "$name:/home/ubuntu/repo.bundle" <"$bundle" >&2

info "transferring the provisioning script"
multipass transfer "$script_dir/provision-vm.sh" "$name:/tmp/provision-vm.sh" >&2

info "provisioning $name (toolchain, agent CLI, checkout)"
# stdout carries the recipe result, and the provisioning step installs things
# that print to it, so the whole step is sent to stderr.
multipass exec "$name" -- env \
  PROJECT_ROOT="$root" \
  GITHUB_URL="$remote_url" \
  GIT_USER_NAME="$(git -C "$repo_dir" config --get user.name || true)" \
  GIT_USER_EMAIL="$(git -C "$repo_dir" config --get user.email || true)" \
  bash /tmp/provision-vm.sh >&2

sign_in_git

ip="$(orca_multipass_ip "$name")"
ok "$name is ready at $ip ($root)"

finished=1
orca_emit_ssh_connection "$root" "$name" "$ip" "$key"
