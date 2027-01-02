#!/usr/bin/bash
# Offline negative tests. The default run uses inert text fixtures and the
# real digest and RPM readers. No package is installed or downloaded.
set -euo pipefail
unset CDPATH
cd -P -- "${BASH_SOURCE[0]%/*}/.."
root=$PWD
case ${1:-} in
    ''|--full) ;;
    *) echo 'Usage: tests/compositor-build.sh [--full]' >&2; exit 2 ;;
esac
(( $# <= 1 )) || exit 2
scratch=$(mktemp -d)
trap 'rm -rf --one-file-system -- "$scratch"' EXIT
tree="$scratch/unpacked Aster"
mkdir -p "$tree"/{scripts,build/compositor-inputs,dist}
cp scripts/build-compositor "$tree/scripts/"
cp -R compositor "$tree/"
cd "$tree"
binary=dist/aster-comp
cache=build/compositor-inputs
manifest=compositor/inputs.sha256
printf previous > "$binary"

# Guard error paths as well as successful ones. A dead signer or a wrong
# manifest cannot justify removing an existing executable or cache.
refuses() {
    local message=$1
    shift
    if timeout "${deadline:-10}" scripts/build-compositor "$@" >"$scratch/output" 2>&1; then
        echo "Unexpected success in test for $message" >&2
        exit 1
    fi
    grep -Fq -- "$message" "$scratch/output" || { cat "$scratch/output" >&2; exit 1; }
    [[ $(<"$binary") == previous && ! -L $binary ]]
    [[ -z $(find build -maxdepth 1 -name 'aster-build.*' -print -quit) ]]
}

scripts/build-compositor --help | grep -Fq -- '--offline'
refuses 'Usage:' --unsupported
refuses 'Usage:' --offline --fetch-only
ASTER_COMP_JOBS=0 refuses 'positive integer' --offline
refuses 'Missing cosmic-comp-' --offline
mv "$cache" build/real-cache
ln -s real-cache "$cache"
refuses 'linked build directory' --offline
rm -- "$cache"
mv build/real-cache "$cache"
exec {key}<"$cache"
flock -n "$key"
refuses 'already running' --offline
exec {key}>&-
read -r _ source_name < "$manifest"
ln -s "$PWD/$binary" "$cache/$source_name"
refuses 'Expected a regular file' --offline
rm "$cache/$source_name"
mkfifo "$cache/$source_name"
refuses 'Expected a regular file' --offline
rm "$cache/$source_name"
while read -r _ file; do printf 'untrusted\n' > "$cache/$file"; done < "$manifest"
refuses 'FAILED' --offline
# Even if the manifest hashes match, unsigned data must fail at RPM.
(cd "$cache" && sha256sum ./*.rpm) | sed 's|  \./|  |' > "$manifest"
refuses "$source_name" --offline
if grep -Fq 'patching file' "$scratch/output"; then exit 1; fi
echo 'PASS  offline cache, lock, integrity, signature and prior-build protection'

if [[ ${1:-} == --full ]]; then
    cp "$root/$manifest" "$manifest"
    while read -r _ file; do
        cp --reflink=auto -- "$root/$cache/$file" "$cache/$file"
    done < "$manifest"
    crates=compositor/crates.sha256
    read -r _ archive < "$crates"
    deadline=90 refuses "Missing $archive" --offline
    ln -s "$PWD/$binary" "$cache/$archive"
    deadline=90 refuses 'Expected a regular file' --offline
    rm -- "$cache/$archive"
    while read -r _ file; do
        cp --reflink=auto -- "$root/$cache/$file" "$cache/$file"
    done < "$crates"
    printf 'damaged' > "$cache/$archive"
    deadline=90 refuses 'FAILED' --offline
    cp --reflink=auto -- "$root/$cache/$archive" "$cache/$archive"
    printf 'malformed\n' >> "$crates"
    deadline=90 refuses 'Invalid compositor crate manifest' --offline
    cp -- "$root/$crates" "$crates"
    # Real RPMs with incompatible source changes must stop at patching,
    # before invoking the compiler or publishing the release.
    printf '\n--- a/Cargo.toml\n+++ b/Cargo.toml\n@@ -1 +1 @@\n-no such line\n+invalid\n' >> compositor/aster-comp.patch
    deadline=90 refuses 'FAILED' --offline
    cp "$root/compositor/aster-comp.patch" compositor/
    scripts/build-compositor --offline
    [[ -x $binary && -f $binary && ! -L $binary ]]
    [[ $("$binary" --version) == 'aster-comp 1.12.0-aster.6 (cosmic-comp '*')' ]]
    [[ -z $(find build -maxdepth 1 -name 'aster-build.*' -print -quit) ]]
    sha256sum "$binary"
    echo 'PASS  frozen build from signed RPMs and pinned registry inputs'
fi
