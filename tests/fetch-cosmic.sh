#!/usr/bin/env bash
# Real ELF libraries and cpio archives, simulated DNF and RPM. The fetch
# helpers run only inside a disposable checkout with no network tools.
set -euo pipefail
unset CDPATH
cd -P -- "${BASH_SOURCE[0]%/*}/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work"/{tools,home,packages,scripts}
cp scripts/{fetch-cosmic,fetch-layer-shell} "$work/scripts/"
cd "$work"
for tool in bash dirname mkdir mktemp rm uname env cpio realpath readelf nm grep cp; do
    ln -s "/usr/bin/$tool" "tools/$tool"
done

cat > tools/dnf5 <<'DNF'
#!/usr/bin/bash
set -euo pipefail
[[ $# == 6 && $1 == --repo=fedora && $2 == --repo=updates && $3 == download ]]
[[ $4 == --arch="$(uname -m)" && $5 == --destdir=* && $6 == gtk-layer-shell ]]
[[ $HOME == "$PWD/build/layer."*/home && ! -v XDG_CONFIG_HOME ]]
[[ ! -v WAYLAND_DISPLAY && ! -v DBUS_SESSION_BUS_ADDRESS ]]
[[ ! -v CODEX_API_KEY && ! -v ANTHROPIC_API_KEY && ! -v GEMINI_API_KEY ]]
echo download >>trace
[[ ! -e empty ]] || exit 0
cp -P packages/*.rpm "${5#--destdir=}/"
DNF
cat > tools/rpmkeys <<'KEYS'
#!/usr/bin/bash
set -euo pipefail
[[ $HOME == "$PWD/build/layer."*/home && ! -v XDG_CONFIG_HOME ]]
[[ $# == 4 && $1 == --define && $2 == '_pkgverify_level all' && $3 == --checksig && -f $4 ]]
echo checked >>trace
[[ ! -e reject ]]
KEYS
cat > tools/rpm <<'RPM'
#!/usr/bin/bash
set -euo pipefail
[[ $# == 4 && $1 == -qp && $2 == --qf && $3 == '%{NAME}.%{ARCH}' && -f $4 ]]
[[ ! -e wrong ]] || { echo "other.$(uname -m)"; exit; }
echo "gtk-layer-shell.$(uname -m)"
RPM
cat > tools/rpm2cpio <<'CPIO'
#!/usr/bin/bash
echo extracted >>trace
exec /usr/bin/cat "$1"
CPIO
cat > tools/mv <<'MOVE'
#!/usr/bin/bash
[[ $1 == -T && $2 == --no-copy ]] || exit 1
[[ ! -e deny ]] || exit 1
exec /usr/bin/mv "$@"
MOVE
cat > scripts/build-compositor <<'BUILD'
#!/usr/bin/bash
[[ ! -v CODEX_API_KEY && ! -v ANTHROPIC_API_KEY && ! -v GEMINI_API_KEY ]] || exit 1
echo build >>trace
[[ ! -e broken-build ]]
BUILD
chmod +x tools/{dnf5,rpmkeys,rpm,rpm2cpio,mv} scripts/build-compositor

soname=libgtk-layer-shell.so.0
dest=build/cosmic/usr/lib64/$soname
archive() {
    local version=$1 abi=${2:-$soname} link=${3:-"$soname.$1"}
    mkdir -p payload/usr/{bin,lib64}
    # Check the exact API Aster needs, using the same tools as the real helper.
    {
        for api in is_supported init_for_window set_namespace set_layer set_anchor \
                   set_keyboard_mode set_monitor set_exclusive_zone; do
            if [[ $version == incomplete && $api == set_monitor ]]; then continue; fi
            printf 'void gtk_layer_%s(void) {}\n' "$api"
        done
        printf 'const char revision[] = "%s";\n' "$version"
    } | cc -shared -fPIC -x c - -Wl,-soname,"$abi" -o "lib-$version"
    cp "lib-$version" "payload/usr/lib64/$soname.$version"
    ln -s "$link" "payload/usr/lib64/$soname"
    touch payload/usr/bin/unrelated
    (cd payload && find ./usr -print | cpio --quiet -o -H newc) >packages/layer.rpm
    rm -rf payload
}
fetch() {
    env -i PATH="$work/tools" HOME="$work/home" XDG_CONFIG_HOME="$work/home/config" \
        WAYLAND_DISPLAY=fixture DBUS_SESSION_BUS_ADDRESS=fixture \
        CODEX_API_KEY=fixture ANTHROPIC_API_KEY=fixture GEMINI_API_KEY=fixture \
        "./scripts/${1:-fetch-layer-shell}"
}
verify() {
    cmp "lib-$1" "$dest"
    [[ ! -e build/cosmic/usr/bin/unrelated && ! -e build/cosmic/usr/bin/cosmic-comp ]]
    [[ -z $(find build -maxdepth 1 -name 'layer.*' -print -quit) ]]
}
refuse() {
    if fetch >failure.log 2>&1; then echo 'Unexpected fetch success' >&2; exit 1; fi
    verify one
    [[ $dest -ef original ]]
}

archive one
fetch >/dev/null
[[ $(<trace) == $'download\nchecked\nextracted' ]]
verify one
ln "$dest" original
printf keep >build/cosmic/usr/lib64/local-file

# Every failed check must leave the original inode and bytes untouched.
archive two
for marker in empty reject wrong deny; do
    : > trace
    touch "$marker"
    refuse
    rm "$marker"
    if [[ $marker != deny ]]; then [[ $(<trace) != *extracted* ]]; fi
done
touch packages/extra.rpm
refuse
rm packages/extra.rpm
archive invalid "$soname" "$work/lib-two"
refuse
archive bad-abi libgtk-layer-shell.so.1
refuse
archive incomplete
refuse
archive two
mv build/cosmic/usr/lib64 old
ln -s "$work/old" build/cosmic/usr/lib64
refuse
rm build/cosmic/usr/lib64
mv old build/cosmic/usr/lib64
fetch >/dev/null
verify two
[[ ! $dest -ef original ]]
cmp lib-one original

# A previous checkout left a versioned file and a SONAME symlink. Verify
# the compatibility wrapper builds the fork and replaces only that link.
mv "$dest" "$dest.old"
ln -s "$soname.old" "$dest"
: > trace
touch broken-build
if fetch fetch-cosmic >/dev/null; then exit 1; fi
[[ $(<trace) == build && -L $dest ]]
rm broken-build
: > trace
archive three
fetch fetch-cosmic >/dev/null
[[ $(<trace) == $'build\ndownload\nchecked\nextracted' && ! -L $dest ]]
verify three
cmp lib-two "$dest.old"
[[ $(<build/cosmic/usr/lib64/local-file) == keep ]]
echo 'PASS  GTK Layer Shell fetch, signature and ABI checks, atomic upgrades and legacy wrapper'
