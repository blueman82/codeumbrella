#!/usr/bin/env bash
# Installs the codeumbrella command and the chat command for Claude and Codex.
# Run it from the codeumbrella folder: ./install.sh
set -euo pipefail
cd "$(dirname "$0")"

# The GitHub project. Its release of the version in `Cargo.toml` has the
# built command. With no file of that release for the commit of this folder,
# this script builds the command on this computer.
store="${CODEUMBRELLA_STORE:-https://github.com/blueman82/codeumbrella}"

# need <tool> <what it is> <how to install it>
not_found=0
need() {
  command -v "$1" >/dev/null && return 0
  echo "Not found: $1 ($2)."
  echo "  Install it with:  $3"
  not_found=1
}
stop_if_not_found() {
  [ "$not_found" -eq 0 ] && return 0
  echo "Then open a new terminal and run ./install.sh again."
  echo "Nothing was installed."
  exit 1
}

need git "the version control tool" "xcode-select --install"
need gh "the GitHub tool" "brew install gh   (or see https://cli.github.com). Then run: gh auth login"
command -v claude >/dev/null || command -v codex >/dev/null || {
  echo "Not found: claude or codex (the AI tool of the workers). One of the two is sufficient."
  echo "  Install Claude Code with:  curl -fsSL https://claude.ai/install.sh | bash"
  echo "  Or install Codex with:     npm install -g @openai/codex"
  not_found=1
}
stop_if_not_found

# The picture and the two questions, on a Mac in a terminal. With no picture,
# `film` stays empty: the script prints plain lines and asks nothing. Both
# questions come before the work.
film=""
if [ -r monitoring/hollis/film.sh ] && [ "$(uname -s)" = Darwin ]; then . monitoring/hollis/film.sh; fi
if [ -n "$film" ]; then
  set_step 0 ok Tools "git, gh and an AI tool"
  questions
else
  echo "Tools: git, gh and an AI tool found."
fi

# Gets the built command of the release of the version in `Cargo.toml`. The
# release must be from the commit of this folder. A bad result means "build on
# this computer", for each cause. `set -e` is off in this function, so it
# checks the result of each command that can stop the install.
download() {
  [ "$(uname -sm)" = "Darwin arm64" ] || { echo "the built command is only for a Mac with Apple hardware"; return 1; }
  git diff --quiet HEAD 2>/dev/null || { echo "this folder has changes of its own, or it is not a git copy"; return 1; }
  local version commit ref tags name tag file url try bin side
  version="$(sed -n '/^version = "/{s/^version = "\(.*\)"$/\1/p;q;}' Cargo.toml 2>/dev/null)"
  # The version goes into an address and a ref name.
  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] ||
    { echo "Cargo.toml of this folder has no version of three numbers"; return 1; }
  commit="$(git rev-parse HEAD)" ||
    { echo "git cannot read the commit of this folder"; return 1; }
  # `gh release create --target` puts the tag on the commit of the release.
  # The project is public, so git needs no login. It must ask for nothing.
  ref="refs/tags/v$version"
  tags="$(GIT_TERMINAL_PROMPT=0 GIT_SSH_COMMAND="ssh -o BatchMode=yes" \
    git ls-remote "$store" "$ref" "$ref^{}" 2>/dev/null)" ||
    { echo "git cannot read the tags of $store"; return 1; }
  # An annotated tag has a second line, with `^{}`, for its commit.
  for name in "$ref^{}" "$ref"; do
    tag="$(printf '%s\n' "$tags" | awk -v n="$name" '$2 == n { print $1; exit }')"
    [ -z "$tag" ] || break
  done
  [ -n "$tag" ] || { echo "the GitHub project has no release v$version"; return 1; }
  [ "$tag" = "$commit" ] || { echo "the release v$version is from a different commit"; return 1; }
  file="codeumbrella-$version-aarch64-apple-darwin.tar.gz"
  url="$store/releases/download/v$version/$file"
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/codeumbrella.XXXXXX")" ||
    { echo "mktemp cannot make a temporary folder"; return 1; }
  # The caller starts this function in a subshell. So this trap removes the
  # folder at each end of the function. `tmp` is not local, because the trap
  # reads it after the function. An error of `rm` changes no output line.
  trap 'rm -rf "$tmp" >/dev/null 2>&1; rm -f "$HOME/.cargo/bin/.codeumbrella.$$" >/dev/null 2>&1' EXIT
  # A bad checksum can come from a broken download. So there is one more try.
  for try in 1 2; do
    curl -fsSL -o "$tmp/$file" "$url" 2>/dev/null &&
      curl -fsSL -o "$tmp/$file.sha256" "$url.sha256" 2>/dev/null ||
      { echo "the release v$version has no file of the built command"; return 1; }
    (cd "$tmp" && shasum -a 256 -c "$file.sha256" >/dev/null 2>&1) && break
    [ "$try" -eq 1 ] || { echo "the checksum of the downloaded file does not agree"; return 1; }
  done
  tar -xzf "$tmp/$file" -C "$tmp" && "$tmp/codeumbrella" --version >/dev/null 2>&1 ||
    { echo "the downloaded command does not run on this computer"; return 1; }
  # A copy that stops in the middle must not damage the command. So the copy
  # goes to a side file, and `mv` gives it the command name in one step.
  bin="$HOME/.cargo/bin"
  side="$bin/.codeumbrella.$$"
  mkdir -p "$bin" || { echo "cannot make the folder $bin"; return 1; }
  cp "$tmp/codeumbrella" "$side" && mv -f "$side" "$bin/codeumbrella" ||
    { rm -f "$side"; echo "cannot put the command into $bin"; return 1; }
}

