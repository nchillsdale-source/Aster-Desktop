#!/usr/bin/bash
# Fedora 45 integration test. Keep GnuPG, RPM's database, build files and all
# package bytes inside a disposable networkless mount and PID namespace.
set -euo pipefail
unset CDPATH
umask 077
die() { printf 'updates.sh failed: %s\n' "$*" >&2; exit 1; }
if [[ ${1:-} != --inside ]]; then
    (( EUID != 0 )) || die 'Run this test as an ordinary user.'
    # Allow a separately extracted Fedora rpm-sign binary on the test PATH.
    # The two production tools only ever invoke /usr/bin programs.
    signer=$(type -P rpmsign) || die 'Install rpm-sign to run the signing tests.'
    export PATH=/usr/bin:/bin
    cd -P -- "${BASH_SOURCE[0]%/*}/.."
    work=$(mktemp -d /tmp/aster-updates-test.XXXXXXXX)
    trap 'rm -rf -- "$work"' EXIT
    mkdir "$work/bin" "$work/inputs"
    install -m0755 -- "$signer" "$work/bin/rpmsign"
    printf 'test:x:%s:%s::/tmp/home:/usr/bin/bash\nroot:x:0:0::/tmp/home:/usr/bin/bash\n' \
        "$(id -u)" "$(id -g)" > "$work/passwd"
    printf 'test:x:%s:\nroot:x:0:\n' "$(id -g)" > "$work/group"

    # Let the actual RPM implementation check dependencies, signatures and
    # version direction. Mock only the currently installed version and refuse
    # any package mutation, even inside the disposable database.
    cat > "$work/bin/rpm" <<'GUARD'
