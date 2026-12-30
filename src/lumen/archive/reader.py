"""Stream an archive from stdin. The sandbox contains no destination path."""
import json
import stat
import sys
import tarfile
import zipfile

source = sys.stdin.buffer
out = sys.stdout.buffer
kind, picks = sys.argv[1:]
budget = 2 << 30
count = 0


def stop(code):
    out.write(code + b"\n")
    raise SystemExit(1)


def entry(name, folder, size, open_stream):
    global count, budget
    if len(name) > 4096 or size < 0 or (folder and size != 0):
        stop(b"invalid")
    budget -= size
    if budget < 0 or count >= 20000:
        stop(b"large")
    out.write(json.dumps([name, folder, size]).encode("ascii") + b"\n")
    chosen = picks != "-" and picks[count] == "1"
    count += 1
    if not chosen or folder:
        return
    # Enforce declared sizes even when a decoder yields excess bytes. One
    # final read also checks each selected ZIP member's CRC at end of file.
    with open_stream() as stream:
        while size:
            block = stream.read(min(size, 65536))
            if not block:
                stop(b"invalid")
            out.write(block)
            size -= len(block)
        if stream.read(1):
            stop(b"invalid")


def read_zip():
    with zipfile.ZipFile(source) as archive:
        for item in archive.infolist():
            if item.flag_bits & 1:
                stop(b"encrypted")
            folder = item.is_dir()
            mode = stat.S_IFMT(item.external_attr >> 16)
            if mode not in (0, stat.S_IFDIR if folder else stat.S_IFREG):
                stop(b"special")
            if item.orig_filename != item.filename:
                stop(b"invalid")
            entry(item.filename, folder, item.file_size, lambda: archive.open(item))


def read_tar():
    # Stream members in order. Never call extract(), write an archive's
    # paths, or ask tarfile to follow a link to another member.
    with tarfile.open(fileobj=source, mode="r|*") as archive:
        for item in archive:
            if not (item.isdir() or item.isreg()) or item.issparse():
                stop(b"special")
            entry(item.name, item.isdir(), item.size, lambda: archive.extractfile(item))


try:
    if kind == "zip":
        read_zip()
    else:
        read_tar()
except (MemoryError, OverflowError):
    stop(b"large")
except Exception:
    stop(b"invalid")
out.write(b"end\n")
