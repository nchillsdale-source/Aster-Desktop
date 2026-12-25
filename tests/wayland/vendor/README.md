# KWin test protocol

[`fake-input.xml`](kde/fake-input.xml) is an unmodified copy of KDE's
[Plasma Wayland Protocols definition](https://github.com/KDE/plasma-wayland-protocols/blob/master/src/protocols/fake-input.xml).
Martin Gräßlin holds the 2015 copyright. The file is distributed under the
[GNU Lesser General Public License, version 2.1 or later](kde/LGPL-2.1-or-later.txt).

The test harness generates temporary bindings with `wayland-scanner`. They
are used only by the isolated virtual keyboard and pointer fixture. None of this protocol,
helper or generated code is linked into Aster or required to run it.
