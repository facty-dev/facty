#!/usr/bin/env bash
#
# Purpose: turn a bare Ubuntu LTS VM into a workspace host for whatever
#          repository Orca checked out — build tooling, the language toolchains
#          the checkout's manifests imply, the GitHub CLI, a coding-agent CLI,
#          the checkout itself, and a Git credential helper.
#
# Usage:   transferred and executed by multipass-create.sh. To re-run it on a
#          machine that already exists:
#            multipass exec <name> -- env PROJECT_ROOT=/home/ubuntu/<repo> \
#              GITHUB_URL=<origin> bash provision-vm.sh
#
# Env:     PROJECT_ROOT     absolute path the checkout lives at (required)
#          GITHUB_URL       the origin the checkout pushes to
#          GIT_USER_NAME    commit identity copied from the desktop checkout
#          GIT_USER_EMAIL
#
# The manifest rules below are the ones `orca vm env doctor` checks against:
# it reads the same files to decide what the environment must provide, so an
# image that installs by these rules cannot disagree with the doctor about
# whether the workspace is ready.

set -euo pipefail

project_root="${PROJECT_ROOT:?PROJECT_ROOT is not set}"
github_url="${GITHUB_URL:-}"
git_user_name="${GIT_USER_NAME:-}"
git_user_email="${GIT_USER_EMAIL:-}"

info() { printf '==> %s\n' "$*" >&2; }
warn() { printf 'warn %s\n' "$*" >&2; }

# A toolchain that fails to install leaves a machine the doctor can describe,
# which beats a create that dies halfway and leaves nothing to inspect.
attempt() {
  local what="$1"
  shift
  if "$@" >&2; then
    return 0
  fi
  warn "could not install $what; the environment doctor will name it"
  return 0
}

has_manifest() { [ -f "$project_root/$1" ]; }

# Two groups: what a compiler in this image needs, and the tools a session
# reaches for whatever the repository's stack is. A manifest gets its own
# toolchain from the installers below, not from here.
# A freshly booted VM can answer before its resolver does, and apt then fails
# hard: "Temporary failure resolving ports.ubuntu.com", followed by every
# package as "Unable to locate". A workspace that dies on that is a workspace
# nobody has used yet, so wait for a name to resolve first.
wait_for_resolver() {
  local tries=0
  while [ "$tries" -lt 30 ]; do
    if getent hosts archive.ubuntu.com >/dev/null 2>&1; then
      return 0
    fi
    tries=$((tries + 1))
    sleep 2
  done
  warn "no name resolution after 60s; carrying on and letting apt report it"
}

install_base_packages() {
  info "installing build tooling"
  local packages=(build-essential pkg-config libssl-dev curl ca-certificates git jq unzip xz-utils)
  local devtools=(ripgrep git-lfs shellcheck tmux tree zstd htop less openssh-client)
  local tries=0
  # The package lists are the difference between "installed" and "Unable to
  # locate package", so they are worth a second attempt on a slow boot.
  until sudo DEBIAN_FRONTEND=noninteractive apt-get update -qq; do
    tries=$((tries + 1))
    if [ "$tries" -ge 3 ]; then
      err "apt-get update failed $tries times; giving up"
      return 1
    fi
    sleep 5
  done
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "${packages[@]}" "${devtools[@]}"
}

# `gh` is what holds the Git credential on this machine. Ubuntu 24.04 does not
# ship it, so the official apt repository is the source.
install_gh() {
  if command -v gh >/dev/null 2>&1; then
    return 0
  fi
  info "installing the GitHub CLI"
  sudo mkdir -p -m 755 /etc/apt/keyrings
  curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg |
    sudo tee /etc/apt/keyrings/githubcli-archive-keyring.gpg >/dev/null
  sudo chmod go+r /etc/apt/keyrings/githubcli-archive-keyring.gpg
  printf 'deb [arch=%s signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main\n' \
    "$(dpkg --print-architecture)" |
    sudo tee /etc/apt/sources.list.d/github-cli.list >/dev/null
  sudo DEBIAN_FRONTEND=noninteractive apt-get update -qq
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq gh
}

