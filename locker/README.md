# Aster lock helper

Build the standalone Aster helper from the root of an Aster checkout or the extracted helper supplement. The build uses Fedora 45 on x86-64 with GCC, GNU make tools, patch, RPM, rpm2cpio, cpio, tar, gzip, util-linux, coreutils, the Fedora signing keys, Wayland development tools, libxkbcommon development files and the Cairo and PAM runtimes. The online cache preparation step also needs curl.

```sh
scripts/build-locker --fetch-only
scripts/build-locker --offline
```

A supplement already includes the cache, so run only the offline step. The result is `dist/aster-swaylock`. The script verifies both signed Fedora header packages and the bundled upstream file hashes before compiling. Its headless tests cover recognition, clearing, nonblocking messages and English and Spanish rendering. [Indicator tests](indicator-test.c) exercise immediate retries, pipe hangups and 1× to 3× output scales with simulated events. [Lock policy tests](lock-policy-test.c) verify that only a positive response authorizes unlock and unfinished conversations release their data. The tests run without accessing a Wayland or PAM service. Only the Aster session package installs the executable. Never make this helper setuid.

To prepare an offline supplement, run `scripts/build-locker --archive` with the verified cache present. It writes `build/aster-locker-source.tar.gz` once. Keep this supplement with the matching Aster sources for a complete offline session rebuild. There are no photographs, profiles, secrets, settings or executable builds in the supplement.

## Source and updates

- [swaylock v1.8.6](https://github.com/swaywm/swaylock/tree/v1.8.6) supplies unmodified PAM build inputs under [swaylock-1.8.6](swaylock-1.8.6), including its [MIT license](swaylock-1.8.6/LICENSE). Files were extracted from [Fedora 45's signed source RPM](https://dl.fedoraproject.org/pub/fedora/linux/releases/45/Everything/source/tree/Packages/s/swaylock-1.8.6-1.fc45.src.rpm). Its upstream tarball SHA-256 is `a15154348fef852fdb224112d137c393c826478b777f63479beb15e8d3812eaf`.
- [ext-session-lock-v1.xml](ext-session-lock-v1.xml) comes from the lockfile-pinned [wayland-protocols 0.32.13](https://docs.rs/crate/wayland-protocols/0.32.13/source/protocols/staging/ext-session-lock/ext-session-lock-v1.xml) crate and includes the [protocol license](LICENSE.wayland).
- [The prompt patch](aster-prompt.patch) and [prompt.c](prompt.c) add a separate, one-way display pipe and Cairo drawing. The helper uses Cairo’s PNG decoder for the pre-rendered background. Aster installs no new PAM files.
- [The lock policy patch](aster-lock-policy.patch) applies second. It requires an acknowledged compositor lock and a positive reply from the PAM worker before requesting unlock, disables core dumps in the helper, and clears partially completed conversations. The packaged wrapper keeps the existing Fedora PAM service and readiness handshake for both helpers. Verify a successful lock and unlock in a disposable Aster login before distribution.
- On a new attempt, the patch cancels the previous failure's display timer so a delayed timeout cannot hide an active scan. [The indicator](indicator.c) removes a disconnected prompt pipe only after the event loop finishes traversing its descriptors. It scales text for each output and fits longer messages inside the ring.
- Fedora updates to the system swaylock do not automatically rebuild this private copy. Before releasing updates, compare Fedora's current swaylock and libfprint changes, refresh the pinned sources and hashes when needed, rebase the small patch, rerun the tests and verify locking in a disposable login. The installed Fedora swaylock remains the startup fallback.

The [Fedora fprintd-pam package](https://packages.fedoraproject.org/pkgs/fprintd/fprintd-pam/fedora-45.html) version 1.94.5 uses [VerifyFingerSelected](https://gitlab.freedesktop.org/libfprint/fprintd/-/blob/v1.94.5/pam/pam_fprintd.c#L295) for [touch and swipe instructions](https://gitlab.freedesktop.org/libfprint/fprintd/-/blob/v1.94.5/pam/fingerprint-strings.h). Aster acts only on recognized informational requests. Unknown prompts keep the ordinary verification indicator. No fprintd source or biometric data is bundled.
