"""Writes the sample files of this directory.

Every file comes out of a real encoder: zlib, wave, zipfile, json and base64
from the Python 3 standard library, Pillow for JPEG and PyYAML for YAML. Run it as
`python3 make.py` from this directory. The files are committed, so the tests
do not need Python.

The committed files were written by Python 3.13.18, Pillow 13.0.0 and PyYAML
6.0.3. Another version of Pillow may encode the JPEG differently: the tests
state what they expect of each file, segment by segment.
"""
import base64, io, json, struct, wave, zipfile, zlib

import yaml
from PIL import Image


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


rows = b"".join(b"\x00" + bytes(range(9 * y, 9 * y + 9)) for y in range(2))
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", 3, 2, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(rows, 9))
    + chunk(b"IEND", b"")
)
open("tiny.png", "wb").write(png)

out = io.BytesIO()
with wave.open(out, "wb") as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(44100)
    w.writeframes(struct.pack("<8h", 0, -1, 1000, -1000, 32767, -32768, 12, -12))
open("tiny.wav", "wb").write(out.getvalue())

# Two members at a fixed date, one stored and one deflated: the directory at
# the end of the file says where each one starts.
out = io.BytesIO()
with zipfile.ZipFile(out, "w") as z:
    z.writestr(zipfile.ZipInfo("hello.txt", date_time=(1980, 1, 1, 0, 0, 0)), b"hello, trame\n")
    packed = zipfile.ZipInfo("dir/rows.bin", date_time=(1980, 1, 1, 0, 0, 0))
    # An extra field and a comment of different lengths: whoever reads the
    # directory has to step over both.
    packed.extra = b"tr\x02\x00ok"
    packed.comment = b"rows"
    z.writestr(packed, rows * 8, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
open("tiny.zip", "wb").write(out.getvalue())

# A picture with enough detail for the scan to hold stuffed 0xff bytes, and
# restart markers so that the scan holds markers that do not end it.
image = Image.new("RGB", (48, 32))
image.putdata([((x * 37 + y * 91) % 256, (x * x + 7 * y) % 256, (x ^ (y * 5)) * 3 % 256) for y in range(32) for x in range(48)])
out = io.BytesIO()
image.save(out, "JPEG", quality=92, optimize=True, restart_marker_blocks=2, comment=b"trame sample")
open("tiny.jpg", "wb").write(out.getvalue())

document = {
    "name": "trame",
    "version": 3,
    "ratio": -12.5e-3,
    "big": 6.02e23,
    "ok": True,
    "nothing": None,
    "text": 'a "quoted" word, a \\ and a tab\there',
    "control": "\u0001 and \u00e9",
    "tags": ["alpha", "beta", ""],
    "empty": {"list": [], "map": {}},
    "records": [{"id": 1, "size": 0}, {"id": 2, "size": 65535, "nested": [[1, 2], [3]]}],
}
open("sample.json", "w", encoding="utf-8", newline="\n").write(json.dumps(document, indent=2, ensure_ascii=False) + "\n")
open("compact.json", "w", encoding="utf-8").write(json.dumps(document, separators=(",", ":")))

config = {
    "name": "trame",
    "version": 3,
    "ratio": 0.25,
    "enabled": True,
    "nothing": None,
    "title": "a: b",
    "quote": "it's",
    "empty": "",
    "tags": ["alpha", "beta"],
    "limits": {"depth": 64, "calls": 192, "inner": {"a": 1, "b": "two words"}},
    "records": [{"id": 1, "kind": "u4le"}, {"id": 2, "kind": "str", "sizes": [1, 2, 3], "more": {"x": 1}}],
    "matrix": [[1, 2], [3, 4]],
}
text = "# written by PyYAML\n---\n" + yaml.safe_dump(config, default_flow_style=False, sort_keys=False)
open("sample.yaml", "w", encoding="utf-8", newline="\n").write(text)

open("tiny.png.b64", "wb").write(base64.encodebytes(png * 2))
