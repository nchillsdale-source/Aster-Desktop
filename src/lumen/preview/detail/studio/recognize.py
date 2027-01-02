"""Isolated local worker. Only the selected, flattened grayscale pixels enter.
The pipe contains no file format, history, unselected pixels or metadata.
"""
import ctypes as c
import glob
import sys


def library():
    # Fedora's SONAME includes the minor release. Accept only the system
    # Tesseract 5 ABI and never search a profile or environment path.
    for path in sorted(glob.glob('/usr/lib64/libtesseract.so.5*'), reverse=True):
        if path.split('.so.', 1)[1].split('.')[0] != '5':
            continue
        try:
            return c.CDLL(path)
        except OSError:
            pass
    return None


def recognize(api, width, height, language, data):
    void, string, number = c.c_void_p, c.c_char_p, c.c_int

    def function(name, result, *args):
        call = getattr(api, name)
        call.argtypes = args
        call.restype = result
        return call

    create = function('TessBaseAPICreate', void)
    init = function('TessBaseAPIInit3', number, void, string, string)
    set_image = function('TessBaseAPISetImage', None, void, string, number, number, number, number)
    set_dpi = function('TessBaseAPISetSourceResolution', None, void, number)
    set_layout = function('TessBaseAPISetPageSegMode', None, void, number)
    read = function('TessBaseAPIGetUTF8Text', void, void)
    free = function('TessDeleteText', None, void)
    delete = function('TessBaseAPIDelete', None, void)
    handle = create()
    if not handle:
        return b'!'
    try:
        if init(handle, b'/usr/share/tesseract/tessdata', language.encode('ascii')) != 0:
            return b'?'
        set_image(handle, data, width, height, 1, width)
        set_dpi(handle, 200)
        set_layout(handle, 6)  # A single selected text block, including one line.
        text = read(handle)
        if not text:
            return b'!'
        try:
            return b'=' + c.string_at(text)
        finally:
            free(text)
    finally:
        delete(handle)


width, height = map(int, sys.argv[1:3])
language = sys.argv[3]
if language not in ('eng', 'spa', 'eng+spa') or not 1 <= width * height <= 16777216:
    raise SystemExit(1)
pixels = sys.stdin.buffer.read(width * height + 1)
if len(pixels) != width * height or width <= 0 or height <= 0:
    raise SystemExit(1)
lib = library()
sys.stdout.buffer.write(b'?' if lib is None else recognize(lib, width, height, language, pixels))
