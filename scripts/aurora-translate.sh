#!/usr/bin/env bash
# Builds Aurora Viewer with the local chat translation on Linux, or updates it.
# This file is all you need: it checks the tools, downloads the source into
# "aurora-translate" beside it, builds and starts the viewer. Run it again to
# update. The Windows one is aurora-translate.bat: change both together.
#
#   bash aurora-translate.sh            build or update, then start
#   bash aurora-translate.sh --check    only say which tools are missing
#   bash aurora-translate.sh --no-run   build without starting the viewer
set -euo pipefail

REPO=https://github.com/ClifHofmann/Aurora-Viewer
BRANCH=feat/local-translate
UPSTREAM=https://github.com/Aurora-Viewer/Aurora-Viewer

say() { printf '\n\033[36m== %s\033[0m\n' "$*"; }
die() { printf '\n\033[31m%s\033[0m\n' "$*" >&2; exit 1; }

check='' run=1
for arg in "$@"; do
    case $arg in
        --check) check=1 ;;
        --no-run) run='' ;;
        *) die "Unknown option: $arg (there are --check and --no-run)" ;;
    esac
done
[[ $(uname -s) == Linux ]] || die 'This script is for Linux. On Windows, use aurora-translate.bat.'
[[ $EUID -ne 0 ]] || die 'Run this as your normal user, not as root.'
SRC=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/aurora-translate

say 'Checking the tools'
# (the packages of docs/LINUX.md)
if command -v pacman >/dev/null; then
    packages=(git curl base-devel cmake clang pkgconf alsa-lib libxkbcommon wayland libx11 libxcursor libxrandr libxi vulkan-icd-loader)
    install=(sudo pacman -S --needed)
    has_package() { [[ -n $(pacman -Qq "$1" 2>/dev/null || pacman -Qgq "$1" 2>/dev/null) ]]; }
elif command -v apt-get >/dev/null; then
    packages=(git curl build-essential cmake clang pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev libvulkan1)
    install=(sudo apt-get install)
    has_package() { [[ $(dpkg-query -W -f='${db:Status-Status}' "$1" 2>/dev/null) == installed ]]; }
else
    packages=() install=()
    echo 'Neither pacman nor apt here: install the packages of docs/LINUX.md yourself.'
fi
missing=()
for package in ${packages[@]+"${packages[@]}"}; do has_package "$package" || missing+=("$package"); done
PATH=${CARGO_HOME:-$HOME/.cargo}/bin:$PATH
rust=1; command -v rustup >/dev/null || rust=''
echo "Packages missing: ${missing[*]:-none}"
if [[ $rust ]]; then echo 'Rust (rustup): found'; else echo 'Rust (rustup): missing'; fi
[[ -z $check ]] || exit 0

if ((${#missing[@]})); then
    read -rp "Install them with '${install[*]}'? [y/N] " answer
    [[ $answer == [yY]* ]] || die 'Stopped: these packages are needed.'
    "${install[@]}" "${missing[@]}"
fi
if [[ -z $rust ]]; then
    read -rp 'Install Rust from https://rustup.rs for your account? [y/N] ' answer
    [[ $answer == [yY]* ]] || die 'Stopped: Rust is needed.'
    # (to a file first: piped into sh, a failed download would count as done)
    installer=$(mktemp)
    curl --proto '=https' --tlsv1.2 -sSf -o "$installer" https://sh.rustup.rs || die 'Downloading Rust failed.'
    sh "$installer" -y --profile minimal --default-toolchain none
    rm -f "$installer"
fi
command -v git >/dev/null || die 'Git is missing.'

if [[ -d $SRC/.git ]]; then
    say 'Updating the source'
    [[ -z $(git -C "$SRC" status --porcelain --untracked-files=no) ]] \
        || die "You changed files in $SRC. Save or undo your changes, then run this again."
    git -C "$SRC" fetch origin "+refs/heads/$BRANCH:refs/remotes/origin/$BRANCH"
else
    [[ ! -e $SRC ]] || die "$SRC exists and is not the source. Move it away, then run this again."
    say 'Downloading the source'
    git clone --filter=blob:none --no-checkout --single-branch --branch "$BRANCH" "$REPO" "$SRC"
fi
# (only for the version number that the viewer shows)
git -C "$SRC" fetch --quiet --filter=blob:none "$UPSTREAM" 'refs/tags/v*:refs/tags/v*' || echo 'No version tags: the version number will be a simple one.'
git -C "$SRC" checkout --quiet --detach "origin/$BRANCH"
git -C "$SRC" log -1 --format='Version of %cs: %s'

say 'Building (the first time takes long)'
(cd "$SRC" && CARGO_TARGET_DIR=$SRC/target cargo build --release --locked -p aurora-viewer --features aurora-viewer/translate) \
    || die 'The build failed: the reason is above.'

say 'Done'
echo "The viewer: $SRC/target/release/aurora-viewer"
echo 'The translation: Preferences > Chat > Translation > Download a model...'
[[ -z $run ]] || exec "$SRC/target/release/aurora-viewer"