#!/usr/bin/bash
set -eu
if [[ $1 == --query && $2 == --all && ${!#} == aster-desktop ]]; then
    cat /tmp/installed
    exit 0
fi
for arg in "$@"; do
    case "$arg" in
        --upgrade)
            [[ " $* " == *' --test '* ]] || exit 99
            printf '%s\n' "$@" > /tmp/transaction
            ;;
        --install|--erase|--freshen) exit 99 ;;
    esac
done
exec /run/bin/rpm "$@"
GUARD
    chmod 0755 "$work/bin/rpm"
    bwrap --unshare-all --new-session --die-with-parent --clearenv \
        --ro-bind /usr /usr --overlay-src /usr/bin --overlay-src "$work/bin" --ro-overlay /usr/bin \
        --symlink usr/bin /bin --symlink usr/bin /sbin --symlink usr/lib64 /lib64 --symlink usr/lib /lib \
        --tmpfs /var/tmp --tmpfs /tmp --tmpfs /run --tmpfs /usr/lib/sysimage/rpm --proc /proc --dev /dev \
        --ro-bind /usr/bin/rpm /run/bin/rpm \
        --ro-bind /etc/ld.so.cache /etc/ld.so.cache --ro-bind /etc/crypto-policies /etc/crypto-policies \
        --ro-bind /etc/selinux/config /etc/selinux/config --symlink /usr/lib/os-release /etc/os-release \
        --ro-bind "$work/passwd" /etc/passwd --ro-bind "$work/group" /etc/group \
        --ro-bind "$PWD/scripts/sign-session" /project/scripts/sign-session \
        --ro-bind "$PWD/scripts/update-session" /project/scripts/update-session \
        --ro-bind "$PWD/tests/updates.sh" /project/tests/updates.sh \
        --ro-bind "$PWD/assets/aster-prerelease.asc" /project/assets/aster-prerelease.asc \
        --bind "$work/inputs" /outputs \
        --dir /tmp/home --setenv PATH /usr/bin:/bin --setenv HOME /tmp/home \
        --setenv LC_ALL C --setenv GNUPGHOME /tmp/home/keys --chdir /tmp \
        /usr/bin/bash /project/tests/updates.sh --inside
    # A second namespace maps the calling user to its own uid 0 for real
    # RPM transactions. Mount the fixtures read-only. The host database is
    # covered by tmpfs, /usr is read-only and all writable paths disappear
    # on exit. The signing key never leaves the preceding namespace.
    bwrap --unshare-all --uid 0 --gid 0 --new-session --die-with-parent --clearenv \
        --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/bin /sbin \
        --symlink usr/lib64 /lib64 --symlink usr/lib /lib \
        --tmpfs /var/tmp --tmpfs /tmp --tmpfs /run --tmpfs /usr/lib/sysimage/rpm --proc /proc --dev /dev \
        --ro-bind /etc/ld.so.cache /etc/ld.so.cache --ro-bind /etc/crypto-policies /etc/crypto-policies \
        --ro-bind /etc/selinux/config /etc/selinux/config --symlink /usr/lib/os-release /etc/os-release \
        --ro-bind "$work/passwd" /etc/passwd --ro-bind "$work/group" /etc/group \
        --ro-bind "$work/inputs" /inputs \
        --ro-bind "$PWD/scripts/update-session" /project/scripts/update-session \
        --ro-bind "$PWD/tests/session/transactions.py" /project/tests/session/transactions.py \
        --dir /tmp/home --setenv PATH /usr/bin:/bin --setenv HOME /tmp/home \
        --setenv LC_ALL C --chdir /tmp /usr/bin/python3 -IB /project/tests/session/transactions.py
    exit
fi

[[ $PWD == /tmp && $HOME == /tmp/home && $GNUPGHOME == /tmp/home/keys &&
   -x /run/bin/rpm && $0 == /project/tests/updates.sh ]] || die 'Private test environment required.'
trap 'gpgconf --kill gpg-agent || :' EXIT
mkdir -m0700 "$GNUPGHOME"
sign=/project/scripts/sign-session
update=/project/scripts/update-session
reject() {
    local reason=$1
    shift
    rm -f transaction
    if "$@" > negative 2>&1; then die "unexpected success for $*"; fi
    if ! grep -Fq -- "$reason" negative || [[ -e transaction ]]; then
        cat negative >&2
        die "expected refusal before transaction for $*"
    fi
}

# Verify the shipped public certificate separately from the temporary
# signers. Its full primary fingerprint is pinned in Settings.
prerelease=BE68205C2C3D8CCCDD91F3C7FFDA460996520F13
certificate=/project/assets/aster-prerelease.asc
[[ $(head -n 1 "$certificate") == '-----BEGIN PGP PUBLIC KEY BLOCK-----' ]]
[[ $(gpg --no-options --batch --show-keys --with-colons "$certificate" |
    awk -F: '$1=="pub" {primary=1} $1=="fpr" && primary {print $10; primary=0}') == "$prerelease" ]]

# Exercise a primary certificate with a distinct signing subkey and an
# unrelated signing identity. Never export a secret key or reach the host.
keygen=(gpg --no-options --batch --pinentry-mode loopback --passphrase '')
fingerprint() {
    gpg --no-options --batch --list-keys --with-colons "$1" |
        awk -F: '$1=="fpr" && !seen++ { print $10 }'
}
"${keygen[@]}" --quick-generate-key 'Fixture <one@invalid.test>' ed25519 cert 1d
key=$(fingerprint one@invalid.test)
"${keygen[@]}" --quick-add-key "$key" ed25519 sign 1d
"${keygen[@]}" --quick-generate-key 'Second <two@invalid.test>' ed25519 sign 1d
other=$(fingerprint two@invalid.test)
gpg --no-options --batch --armor --export "$other" > other.asc

cat > fixture.spec <<'SPEC'
Name: %{fixture_name}
Version: 0.10.0~alpha.1
Release: 1.fc45
License: GPL-3.0-only
Summary: Inert package for the Aster signing tests
%description
A dummy file to exercise RPM's real header, payload and dependency checks.
%install
mkdir -p %{buildroot}/var/tmp/aster-fixture
echo %{version}-%{release} > %{buildroot}/var/tmp/aster-fixture/test.txt
%files
/var/tmp/aster-fixture/test.txt
SPEC
build() {
    rpmbuild -bb --quiet --define '_topdir /tmp/build' --define '_buildhost fixture' \
        --define '_tmppath /tmp' --define 'source_date_epoch_from_changelog 0' \
        --undefine __brp_linkdupes \
        --define "fixture_name $1" fixture.spec
}
build aster-desktop
name=aster-desktop-0.10.0~alpha.1-1.fc45.x86_64.rpm
unsigned=build/RPMS/x86_64/$name
sha256sum "$unsigned" > original
out='signed release'
pkg=$out/$name
cert=$out/aster.asc
"$sign" "$key" "$unsigned" "$out"
sha256sum -c original
cp -- "$pkg" /outputs/first.rpm
cp -- "$cert" /outputs/aster.asc
printf '%s\n' "$key" > /outputs/fingerprint
sed -i 's/^Version: .*/Version: 1.0.0~alpha.1/' fixture.spec
build aster-desktop
"$sign" "$key" build/RPMS/x86_64/aster-desktop-1.0.0~alpha.1-1.fc45.x86_64.rpm second
cp -- second/*.rpm /outputs/second.rpm
# A rebuilt candidate must replace its earlier package. Resetting the
# release number for the final beta must still produce an upgrade.
for fixture in rc:1.0.0~beta.1~rc.1:1 rebuilt:1.0.0~beta.1~rc.1:2 fixed:1.0.0~beta.1~rc.1:3 tuned:1.0.0~beta.1~rc.1:4 focus:1.0.0~beta.1~rc.1:5 beta:1.0.0~beta.1:1; do
    IFS=: read -r label version release <<< "$fixture"
    sed -i -e "s/^Version: .*/Version: $version/" -e "s/^Release: .*/Release: $release.fc45/" fixture.spec
    build aster-desktop
    "$sign" "$key" "build/RPMS/x86_64/aster-desktop-$version-$release.fc45.x86_64.rpm" "$label"
    cp -- "$label"/*.rpm "/outputs/$label.rpm"
done
sed -i 's/^Version: .*/Version: 0.10.0~alpha.1/' fixture.spec
[[ -s $pkg && -s $cert && $(stat -c %a "$out") == 700 ]]
verified=$("$update" verify "${key,,}" "$cert" "$pkg")
[[ $verified == $'Verified aster-desktop.x86_64  0:0.10.0~alpha.1-1.fc45\nPinned key  '"${key,,}" ]]
reject 'new output directory' "$sign" "$key" "$unsigned" "$out"
reject 'unsigned Fedora' "$sign" "$key" "$pkg" again
reject 'full primary' "$update" verify "${key: -16}" "$cert" "$pkg"
reject 'pinned primary' "$update" verify "$other" "$cert" "$pkg"
reject 'signature or digest' "$update" verify "$other" other.asc "$pkg"
reject 'signature or digest' "$update" verify "$prerelease" "$certificate" "$pkg"
reject 'signature or digest' "$update" verify "$key" "$cert" "$unsigned"
cat "$cert" other.asc > bundle.asc
reject 'pinned primary' "$update" verify "$key" bundle.asc "$pkg"
cp "$pkg" changed.rpm
truncate -s -1 changed.rpm
reject 'signature or digest' "$update" verify "$key" "$cert" changed.rpm
ln -s "$pkg" link.rpm
reject 'regular file' "$update" verify "$key" "$cert" link.rpm
mkfifo fifo
reject 'regular file' "$update" verify "$key" fifo "$pkg"
truncate -s 1048577 big.asc
reject '1 MiB' "$update" verify "$key" big.asc "$pkg"
truncate -s 1073741825 big.rpm
reject '1 GiB' "$update" verify "$key" "$cert" big.rpm
printf '%s\n' "$pkg" > manifest
reject 'binary RPM' "$update" verify "$key" "$cert" manifest
reject 'Usage' "$update" verify "$key" "$cert" "$pkg" --apply

# A valid signature on a different package or one introducing scriptlets
# must not give the maintainer's key permission to install it through Aster.
build unrelated
wrong=build/RPMS/x86_64/unrelated-0.10.0~alpha.1-1.fc45.x86_64.rpm
reject 'unsigned Fedora' "$sign" "$key" "$wrong" other
rpmsign --addsign --key-id "$key" "$wrong"
reject 'binary package' "$update" verify "$key" "$cert" "$wrong"
printf '\n%%post\necho test\n' >> fixture.spec
build aster-desktop
reject 'scriptlets' "$sign" "$key" "$unsigned" scripted
rpmsign --addsign --key-id "$key" "$unsigned"
reject 'scriptlets' "$update" verify "$key" "$cert" "$unsigned"
[[ ! -e scripted && ! -e other && ! -e again ]]

preflight() {
    rm -f transaction
    "$update" "$1" "$key" "$cert" "$pkg"
    grep -Fxq -- '--test' transaction
    grep -Fxq -- '_pkgverify_level all' transaction
    grep -Fxq -- '_keyring fs' transaction
    # The caller's path must never reach RPM's transaction, and neither the
    # checked copy nor the temporary keyring should outlive the command.
    local copy
    copy=$(tail -n 1 transaction)
    [[ $copy == /tmp/aster-update.*/aster-desktop.rpm && ! -e ${copy%/*} ]]
    grep -Fxq -- "_keyringpath ${copy%/*}/keys" transaction
    if [[ $1 == rollback ]]; then
        grep -Fxq -- '--oldpackage' transaction
    elif grep -Fxq -- '--oldpackage' transaction; then
        die 'Unexpected downgrade flag.'
    fi
}
: > installed
preflight install
reject 'administrator' "$update" install "$key" "$cert" "$pkg" --apply
reject 'one installed' "$update" upgrade "$key" "$cert" "$pkg"
echo 'aster-desktop.x86_64 linux 0:0.9.0-1.fc45' > installed
preflight upgrade
reject 'requires upgrade' "$update" rollback "$key" "$cert" "$pkg"
reject 'is installed' "$update" install "$key" "$cert" "$pkg"
echo 'aster-desktop.x86_64 linux 0:0.10.0-1.fc45' > installed
preflight rollback
reject 'requires rollback' "$update" upgrade "$key" "$cert" "$pkg"
echo 'aster-desktop.x86_64 linux 1:0.9.0-1.fc45' > installed
preflight rollback
echo 'aster-desktop.x86_64 linux 0:0.10.0~alpha.1-1.fc45' > installed
reject 'already installed' "$update" upgrade "$key" "$cert" "$pkg"
echo 'aster-desktop.x86_64 linux 0:0.9.0-1.fc45' >> installed
reject 'one installed' "$update" upgrade "$key" "$cert" "$pkg"
keyring=$(rpmkeys --list)
[[ ! -e /var/tmp/aster-fixture/test.txt && -z $keyring ]]
echo 'Signed release and offline preflight tests passed.'
