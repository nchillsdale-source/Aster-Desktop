#!/usr/bin/env bash
# Exercise the release wrapper without compiling Aster or changing dist/.
# Fake Cargo writes only where the command line told it to build.
set -euo pipefail
CDPATH='' cd -P -- "${BASH_SOURCE[0]%/*}/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
source_dir="$work/source tree"
mkdir -p "$source_dir"/{dist,scripts,target/release} "$work"/{bin,home}
cp scripts/build "$source_dir/scripts/"
cp dev "$source_dir/"
printf '[package]\nversion = "1.2.3-test.4"\n' > "$source_dir/Cargo.toml"
printf '#!/usr/bin/bash\nexit 0\n' > "$work/bin/pkg-config"
printf '#!/usr/bin/bash\necho "host: fake-linux-gnu"\n' > "$work/bin/rustc"
cat > "$work/bin/cargo" <<'CARGO'
#!/usr/bin/bash
set -euo pipefail
[[ $* == 'build --release --bin aster-desktop --locked --target fake-linux-gnu --target-dir '* ]]
[[ ! -v CODEX_API_KEY && ! -v ANTHROPIC_API_KEY && ! -v GEMINI_API_KEY ]]
[[ $9 == "$EXPECTED_TARGET" ]]
printf '%s' "$CARGO_ENCODED_RUSTFLAGS" > flags
[[ $RESULT != compile-error ]] || exit 1
mkdir -p "$9/$7/release"
cat > "$9/$7/release/aster-desktop" <<'APP'
#!/usr/bin/bash
set -euo pipefail
[[ $# == 1 && $1 == --version && $0 == dist/.aster-desktop.* ]]
[[ $(<dist/aster-desktop) == previous ]]
case $RESULT in
    load-error) exit 127 ;;
    mismatch) echo 'Aster Desktop 0.0.1' ;;
    *) echo 'Aster Desktop 1.2.3-test.4' ;;
esac
APP
CARGO
chmod +x "$work"/bin/*
cd "$work"
printf '#!/usr/bin/bash\ntouch stale\n' > "$source_dir/target/release/aster-desktop"
launch() {
    local result=$1 target=$2
    shift 2
    if [[ ! -L $source_dir/dist && ! -L $source_dir/dist/aster-desktop ]]; then
        printf previous > "$source_dir/dist/aster-desktop"
    fi
    env -i PATH="$work/bin:/usr/bin:/bin" HOME="$work/home" EXPECTED_TARGET="$target" \
        CODEX_API_KEY=example ANTHROPIC_API_KEY=example GEMINI_API_KEY=example \
        RESULT="$result" CARGO_BUILD_TARGET=wrong-linux-gnu "$@" "$source_dir/scripts/build"
}
sep=$'\x1f'
default="$source_dir/target"
custom="$work/custom output"
cache="$work/registry with spaces"
expected="--remap-path-prefix=$source_dir=/usr/src/aster-desktop"
[[ $(launch ok "$default" RUSTFLAGS='-C  opt-level=2') == 'Aster Desktop 1.2.3-test.4' ]]
[[ $(<"$source_dir/flags") == "-C${sep}opt-level=2$sep$expected$sep--remap-path-prefix=$work/home/.cargo=/usr/src/cargo$sep--remap-path-prefix=$default=/usr/src/aster-build" ]]
[[ -x $source_dir/dist/aster-desktop && ! -e $source_dir/stale ]]
flags="--cfg${sep}name=\"two words\""
launch ok "$custom" CARGO_TARGET_DIR="$custom" CARGO_HOME="$cache" \
    CARGO_ENCODED_RUSTFLAGS="$flags" RUSTFLAGS=ignored >/dev/null
[[ $(<"$source_dir/flags") == "$flags$sep$expected$sep--remap-path-prefix=$cache=/usr/src/cargo$sep--remap-path-prefix=$custom=/usr/src/aster-build" ]]
launch ok "$custom" CARGO_BUILD_TARGET_DIR='../custom output' >/dev/null
for failure in compile-error load-error mismatch; do
    if launch "$failure" "$default" >"$work/log" 2>&1; then
        echo "Unexpected success for $failure" >&2
        exit 1
    fi
    [[ $(<"$source_dir/dist/aster-desktop") == previous && ! -e $source_dir/stale ]]
    if compgen -G "$source_dir/dist/.aster-desktop.*" >/dev/null; then
        echo "Temporary release left after $failure" >&2
        exit 1
    fi
done
# The release wrapper must leave a linked destination and its target alone.
for dest in dist/aster-desktop dist; do
    mv -- "$source_dir/$dest" "$work/original"
    ln -s -- "$work/original" "$source_dir/$dest"
    if launch ok "$default" >"$work/log" 2>&1; then exit 1; fi
    grep -Fq 'Refusing a linked release destination.' "$work/log"
    [[ -L $source_dir/$dest && $(<"$source_dir/dist/aster-desktop") == previous ]]
    rm -- "$source_dir/$dest"
    mv -- "$work/original" "$source_dir/$dest"
done
echo 'PASS  8 isolated release build cases'