# uv is the Python path and the agent installer, so it is always present.
install_uv() {
  if [ -x "$HOME/.local/bin/uv" ]; then
    return 0
  fi
  info "installing uv"
  curl -LsSf https://astral.sh/uv/install.sh | sh
}

# The toolchain a Rust workspace is tested with comes from rust-toolchain.toml,
# so the image follows the repository instead of a version written down twice.
rust_channel() {
  local manifest="$project_root/rust-toolchain.toml"
  if [ -f "$manifest" ]; then
    local channel
    channel="$(awk -F'"' '/^[[:space:]]*channel[[:space:]]*=/{print $2; exit}' "$manifest")"
    if [ -n "$channel" ]; then
      printf '%s' "$channel"
      return 0
    fi
  fi
  printf 'stable'
}

install_rust() {
  has_manifest Cargo.toml || return 0
  local channel
  channel="$(rust_channel)"
  if [ -x "$HOME/.cargo/bin/cargo" ] && "$HOME/.cargo/bin/rustup" toolchain list | grep -q "^$channel"; then
    info "rust $channel is already installed"
    return 0
  fi
  info "installing rust $channel with rustfmt and clippy"
  attempt rust install_rustup "$channel"
  if [ -x "$HOME/.cargo/bin/rustup" ]; then
    "$HOME/.cargo/bin/rustup" default "$channel" >/dev/null
  fi
}

install_rustup() {
  local channel="$1"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --profile minimal --default-toolchain "$channel" -c rustfmt -c clippy
}

install_go() {
  has_manifest go.mod || return 0
  if command -v go >/dev/null 2>&1; then
    return 0
  fi
  info "installing go"
  attempt go sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq golang-go
}

install_ruby() {
  has_manifest Gemfile || return 0
  if command -v bundle >/dev/null 2>&1; then
    return 0
  fi
  info "installing ruby and bundler"
  attempt bundler sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq ruby-full
  attempt bundler sudo gem install bundler --no-document
}

# Node comes from NodeSource rather than the distribution package: Orca's own
# runtime needs 22 or newer, and a repository pinned to an old Node would drag
# everything built on top of it backwards.
install_node() {
  has_manifest package.json || return 0
  if command -v node >/dev/null 2>&1; then
    return 0
  fi
  info "installing node"
  attempt node sh -c 'curl -fsSL https://deb.nodesource.com/setup_24.x | sudo -E bash - >/dev/null && sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq nodejs >/dev/null'

  # The package manager a package.json names, or the one its lockfile implies.
  local manager="npm"
  if grep -q '"packageManager"' "$project_root/package.json" 2>/dev/null; then
    manager="$(sed -n 's/.*"packageManager"[[:space:]]*:[[:space:]]*"\([a-z]*\)@.*/\1/p' "$project_root/package.json" | head -1)"
  elif [ -f "$project_root/pnpm-lock.yaml" ]; then
    manager=pnpm
  elif [ -f "$project_root/yarn.lock" ]; then
    manager=yarn
  fi
  [ -n "$manager" ] || manager=npm
  if [ "$manager" != npm ] && ! command -v "$manager" >/dev/null 2>&1; then
    info "installing the $manager package manager"
    attempt "$manager" sudo npm install --global "$manager"
  fi
}

# This recipe runs the Vibe CLI: it is what the harness of a Vibe-run repository
# already drives, and Orca lists mistral-vibe as an agent it can launch. Signing
# in is the user's step — nothing here writes a key.
install_agent() {
  if [ -x "$HOME/.local/bin/vibe" ]; then
    return 0
  fi
  info "installing the Vibe CLI"
  attempt vibe "$HOME/.local/bin/uv" tool install mistral-vibe
}

