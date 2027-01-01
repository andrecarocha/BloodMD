# Builds both sides in release mode. Sets `oracle` and `mdcheck` to the programs.
# Sourced by fuzz.sh and bench.sh.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cache=${BLOODMD_ORACLE_CACHE:-$HOME/.cache/bloodmd-oracle}
export CARGO_TARGET_DIR="$cache/target"
# Apple's linker, whatever `cc` is on PATH.
export CC=/usr/bin/cc CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=/usr/bin/cc
cargo build --release --quiet --manifest-path "$here/Cargo.toml"
oracle=$CARGO_TARGET_DIR/release/bloodmd-oracle

# A workspace takes only members inside it, so `mdcheck` builds next to a copy of `core`.
work=$cache/mdcheck
mkdir -p "$work"
rsync -a --delete "$here/../../core" "$here/mdcheck" "$work/"
printf 'Workspace {\n    members: ["core", "mdcheck"]\n    toolchain: "0.0.28"\n}\n' > "$work/workspace.blood"
mdcheck=$work/run
(cd "$work" && blood pkg lock > /dev/null && blood build --release mdcheck.main -o "$mdcheck" > /dev/null)
