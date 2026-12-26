"""What the notebooks of the research share: the corpus, the commands of
trame, and the codes.

Nothing here judges a structure. A code is a function from bytes to a
number of bits for which a decoder exists; each says which.

Where things are is told by the environment:

    TRAME         the `trame` command        (default: target/release/trame)
    TRAME_LAB     the `trame-lab` command    (default: target/release/trame-lab)
    TRAME_CORPUS  the store of the corpus    (no default: it is outside git)
"""

import hashlib
import json
import lzma
import os
import subprocess
import zlib
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import pandas as pd
from scipy.special import gammaln

ROOT = Path(__file__).resolve().parent.parent
TRAME = Path(os.environ.get("TRAME", ROOT / "target/release/trame"))
LAB = Path(os.environ.get("TRAME_LAB", ROOT / "target/release/trame-lab"))
GALLERY = ROOT / "kaitai/formats"
OURS = ROOT / "formats"

# One field of a record of `trame-lab spans`.
SPAN = np.dtype([("start", "<u8"), ("end", "<u8"), ("field", "<u4"), ("inside", "<u4")])


def store():
    """The directory the files of the corpus were fetched into."""
    return Path(os.environ["TRAME_CORPUS"])


def sealed(kind):
    """Whether a type is of the sealed set: one category of the gallery in
    three, drawn by a hash of its name before any file was measured. The
    research does not read the files of these types (`research/README.md`)."""
    category = kind.split("/")[0].encode()
    return int(hashlib.sha256(b"trame sealed set 1:" + category).hexdigest(), 16) % 3 == 0


def manifest(opened=False):
    """The files of the corpus that are in the store: one row each, with the
    type, the size, and the path of the file and of its description. Those
    of the sealed set are left out, unless they are opened: then say so."""
    table = pd.read_csv(ROOT / "corpus/manifest.tsv", sep="\t", comment="#")
    if not opened:
        table = table[[not sealed(kind) for kind in table["type"]]].reset_index(drop=True)
    table["file"] = [store() / kind / name for kind, name in zip(table["type"], table["blake3"])]
    table["description"] = [GALLERY / kind for kind in table["type"]]
    here = [path.is_file() for path in table["file"]]
    return table[here].reset_index(drop=True)


def run(command, *args, stdin=None, timeout=120):
    """A command of trame: what it wrote, and how it ended."""
    done = subprocess.run(
        [str(command), *map(str, args)], input=stdin, capture_output=True, timeout=timeout
    )
    return done.stdout, done.returncode, done.stderr.decode(errors="replace")


@dataclass
class Record:
    """What a description found in a file (`trame-lab spans`)."""

    head: dict
    spans: np.ndarray
    streams: list

    @property
    def matches(self):
        return self.head["matches"]

    def leaves(self):
        """The fields that hold no other."""
        return self.spans[self.spans["inside"] == 0]

    def path(self, field):
        return self.head["fields"][str(field)]

    def bytes_of(self, data, span):
        """The bytes of a field: in the file, or in what was decoded."""
        start, end = int(span["start"]), int(span["end"])
        if end <= len(data) or start == end:
            return data[start:end]
        for told, stream in zip(self.head["streams"], self.streams):
            if told["start"] <= start and end <= told["start"] + told["len"]:
                return stream[start - told["start"] : end - told["start"]]
        raise ValueError(f"no bytes at {start}..{end}")


def records(blob):
    """The records that `trame-lab spans` wrote, one for each file."""
    at = 0
    while at < len(blob):
        line = blob.index(b"\n", at)
        head = json.loads(blob[at:line])
        at = line + 1
        count = head.get("spans", 0)
        spans = np.frombuffer(blob, SPAN, count, at)
        at += count * SPAN.itemsize
        streams = []
        for told in head.get("streams", []):
            streams.append(blob[at : at + told["len"]])
            at += told["len"]
        yield Record(head, spans, streams)


def spans(description, files, dirs=(GALLERY,), timeout=600):
    """What a description finds in each of these files."""
    include = [part for directory in dirs for part in ("-I", directory)]
    out, code, err = run(LAB, "spans", *include, description, *files, timeout=timeout)
    if code != 0:
        raise RuntimeError(err.strip())
    return list(records(out))


def follows(description, files, dirs=(GALLERY,), most=200, timeout=900):
    """What of each of these files follows from the rest of it: for each
    file, whether the writer makes it again from its values, and the
    classes of values that can all be left out at once (`trame-lab
    follows`)."""
    include = [part for directory in dirs for part in ("-I", directory)]
    out, code, err = run(LAB, "follows", *include, "--most", most, description, *files, timeout=timeout)
    if code != 0:
        raise RuntimeError(err.strip())
    return [json.loads(line) for line in out.splitlines()]


# The codes. Each is the length in bits of a message that a decoder reads
# back, given how many bytes there are where the code says so.


def bits_plain(data):
    """Eight bits a byte. Decoder: the bytes themselves, given their number."""
    return 8.0 * len(data)