# Toolchains install under the login user's home, which a non-login shell does
# not read. Both files are idempotent, and the symlinks cover the shells that
# read neither file.
export_path() {
  info "putting the toolchains on PATH"
  sudo tee /etc/profile.d/orca-path.sh >/dev/null <<'PROFILE'
# Orca per-workspace environment: toolchains install under the login user's
# home, which a plain sh -c does not read.
for _orca_dir in "$HOME/.cargo/bin" "$HOME/.local/bin" "$HOME/.local/share/pnpm"; do
  case ":$PATH:" in
    *":$_orca_dir:"*) ;;
    *) PATH="$_orca_dir:$PATH" ;;
  esac
done
export PATH
PROFILE
  if ! grep -q 'orca-path marker' "$HOME/.bashrc" 2>/dev/null; then
    cat >>"$HOME/.bashrc" <<'BASHRC'

# orca-path marker: see /etc/profile.d/orca-path.sh
for _orca_dir in "$HOME/.cargo/bin" "$HOME/.local/bin" "$HOME/.local/share/pnpm"; do
  case ":$PATH:" in
    *":$_orca_dir:"*) ;;
    *) PATH="$_orca_dir:$PATH" ;;
  esac
done
export PATH
BASHRC
  fi

  # /usr/local/bin is on the default PATH of every shell, including the
  # non-interactive ones a tool may use to look for a command.
  local bin
  for bin in cargo rustc rustup rustfmt clippy-driver cargo-clippy cargo-fmt uv vibe pnpm yarn; do
    if [ -x "$HOME/.cargo/bin/$bin" ]; then
      sudo ln -sf "$HOME/.cargo/bin/$bin" "/usr/local/bin/$bin"
    elif [ -x "$HOME/.local/bin/$bin" ]; then
      sudo ln -sf "$HOME/.local/bin/$bin" "/usr/local/bin/$bin"
    fi
  done
}

# The Orca app installs its CLI and a private Node into ~/.orca-remote the first
# time it connects to a machine, and puts neither on PATH. The shim below runs
# them, follows the newest bundle after an app update, and says plainly when the
# app has not connected yet, which is the state a brand-new VM is in.
install_orca_cli() {
  info "installing the orca command"
  sudo tee /usr/local/bin/orca >/dev/null <<'ORCA'
#!/usr/bin/env bash
# The Orca CLI, from the bundle the Orca app installs when it connects to this
# machine. Nothing is copied: a new app version writes a new orcad-* directory.
set -euo pipefail

root="${ORCA_REMOTE_HOME:-$HOME/.orca-remote}"
newest() {
  local match
  match="$(printf '%s\n' "$@" | sort -V | tail -1)"
  if [ -e "$match" ]; then printf '%s' "$match"; fi
}

cli="$(newest "$root"/orcad-*/out/cli/index.js)"
if [ -z "$cli" ]; then
  printf 'Orca has not connected to this workspace yet: no %s/orcad-*/out/cli/index.js\n' "$root" >&2
  exit 1
fi

node="$(newest "$root"/runtimes/node-*/bin/node)"
if [ -z "$node" ]; then
  node="$(command -v node || true)"
fi
[ -n "$node" ] || { printf 'no Node beside the Orca CLI and none on PATH\n' >&2; exit 1; }

exec "$node" "$cli" "$@"
ORCA
  sudo chmod 0755 /usr/local/bin/orca
}

# A clone reads the bundle as a remote, so every bundled branch arrives as a
# remote-tracking ref. Re-pointing origin at the real remote and fetching with
# --prune would then delete exactly the branches that were never pushed, which
# is the work the bundle exists to carry. They become local branches first.
keep_bundled_branches() {
  local name kept=0
  while read -r name; do
    [ -n "$name" ] || continue
    [ "$name" = HEAD ] && continue
    git -C "$project_root" show-ref --verify --quiet "refs/heads/$name" && continue
    if git -C "$project_root" branch --quiet "$name" "refs/remotes/origin/$name"; then
      kept=$((kept + 1))
    else
      warn "could not keep the bundled branch $name"
    fi
  done <<<"$(git -C "$project_root" for-each-ref --format='%(refname:lstrip=3)' refs/remotes/origin)"
  info "kept $kept bundled branch(es) as local branches"
}