# The picture runs the two parts below with `set -e` off, so each command that
# can fail ends the part itself.
command_part() {
if cause="$(download)"; then
  echo "Download of the built command for this commit: found. Checksum: OK."
else
  echo "No download of the built command: $cause."
  echo "The script builds the command on this computer."
  need cargo "the Rust build tool" "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  stop_if_not_found
  # `--force`: a command from a download before is replaced.
  cargo install --path . --locked --force || exit 1
fi
echo "The codeumbrella command is installed in $HOME/.cargo/bin."
command -v codeumbrella >/dev/null ||
  echo "Your shell does not find the codeumbrella command. Add $HOME/.cargo/bin to your PATH."
}

links_part() {
links=0
for home in "$HOME/.claude" "$HOME/.codex"; do
  [ -d "$home" ] || continue
  mkdir -p "$home/skills" || exit 1
  link="$home/skills/codeumbrella"
  # A folder that is not a link has a different copy of the chat command.
  if [ -d "$link" ] && [ ! -L "$link" ]; then
    echo "Stop: $link is a folder, not a link. Remove it, then run ./install.sh again."
    exit 1
  fi
  ln -sfn "$PWD/skills/codeumbrella" "$link" || exit 1
  echo "The chat command /codeumbrella is in $home/skills."
  links=$((links + 1))
done
if [ "$links" -eq 0 ]; then
  echo "No chat command was installed: there is no folder $HOME/.claude or $HOME/.codex."
  echo "Start Claude or Codex one time, then run ./install.sh again."
  exit 1
fi
}

if [ -n "$film" ]; then
  part 1 Command watch_command command_part
  set_step 1 ok Command "installed"
  part 2 "Chat command" nothing links_part
  set_step 2 ok "Chat command" "/codeumbrella"
  finish
  exit 0
fi
command_part
links_part
# Hollis is optional. An error of Hollis or of the charts does not stop the
# install. With no picture there is no question: only what is on, or what the
# person said yes to, changes.
if [ -x monitoring/hollis/switch ] && [ "$(uname -s)" = Darwin ]; then
  hollis="" charts=""
  read -r hollis _ charts <<<"$(monitoring/hollis/switch state)" || :
  [ "$charts" != yes ] || monitoring/hollis/switch charts || :
  if [ "$hollis" = on ]; then
    monitoring/hollis/switch on || :
  else
    echo "Hollis, the page with a voice, is off."
    echo "  To turn it on: $PWD/monitoring/hollis/switch on"
  fi
fi
echo "Complete. In a project, type /codeumbrella and your task."
echo "Keep this folder where it is: the chat command is a link to it."