def bits_kt(data, symbols=256):
    """Bytes drawn one after the other with the probabilities of Krichevsky
    and Trofimov: each symbol as often as it was seen, plus a half.
    Decoder: an arithmetic decoder with the same counts, given the number of
    bytes. The length is that of the ideal code, which an arithmetic coder
    reaches within two bits."""
    counts = np.bincount(np.frombuffer(data, np.uint8), minlength=symbols).astype(float)
    total = counts.sum()
    log_p = (
        gammaln(symbols / 2)
        - gammaln(total + symbols / 2)
        + gammaln(counts + 0.5).sum()
        - symbols * gammaln(0.5)
    )
    return float(-log_p / np.log(2))


def bits_deflate(data):
    """Deflate without a header, at its strongest setting. Decoder: zlib.
    The stream says where it ends."""
    coder = zlib.compressobj(9, zlib.DEFLATED, -15)
    return 8.0 * len(coder.compress(bytes(data)) + coder.flush())


_LZMA2 = [{"id": lzma.FILTER_LZMA2, "preset": 9 | lzma.PRESET_EXTREME}]


def bits_lzma(data):
    """LZMA2 without a container, at its strongest preset. Decoder: xz.
    The stream says where it ends."""
    return 8.0 * len(lzma.compress(bytes(data), format=lzma.FORMAT_RAW, filters=_LZMA2))


def bits_int(value):
    """A whole number of zero or more, by the code of Elias called delta.
    Decoder: that of the code; it says where it ends."""
    value = int(value) + 1
    length = value.bit_length()
    return float(length - 1 + 2 * (length.bit_length() - 1) + 1)


def bits_whole(value):
    """A whole number with a sign, by the code of Elias: 0, -1, 1, -2, 2 and
    so on take the places of 0, 1, 2, 3, 4."""
    value = int(value)
    return bits_int(2 * value if value >= 0 else -2 * value - 1)


def bits_learnt(values, base, theta=1.0):
    """The bits of each value of a sequence, by a code that learns as they
    come: a value met `c` times among the `i` before it has the chance
    `(c + theta * base(value)) / (i + theta)`, where `base` gives the chance
    of a value that was not met yet. Decoder: the same counts. It is a code
    as far as the chances that `base` gives sum to one at most."""
    seen, bits = {}, np.empty(len(values))
    for at, value in enumerate(values):
        met = seen.get(value, 0)
        bits[at] = -np.log2((met + theta * base(value)) / (at + theta))
        seen[value] = met + 1
    return bits


def unlzma(packed):
    return lzma.decompress(packed, format=lzma.FORMAT_RAW, filters=_LZMA2)


# What a record says of the fields.


def width(reading):
    """How many bytes one number of a field takes: for a number, and for a
    column of numbers. Nothing for anything else."""
    if not isinstance(reading, dict):
        return None
    name = reading.get("Number") or (reading.get("Column") or {}).get("of")
    digits = "".join(letter for letter in (name or "") if letter.isdigit())
    return int(digits) // 8 if digits else None


def whole(reading):
    """How a field that is one whole number is read: its bytes, their order
    and whether it has a sign. Nothing for anything else."""
    name = reading.get("Number") if isinstance(reading, dict) else None
    if not name or name[0] not in "US":
        return None
    return width(reading), "little" if name.endswith("Le") else "big", name[0] == "S"


def parents(record):
    """For each field of a record, the field that holds it: -1 for one that
    no field holds."""
    above = np.full(len(record.spans), -1, np.int64)
    around = []
    for at, inside in enumerate(record.spans["inside"].tolist()):
        while around and around[-1][0] <= at:
            around.pop()
        if around:
            above[at] = around[-1][1]
        if inside:
            around.append((at + 1 + inside, at))
    return above


def boundaries(record, limit=None, columns=True):
    """Where a field of the file starts or ends, as a mask over the places
    between its bytes, 0 and the end included: the fields that hold no
    other, and each number of a column, unless a column is to count as one
    field. Fields found in what was decoded are not in the file, and do not
    count."""
    size = record.head["len"]
    mask = np.zeros(size + 1, bool)
    leaves = record.leaves()
    leaves = leaves[leaves["end"] <= size]
    mask[leaves["start"]] = True
    mask[leaves["end"]] = True
    for field, what in record.head["fields"].items():
        if columns and isinstance(what["reading"], dict) and "Column" in what["reading"]:
            each = width(what["reading"]) or 1
            for span in leaves[leaves["field"] == int(field)]:
                mask[int(span["start"]) : int(span["end"]) + 1 : each] = True
    return mask if limit is None else mask[: limit + 1]


def covered(record):
    """Which bytes of the file a field names: a field that holds no other,
    or the bytes that a stream was decoded from."""
    size = record.head["len"]
    steps = np.zeros(size + 1, np.int64)
    leaves = record.leaves()
    leaves = leaves[leaves["end"] <= size]
    np.add.at(steps, leaves["start"], 1)
    np.add.at(steps, leaves["end"], -1)
    for told in record.head["streams"]:
        start, end = told["read"]
        if end <= size:
            steps[start] += 1
            steps[end] -= 1
    return np.cumsum(steps)[:size] > 0