# The bundle carries branches that were never pushed, which is the work a
# per-workspace environment exists to hold. origin still points at the real
# remote, so a push from the environment is a real push.
checkout_repo() {
  if [ -d "$project_root/.git" ]; then
    info "checkout already present at $project_root"
  else
    info "cloning the bundle into $project_root"
    git clone -q /home/ubuntu/repo.bundle "$project_root"
    keep_bundled_branches
    if [ -n "$github_url" ]; then
      git -C "$project_root" remote set-url origin "$github_url"
    else
      warn "no origin URL given; the checkout keeps the bundle as its remote"
    fi
  fi
  rm -f /home/ubuntu/repo.bundle

  if [ -n "$github_url" ]; then
    # An anonymous fetch of a public repository proves the network path without
    # needing the credential, which arrives later in the sign-in step.
    if git -C "$project_root" fetch --quiet origin --prune 2>/dev/null; then
      info "fetched $github_url"
      git -C "$project_root" remote set-head origin --auto >/dev/null 2>&1 || true
    else
      warn "could not fetch $github_url yet; the environment doctor will say so"
    fi
  fi

  # Orca cuts each workspace's worktree from this clone's HEAD, so the branch a
  # new machine lands on decides what every workspace starts from. It is the
  # branch the remote calls its default, not whichever branch the desktop had
  # checked out: a workspace begins at main, and the branches the bundle
  # carried are already local.
  default_branch="$(git -C "$project_root" symbolic-ref --quiet --short refs/remotes/origin/HEAD 2>/dev/null || true)"
  default_branch="${default_branch#origin/}"
  [ -n "$default_branch" ] || default_branch=main
  if git -C "$project_root" show-ref --verify --quiet "refs/heads/$default_branch"; then
    # A local default branch already exists, so it may be ahead of the remote:
    # check it out where it stands rather than resetting it to origin.
    git -C "$project_root" checkout -q "$default_branch"
    git -C "$project_root" branch --quiet --set-upstream-to="origin/$default_branch" "$default_branch"
    info "the checkout starts on $default_branch, at the branch the bundle carried"
  elif git -C "$project_root" rev-parse --verify --quiet "refs/remotes/origin/$default_branch" >/dev/null; then
    git -C "$project_root" checkout -q -b "$default_branch" --track "origin/$default_branch"
    info "the checkout starts on $default_branch"
  else
    warn "no origin/$default_branch to start from; the clone keeps the branch the bundle named"
  fi
}

# Git on this machine authenticates through gh, so the token lives in gh's own
# config and never in a file this plugin writes. Until the user signs in, the
# helper finds nothing and a push fails loudly instead of hanging.
configure_git() {
  info "pointing Git at the GitHub CLI credential helper"
  git config --global --replace-all credential.https://github.com.helper ''
  git config --global --add credential.https://github.com.helper '!gh auth git-credential'
  gh config set git_protocol https >/dev/null 2>&1 || true

  if [ -n "$git_user_name" ] && [ -n "$git_user_email" ]; then
    git -C "$project_root" config user.name "$git_user_name"
    git -C "$project_root" config user.email "$git_user_email"
  fi
}

wait_for_resolver
install_base_packages
install_gh
# The checkout comes before the toolchains: the manifests live in it, and
# rust-toolchain.toml names the compiler the repository is tested with.
checkout_repo
install_uv
install_rust
install_go
install_ruby
install_node
install_agent
export_path
install_orca_cli
configure_git

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
for tool in cargo go node bundle vibe; do
  info "$tool: $(command -v "$tool" || printf 'not installed')"
done
info "next: the creator hands this machine its Git credential; 'gh auth login --web' is the manual fallback"
