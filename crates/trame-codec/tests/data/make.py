"""Writes the streams of this directory, each by the reference tool of its
format, from a text that `tests/reference.rs` writes again the same way.

Run it as `python3 make.py` from this directory, with `gzip` and `base64`
on the path and the packages `lz4`, `zstandard` and `zlib-ng`, which hold the
reference libraries. The files are committed, so the tests do not need any of it. They
were written by Python 3.13.18 with zlib 1.3, gzip 1.12, coreutils 9.4,
lz4 4.4.5, zstandard 0.26.0 and zlib-ng 1.1.0 with zlib-ng 2.3.3.
"""
import base64, binascii, subprocess, textwrap, zlib

import lz4.frame, zstandard
from zlib_ng import zlib_ng


def rows(count):
    line = "{:05} the shuttle carries thread {} over warp {}\n"
    return "".join(line.format(n, n * n % 13, n * 7 % 11) for n in range(count)).encode()


def write(name, data):
    open(name, "wb").write(data)


short, long = rows(12), rows(3000)

run = lambda command, data: subprocess.run(command, input=data, stdout=subprocess.PIPE, check=True).stdout
write("base64-76.txt", run(["base64"], short))
write("base64-crlf.txt", base64.encodebytes(short).replace(b"\n", b"\r\n"))
write("base64url.txt", base64.urlsafe_b64encode(bytes(range(256))))
write("hex.txt", binascii.hexlify(short))
write("hex-60.txt", "\n".join(textwrap.wrap(short.hex(), 60)).encode())
write("hex-upper.txt", base64.b16encode(short))

write("zlib-9.bin", zlib.compress(long, 9))
write("zlib-runs.bin", (lambda c: c.compress(long[:4000]) + c.flush())(zlib.compressobj(6, 8, 12, 8, zlib.Z_RLE)))
write("zlib-ng-3.bin", zlib_ng.compress(long[:20000], 3))
write("zlib-ng-8.bin", zlib_ng.compress(long[:20000], 8))
write("deflate.bin", zlib.compress(long, 6, wbits=-15))
write("rows.txt", short)
subprocess.run(["touch", "-d", "2001-02-03T04:05:06Z", "rows.txt"], check=True)
write("gzip-name.bin", run(["gzip", "-c", "-9", "rows.txt"], b""))
subprocess.run(["rm", "rows.txt"], check=True)
write("gzip-stdin.bin", run(["gzip", "-1"], long))

write("lz4-linked.bin", lz4.frame.compress(long, block_size=lz4.frame.BLOCKSIZE_MAX64KB, block_linked=True, content_checksum=True, block_checksum=True, store_size=True))
write("lz4-size.bin", lz4.frame.compress(short, content_checksum=False, store_size=True))
write("lz4-high.bin", lz4.frame.compress(long, compression_level=12, store_size=False))

write("zstd-3.bin", zstandard.ZstdCompressor(level=3).compress(long))
write("zstd-19.bin", (lambda c: c.compress(long) + c.flush())(zstandard.ZstdCompressor(level=19, write_checksum=True).compressobj()))
