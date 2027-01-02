"""Drive the interactive updater inside a disposable rootless RPM namespace.

Do not execute this program on the host. The launcher exposes only the
fixture packages read-only, a private database, a temporary root, and
the supported updater. No real installation or host key is ever needed.
"""
import os
import pty
from pathlib import Path
import subprocess


def check_database(version):
    # This query and the fixture file must agree after every transition,
    # including a declined prompt and the downgrade back to the first build.
    output = subprocess.check_output(
        ["rpm", "-qa", "--queryformat", "%{VERSION}-%{RELEASE}\\n"], text=True
    )
    assert output.strip() == version, output
    contents = Path("/var/tmp/aster-fixture/test.txt")
    assert (contents.read_text().strip() if contents.exists() else "") == version
    assert not subprocess.check_output(["rpmkeys", "--list"])


def transaction(action, name, answer=None):
    # A PTY exercises the same interactive guard used by an administrator.
    # Preload the exact response instead of depending on timing or a shell.
    master, slave = pty.openpty()
    try:
        os.write(master, ((answer or action) + "\n").encode())
        process = subprocess.run(
            ["/project/scripts/update-session", action, fingerprint,
             "/inputs/aster.asc", f"/inputs/{name}.rpm", "--apply"],
            stdin=slave, capture_output=True, timeout=40, text=True,
        )
    finally:
        os.close(master)
        os.close(slave)
    if answer:
        assert process.returncode != 0 and "Cancelled." in process.stderr, process
    else:
        assert process.returncode == 0 and f"{action} complete." in process.stdout, process


if __name__ == "__main__":
    if (os.getuid() != 0 or Path(__file__) != Path("/project/tests/session/transactions.py")
            or not Path("/inputs/aster.asc").is_file() or not __debug__):
        raise SystemExit("Use tests/updates.sh as an ordinary user.")
    fingerprint = Path("/inputs/fingerprint").read_text().strip()
    check_database("")
    transaction("install", "first", "cancel")
    check_database("")
    transaction("install", "first")
    check_database("0.10.0~alpha.1-1.fc45")
    transaction("upgrade", "second")
    check_database("1.0.0~alpha.1-1.fc45")
    transaction("upgrade", "rc")
    check_database("1.0.0~beta.1~rc.1-1.fc45")
    transaction("upgrade", "rebuilt")
    check_database("1.0.0~beta.1~rc.1-2.fc45")
    transaction("upgrade", "fixed")
    check_database("1.0.0~beta.1~rc.1-3.fc45")
    transaction("upgrade", "tuned")
    check_database("1.0.0~beta.1~rc.1-4.fc45")
    transaction("upgrade", "focus")
    check_database("1.0.0~beta.1~rc.1-5.fc45")
    transaction("upgrade", "beta")
    check_database("1.0.0~beta.1-1.fc45")
    transaction("rollback", "focus")
    check_database("1.0.0~beta.1~rc.1-5.fc45")
    transaction("rollback", "tuned")
    check_database("1.0.0~beta.1~rc.1-4.fc45")
    transaction("rollback", "fixed")
    check_database("1.0.0~beta.1~rc.1-3.fc45")
    transaction("rollback", "rebuilt")
    check_database("1.0.0~beta.1~rc.1-2.fc45")
    transaction("rollback", "rc")
    check_database("1.0.0~beta.1~rc.1-1.fc45")
    transaction("rollback", "first")
    check_database("0.10.0~alpha.1-1.fc45")
    print("Confirmed install, upgrade, rollback, cancellation and key isolation passed.")