def classes(record, data):
    """The bytes of the fields that hold no other, by class: for each number
    of a field in the plan, all its bytes one after the other, in the file
    or in what was decoded. A stream that was decoded is counted by what
    is read in it, not by the bytes it came from."""
    size = record.head["len"]
    whole = np.frombuffer(data, np.uint8)
    leaves = record.leaves()
    out = {}
    inside = leaves[leaves["end"] <= size]
    order = np.argsort(inside["field"], kind="stable")
    inside = inside[order]
    cuts = np.flatnonzero(np.diff(inside["field"])) + 1
    for group in np.split(inside, cuts):
        if len(group) == 0:
            continue
        lengths = (group["end"] - group["start"]).astype(np.int64)
        index = np.repeat(group["start"].astype(np.int64) - np.cumsum(lengths) + lengths, lengths)
        index += np.arange(lengths.sum())
        out[int(group["field"][0])] = whole[index].tobytes()
    decoded = {}
    for span in leaves[leaves["end"] > size]:
        decoded.setdefault(int(span["field"]), []).append(bytes(record.bytes_of(data, span)))
    for field, pieces in decoded.items():
        out[field] = out.get(field, b"") + b"".join(pieces)
    return out


def owner(record, without=()):
    """For each byte of the file, the field of the plan that names it, -1
    for none. A byte that several fields name, as when an instance reads
    again what a field took as bytes, goes to the shortest of them. The
    fields of `without` name nothing."""
    size = record.head["len"]
    out = np.full(size, -1, np.int64)
    leaves = record.leaves()
    leaves = leaves[(leaves["end"] <= size) & (leaves["end"] > leaves["start"])]
    leaves = leaves[~np.isin(leaves["field"], list(without))]
    lengths = (leaves["end"] - leaves["start"]).astype(np.int64)
    leaves, lengths = leaves[np.argsort(-lengths, kind="stable")], np.sort(lengths)[::-1]
    index = np.repeat(leaves["start"].astype(np.int64) - np.cumsum(lengths) + lengths, lengths)
    index += np.arange(lengths.sum())
    out[index] = np.repeat(leaves["field"].astype(np.int64), lengths)  # the last written stays
    return out


def classes_once(record, data):
    """As `classes`, with each byte of the file in one class only: that of
    `owner`. The bytes that no field names are the class -1. What is read
    in a decoded stream is not in the file, and is left out."""
    whole = np.frombuffer(data, np.uint8)
    named = owner(record)
    order = np.argsort(named, kind="stable")
    cuts = np.flatnonzero(np.diff(named[order])) + 1
    return {int(named[group[0]]): whole[group].tobytes() for group in np.split(order, cuts) if len(group)}


def bits_planes(data, each):
    """Numbers of `each` bytes: the first bytes of all, then the second
    bytes, and so on, each run by the code of Krichevsky and Trofimov.
    Decoder: as for that code, one model for each place in a number."""
    data = bytes(data)
    if not each or each < 2 or len(data) % each:
        return float("inf")
    return sum(bits_kt(data[place::each]) for place in range(each))


CODES = ("plain", "kt", "planes", "deflate", "lzma")


def bits_best(data, each=None):
    """The shortest of the codes for these bytes, and which it is. What
    says which code was taken is paid: `log2` of how many there are. A code
    whose stream must be told apart from the next one (deflate, LZMA) also
    pays for its length in bytes."""
    data = bytes(data)
    if not data:
        return 0.0, "none"
    tried = {
        "plain": bits_plain(data),
        "kt": bits_kt(data),
        "planes": bits_planes(data, each),
        "deflate": bits_deflate(data),
        "lzma": bits_lzma(data),
    }
    for name in ("deflate", "lzma"):
        tried[name] += bits_int(tried[name] // 8)
    name = min(tried, key=tried.get)
    return tried[name] + float(np.log2(len(CODES))), name


# The figures: one look for all, a white surface, thin marks, grey rules.

INK, GREY, RULE = "#191919", "#666666", "#e6e6e6"
SERIES = ("#257de0", "#f47230", "#00b894")


def figure(width=7.2, height=3.6):
    """An empty figure in the look of the notebooks, and its axes."""
    import matplotlib.pyplot as plt

    fig, axes = plt.subplots(figsize=(width, height), dpi=110)
    fig.patch.set_facecolor("white")
    axes.set_facecolor("white")
    for side in ("top", "right"):
        axes.spines[side].set_visible(False)
    for side in ("left", "bottom"):
        axes.spines[side].set_color(RULE)
    axes.tick_params(colors=GREY, labelsize=9, length=0)
    axes.grid(True, color=RULE, linewidth=0.8)
    axes.set_axisbelow(True)
    axes.xaxis.label.set_color(GREY)
    axes.yaxis.label.set_color(GREY)
    axes.title.set_color(INK)
    return fig, axes
