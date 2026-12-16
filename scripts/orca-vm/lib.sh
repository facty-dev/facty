# shellcheck shell=bash
#
# Shared helpers for the Multipass per-workspace environment recipe.
#
# Sourced by the lifecycle scripts next door, never executed directly. Every
# helper writes progress to stderr: the recipe scripts reserve stdout for the
# one JSON object Orca parses, so a stray echo on stdout corrupts the result.
#
# The scripts thread no state file. Nothing here needs remembering between
# phases — the instance name comes from Orca, the SSH key from the desktop's
# state directory, and the repo from the checkout the script runs in — so a
# JSON file would be a second source of truth for facts that already have one.

blue=$'\033[0;34m'
green=$'\033[0;32m'
yellow=$'\033[0;33m'
red=$'\033[0;31m'
nc=$'\033[0m'

info() { printf '%s==>%s %s\n' "$blue" "$nc" "$*" >&2; }
ok() { printf '%s  ok%s %s\n' "$green" "$nc" "$*" >&2; }
warn() { printf '%swarn%s %s\n' "$yellow" "$nc" "$*" >&2; }
err() { printf '%sfail%s %s\n' "$red" "$nc" "$*" >&2; }
die() {
  err "$*"
  exit 1
}

# The instance name Orca assigned this workspace. Orca names it orca-<uuid>,
# which is already a valid Multipass instance name.
orca_vm_name() {
  printf '%s' "${ORCA_VM_INSTANCE_ID:?ORCA_VM_INSTANCE_ID is not set; this script runs as an Orca recipe step}"
}

# The instance id from the lifecycle payload on stdin, for a destroy that was
# cancelled before create returned a recipe result. Reading stdin only when it
# is a pipe keeps the script from blocking on a terminal.
orca_vm_payload_instance_id() {
  if [ -t 0 ]; then
    return 0
  fi
  sed -n 's/.*"instanceId"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p'
}

# The ed25519 key Orca dials the VM with. Generated once, kept outside the
# repo: a key committed to a checkout is a key every clone shares.
orca_multipass_key_dir() {
  printf '%s' "${XDG_STATE_HOME:-$HOME/.local/state}/orca/multipass"
}

orca_multipass_key() {
  printf '%s/id_ed25519' "$(orca_multipass_key_dir)"
}

# Create the key pair when it is missing. The public half goes into cloud-init,
# so a VM created before the key changed would lock Orca out.
orca_multipass_ensure_key() {
  local key
  key="$(orca_multipass_key)"
  if [ ! -f "$key" ]; then
    mkdir -p "$(orca_multipass_key_dir)"
    ssh-keygen -q -t ed25519 -N '' -C "orca-multipass" -f "$key" >&2
  fi
  printf '%s' "$key"
}

# The VM's first IPv4 address. `multipass info --format csv` prints a header row
# then one row per instance, so the column is found by name instead of by index.
orca_multipass_ip() {
  local name="$1" ip
  ip="$(multipass info "$name" --format csv 2>/dev/null |
    awk -F, 'NR==1{for(i=1;i<=NF;i++)if(tolower($i)=="ipv4")c=i;next}
             c{sub(/;.*/,"",$c);gsub(/ /,"",$c);if($c!=""){print $c;exit}}')"
  [ -n "$ip" ] || die "Multipass reported no IPv4 address for $name"
  printf '%s' "$ip"
}

# Escape a value for a JSON string. The values here are a path, a label and an
# IP address; quotes and backslashes are the only characters that can appear.
orca_json_escape() {
  printf '%s' "$1" | sed 's/[\\"]/\\&/g'
}

# The recipe result for SSH mode: Orca dials in with the generated key rather
# than starting a server in the VM, so there is no pairing code to emit.
orca_emit_ssh_connection() {
  local project_root="$1" label="$2" host="$3" identity_file="$4"
  printf '{"schemaVersion":1,"connection":{"type":"ssh","projectRoot":"%s","target":{"label":"%s","host":"%s","port":22,"username":"ubuntu","identityFile":"%s","identitiesOnly":true}}}\n' \
    "$(orca_json_escape "$project_root")" \
    "$(orca_json_escape "$label")" \
    "$(orca_json_escape "$host")" \
    "$(orca_json_escape "$identity_file")"
}

# The checkout a step runs for. Orca sets the working directory to the
# repository root and passes ORCA_REPO_PATH, so neither answer needs the script's
# own location; that fallback is only for running a script by hand from here.
orca_repo_dir() {
  local script_dir="$1"
  if [ -n "${ORCA_REPO_PATH:-}" ] && [ -d "${ORCA_REPO_PATH}/.git" ]; then
    printf '%s' "$ORCA_REPO_PATH"
    return 0
  fi
  if git -C "$PWD" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git -C "$PWD" rev-parse --show-toplevel
    return 0
  fi
  (cd "$script_dir/../.." && pwd)
}

# The primary checkout's directory name. A workspace can be a linked worktree,
# whose own name is not the repository's, so the common git directory decides.
orca_project_name() {
  local repo_dir="$1" common_dir
  common_dir="$(git -C "$repo_dir" rev-parse --git-common-dir)"
  case "$common_dir" in
    /*) ;;
    *) common_dir="$repo_dir/$common_dir" ;;
  esac
  basename "$(dirname "$common_dir")"
}
