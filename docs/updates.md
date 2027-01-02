# Signed updates and rollback

Aster Desktop 1.0 Beta 1 RC 1 bundles the shell, Lumen, `aster-comp` and the [lock helper](lock-screen.md#what-runs-during-lock) in a single Fedora 45 x86-64 RPM. You choose when to check and apply an update. Keep a working alternative desktop and a backup.

## Verify the Beta 1 candidate

Download the [matching files](packaging.md#release-files) from **Assets** on the [Beta 1 RC 1 release page](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-beta.1.rc.1). Use the named desktop ZIP for verification. GitHub’s automatic **Source code** archives have different checksums. The package is `Aster-Desktop-1.0-Beta-1-RC1.fc45.x86_64.rpm`. Its RPM version is `1.0.0~beta.1~rc.1-5.fc45`. The earlier [Alpha 5 download](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.5) is unsigned.

**Aster Desktop Prerelease Signing** uses the primary fingerprint `BE68 205C 2C3D 8CCC DD91 F3C7 FFDA 4609 9652 0F13`. Confirm all ten groups separately with the maintainer before trusting the first beta. A fingerprint copied from the same unverified download cannot establish its origin. A signing subkey signs both the RPM and `SHA256SUMS`.

Put the RPM, `aster.asc`, `SHA256SUMS` and `SHA256SUMS.asc` in a new private folder. **For a first install or if the installed verification helper is missing or untrusted, include `Aster-Desktop-1.0-Beta-1-RC1.zip`.** Add any other release files you want to check.

A source-only preview needs the desktop ZIP, `aster.asc` and both checksum files. Set `preview_only=yes` in the example for this case. It checks the ZIP and skips the RPM step. Use `preview_only=no` before any installation.

Use [GnuPG](https://gnupg.org/) for these checks and `unzip` to extract the desktop ZIP. For installation or rollback, save your work and sign out of Aster first. Open **Bash** in that folder from another desktop and use the same terminal throughout. Run the following after confirming the primary fingerprint. This uses a temporary public keyring and [GnuPG’s signer check](https://gnupg.org/documentation/manuals/gnupg/GPG-Configuration-Options.html).

```bash
preview_only=no
fingerprint=BE68205C2C3D8CCCDD91F3C7FFDA460996520F13
package="$PWD/Aster-Desktop-1.0-Beta-1-RC1.fc45.x86_64.rpm"
key="$PWD/aster.asc"
tree=Aster-Desktop-1.0-Beta-1-RC1
unset action tool
installed=/usr/libexec/aster-desktop/scripts/update-session
(
    set -euo pipefail
    GNUPGHOME=$(mktemp -d)
    trap 'rm -rf -- "$GNUPGHOME"' EXIT
    export GNUPGHOME
    gpg --no-options --batch --no-autostart --disable-dirmngr --import "$key"
    gpg --no-options --batch --no-autostart --disable-dirmngr \
        --assert-signer "$fingerprint" --verify SHA256SUMS.asc SHA256SUMS
    if [[ "$preview_only" != yes ]]; then
        test -f "$package"
        grep -Fxq "$(sha256sum -- "${package##*/}")" SHA256SUMS
    fi
    grep -Fxq "$(sha256sum -- aster.asc)" SHA256SUMS
    if [[ "$preview_only" == yes || ! -x "$installed" || -e "$tree.zip" ]]; then
        test -f "$tree.zip"
        grep -Fxq "$(sha256sum -- "$tree.zip")" SHA256SUMS
    fi
    sha256sum --check --strict --ignore-missing SHA256SUMS
)
```

Expect a good signature, the independently verified primary fingerprint in the asserted signer line, and **OK** for each file you plan to use. GnuPG may report unknown local trust in an empty keyring. Stop if any command fails, a file is missing from the report or the fingerprint differs. The [RPM check](#verify-from-a-terminal) below is a second, separate step.

## Upgrading an unsigned alpha

1. From your usual profile, [export preferences](backups.md) and back up the [full profile](usage.md#files-and-limitations) and your files. Keep the old package and its original checksum. A downgrade leaves profile changes in place. You can also inspect the incoming RPM in [Settings](#check-a-release-in-settings) before signing out.
2. Save your work and sign out of Aster. Open a terminal in Plasma or another desktop. Check the [signed file list](#verify-the-beta-1-candidate), then [verify the RPM](#verify-from-a-terminal). The helper checks the incoming file even if the installed build is unsigned.
3. In that same terminal, [preview the upgrade](#preview-and-apply), then review and confirm it.
4. Run `/usr/libexec/aster-desktop/scripts/doctor --session` and `rpm -q aster-desktop`. Expect `aster-desktop-1.0.0~beta.1~rc.1-5.fc45.x86_64`. Sign out and choose **Aster** or **Aster (Safe Mode)**.

Read the [migration notes](releases.md#beta-1-rc-1) before your first normal login. If login fails, return to the other desktop and follow [session recovery](packaging.md#recover-a-session).

## Check a release in Settings

The incoming RPM must be **signed**. Your installed copy of Aster can be an unsigned alpha.

1. Obtain the signed RPM and the signer’s **public** key. Confirm the full primary OpenPGP fingerprint through a separate trusted channel. A fingerprint supplied only alongside the download cannot establish who sent it. Confirm that the signer still controls that key and that it has not been revoked.
2. In **Aster Settings → System → Updates**, find **Verify a Local Package** on the **Updates & Recovery** page. Choose the RPM. On a trusted Beta 1 installation, **Use Aster Beta Key** fills in the bundled public certificate and the pinned fingerprint. On earlier versions or for a different signer, choose the key file and enter its verified fingerprint. Spaces between groups are allowed.
3. Select **Verify Package**. Check the exact version and release against the one you intended to use. If verification fails, stop and check all three inputs with the maintainer.
4. Choose **Upgrade**, **Roll Back** or **First Install** and select **Copy Preview**. Paste the command into a terminal, review it and run it as an ordinary user. The command contains local file paths and the public fingerprint. Clipboard history may retain that text.

Settings performs the check locally. It never requests an administrator password or installs software. A check times out after 30 seconds. For slow removable storage, copy both files to a local folder before retrying.

## Verify from a terminal

Choose **one** helper in the same terminal.

**Trusted installed helper.** Use this command only if you already trust the installed copy.

```bash
test -x "$installed" && tool="$installed"
```

**First installation, missing helper or untrusted helper.** Confirm that the signed list check reported **Aster-Desktop-1.0-Beta-1-RC1.zip: OK**. Extract that verified ZIP into a new directory.

```bash
unset tool
test ! -e "$tree" && test ! -L "$tree" && unzip -q "$tree.zip" && tool="$PWD/$tree/scripts/update-session"
```

If extraction fails, stop. To start over, use a new private folder and repeat the signed list check. Review the extracted `scripts/update-session` before running it.

**Verify the RPM.** Run this command only after selecting the helper you trust.

```bash
"$tool" verify "$fingerprint" "$key" "$package"
```

If you changed desktops or opened a new shell, repeat the verification in a fresh folder in that terminal. For another release, substitute its actual paths and independently confirmed primary fingerprint. The helper expects 40 or 64 hexadecimal characters without spaces and regular files up to 1 MiB for the certificate and 1 GiB for the package. It rejects symlinks.

`verify` needs Bash, coreutils and [Fedora 45’s RPM 6.1](https://packages.fedoraproject.org/pkgs/rpm/rpm/fedora-45.html). Verification uses temporary private copies and a separate [RPM keyring](https://rpm.org/docs/latest/man/rpm-config.5). [rpmkeys](https://rpm.org/docs/latest/man/rpmkeys.8) must find exactly the pinned primary key and validate the signature and digests. The helper rejects package lists, source RPMs, other package names, unexpected architectures or Fedora release tags, packages declaring obsoletes, and package scriptlets or triggers. It leaves the system keyring and personal GnuPG keys alone.

A valid signature establishes which key signed the bytes. You still need to trust the signer, build process, package contents and any already-installed system triggers. An offline check cannot discover a newly revoked key or prove a release is current. Review a changed fingerprint independently before using it.

## Preview and apply

Continue in the same Bash terminal after [verifying the RPM](#verify-from-a-terminal). Run one assignment from the table to select the action before running the preview. All three run a fresh signature check and [RPM’s test transaction](https://rpm.org/docs/latest/man/rpm.8). Version comparisons follow [RPM epoch, version and release ordering](https://rpm.org/docs/latest/man/rpm-version.7).

| Action | Required state |
| --- | --- |
| `action=install` | No Aster RPM installed |
| `action=upgrade` | Exactly one installed version, older than the selected package |
| `action=rollback` | Exactly one installed version, newer than the selected package |

```bash
"$tool" "$action" "$fingerprint" "$key" "$package"
```

If dependencies are missing, review the [session requirements](packaging.md) and install the required Fedora packages separately using [DNF5](https://dnf5.readthedocs.io/en/latest/commands/install.8.html). Retry the preview. Aster uses RPM directly so only the selected key is trusted for the transaction. It does not fetch dependencies, create a DNF history entry or take a system snapshot.

Before proceeding, keep a known-good signed release, its public certificate and the independently recorded fingerprint when available. If this is your first signed release, plan recovery from a snapshot or a separately verified previous package. Back up your files and Aster profile, ideally with a VM snapshot. A [portable settings backup](backups.md) covers only selected preferences.

**Stay signed out of Aster.** In the same terminal on the other desktop, an administrator can apply the reviewed action. Confirm that `$tool` points to a trusted, administrator-controlled copy of the helper before using `sudo`. Avoid running another package manager concurrently.

```bash
sudo "$tool" "$action" "$fingerprint" "$key" "$package" --apply
```

The helper verifies the current copies again, previews the transaction and asks you to type the action name. Check the displayed old and new versions at that point. Anything else cancels. Afterward run `/usr/libexec/aster-desktop/scripts/doctor --session` as your regular user and follow the [login checks](packaging.md#check-the-installed-system).

## Safe mode

Use **System → Updates → Use Safe Mode Once** to try a fresh profile at the next launch. Reopening Settings in the current window leaves that choice armed. You can also choose **Aster (Safe Mode)** at the greeter, or start a temporary preview with `./run --safe` or `./run --nested --safe`.

Aster uses a temporary settings directory, a still background, software wallpaper rendering and native Wayland. The normal profile is available at the following launch. A separate application bus also isolates `./run --safe --files` from an existing Lumen window. Safe mode does **not** isolate your files, installed apps or computer settings. File operations, commands, sound and network changes can still affect the computer.

If the display remains unusable, choose the previous desktop at login. Keep a copy of important data and a verified previous build before trying an upgrade.

## Return to the previous release

If a preference prevents startup, try **Aster (Safe Mode)** at login first. For a package rollback, use the working alternative desktop and select your **older** signed RPM, its public key and independently trusted fingerprint. Repeat the preview and apply steps with `action=rollback`. Only this action enables RPM’s downgrade option. Never roll back to a release known to be unsafe.

Beta 1 RC 1 is Aster’s first signed candidate. For an unsigned predecessor, use the [alpha recovery instructions](#returning-to-an-unsigned-alpha).

This changes the package only. It does not restore configuration, projects, system dependencies or data formats. Keep the old release and a trusted copy of the verification helper outside the installation. Aster neither downloads old versions nor saves them automatically. If you have no suitable older artifact or the system package database needs repair, restore your test snapshot.

### Returning to an unsigned alpha

The verifier requires a signed package for rollback. Prefer restoring a pre-upgrade snapshot when the previous package is unsigned. If you still have a previously trusted local alpha, confirm its exact original checksum from your own records. From another desktop, preview `dnf5 --assumeno downgrade ./your-previous-package.rpm` with the actual filename. Check that only Aster changes. If policy permits and you accept the change, repeat with `sudo` and omit `--assumeno`. Keep signature policies enabled. Restore the old profile separately with Aster closed.

### Returning from Alpha 5 to Alpha 4

Save your work and sign out of Aster. From your other desktop, put the trusted [Alpha 4 RPM and its own `SHA256SUMS`](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.4) in an empty directory. Check the [Alpha 4 digest](verification.md#alpha-4) before continuing. If your machine requires signatures, restore an approved pre-upgrade snapshot. The Alpha 4 RPM is unsigned.

In that directory, check the file first. If the result is **OK**, preview the downgrade.

```sh
grep -F '  Aster-Desktop-1.0-Alpha-4.fc45.x86_64.rpm' SHA256SUMS | sha256sum --check --strict -
dnf5 --repo=fedora --repo=updates --assumeno downgrade ./Aster-Desktop-1.0-Alpha-4.fc45.x86_64.rpm
```

Proceed only if DNF proposes the expected Aster downgrade. Review the transaction again before confirming.

```sh
sudo dnf5 --repo=fedora --repo=updates --setopt=defaultyes=False downgrade ./Aster-Desktop-1.0-Alpha-4.fc45.x86_64.rpm
```

Check `rpm -q aster-desktop` for `aster-desktop-1.0.0~alpha.4-1.fc45.x86_64` and run `/usr/libexec/aster-desktop/scripts/doctor --session`. Alpha 4 uses the shared desktop startup list and lacks Alpha 5’s HDR and color controls. A downgrade leaves newer user files in place. Keep a separate copy of the original profile and display settings.

### Returning from Alpha 4 to Alpha 3

For the unsigned Fedora test builds, sign out of Aster and work from the other desktop. Use an empty directory for the [Alpha 3 RPM and its own checksums](https://github.com/nchillsdale-source/Aster-Desktop/releases/tag/v1.0.0-alpha.3). Confirm the source and digest independently. If your policy requires signatures, restore an approved pre-upgrade snapshot. The Alpha 3 RPM is unsigned.

```sh
grep -F '  Aster-Desktop-1.0-Alpha-3.fc45.x86_64.rpm' SHA256SUMS | sha256sum --check --strict -
dnf5 --repo=fedora --repo=updates --assumeno downgrade ./Aster-Desktop-1.0-Alpha-3.fc45.x86_64.rpm
```

Expect **OK** and a preview of the Aster downgrade. Stop on a mismatch or an unexpected package change. To proceed with a trusted package, review the transaction again before confirming.

```sh
sudo dnf5 --repo=fedora --repo=updates --setopt=defaultyes=False downgrade ./Aster-Desktop-1.0-Alpha-3.fc45.x86_64.rpm
```

Check `rpm -q aster-desktop` before signing out. The Alpha 3 package reports `aster-desktop-1.0.0~alpha.3-1.fc45.x86_64`.

## Sign a local build

Maintainers need [rpm-sign](https://packages.fedoraproject.org/pkgs/rpm/rpm-sign/fedora-45.html), `gnupg2` and a signing identity they already control. Follow the [build and inspection steps](packaging.md#build-and-inspect-the-package) using a new directory with exactly one trusted, unsigned release. Increase the version or RPM release before replacing a published build.

Run from the project root without administrator privileges. Select the full primary fingerprint for the identity in your normal GnuPG directory or a deliberately selected `GNUPGHOME`. Use a fresh private output directory for each release.

```bash
read -r -p 'Maintainer primary fingerprint: ' fingerprint
scripts/sign-session "$fingerprint" build/session-rpms/*.rpm build/signed-release
```

The script checks the unsigned build, signs a copy with [rpmsign](https://rpm.org/docs/latest/man/rpmsign.1), exports only the [public certificate](https://www.gnupg.org/documentation/manuals/gnupg/Operational-GPG-Commands.html) and verifies the pair before publishing them together in the local output directory. GnuPG handles any passphrase prompt. The original RPM stays unsigned. The output contains the signed RPM and `aster.asc`. Distribute only those public files, retain a previous working pair, and communicate the fingerprint separately. No project keys are generated or uploaded by this command.

## Regression checks

`tests/updates.sh` requires the Fedora RPM build tools, `rpm-sign`, `gnupg2`, Python 3 and Bubblewrap with user namespaces. It creates temporary signing identities, a private RPM database and inert test packages in an offline sandbox. It checks real signatures and dependency previews with simulated installed versions. A second, disposable user namespace exercises the real confirmation prompt, cancellation, installation, upgrade and rollback with signed one-file fixtures and an empty RPM database. It checks the installed version, file contents and keyring after every action. The host RPM database stays outside the test. Private Wayland tests exercise Settings with a simulated verifier.

```bash
tests/updates.sh
./dev cargo test --locked --bin aster-desktop shell::settings::verify
scripts/test-wayland local_package_verification
scripts/test-wayland --nested local_package_verification
```
