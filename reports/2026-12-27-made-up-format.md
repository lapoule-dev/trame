# A made-up format, given to the search as 30 files

2026-12-27. The maintainer asked for a format that does not exist, and for the
search to be run on 30 files of it, to see whether it is found again.

The format is a recipe of a magic potion: a signature of 5 bytes, a version,
three fields of bits, the size of the file, a count and that many ingredients,
steps (a kind, a size, a body) until the kind `ff`, and a CRC-32 of all that
comes before. What the search would find was written down before the first run:
the signature, the version as one of two values, the size, and the steps if
their start were reached; not the checksum, nor the count of ingredients. All
of it came so but for the version, which was not found.

## What came

30 files seen, 6446 bytes; 200 files kept out, 43,580 bytes. Bits saved are
those of the files kept out that are read, against one field of plain bytes.
Evidence is against uniform bytes, on the files seen.

| | What it says | Bits saved | Read | Evidence |
|---|---|---|---|---|
| The true description, the CRC as a plain number | everything but the CRC | 31.6 % | 200 of 200 | 8247 |
| Search on `main` (`1182bd3`), by compression alone | 2 bytes of the signature, then a chain of records that is not there, in the zeros of the size | 4.8 % | 200 of 200 | not counted |
| Search with the evidence (`4b3a02e`, not merged) | the signature, 6 bits always 0, the size of the file; the rest is plain bytes | 5.7 % | 200 of 200 | 2051 |

The bits of the first and the last line are those of the scorer at `4b3a02e`.
By the scorer of `main` the true description saves 22.2 %.

The same format **without its list of ingredients**, made by the same script with
`body = b""` in place of the line that writes the list:

| | What it says | Bits saved | Read | Evidence |
|---|---|---|---|---|
| The true description | everything but the CRC | 33.4 % | 200 of 200 | 6912 |
| Search on `main` | the signature, then the same chain that is not there | 6.9 % | 200 of 200 | not counted |
| Search with the evidence | the signature, the size, and the whole chain of steps: its five kinds, its sizes, its end | 32.7 % | 195 of 200 | 7013 |

## What it says

- **Compression alone takes a false structure.** The high bytes of the size are
  zeros, and are read as a record that ends its chain at once: it saves a few
  bits on every file, and none of it is there. The search with the evidence
  says what these bytes are.
- **One move that is missing hides all that comes after it.** The search cannot
  say "as many elements as this number", so the steps, which it finds alone,
  are out of its reach behind the ingredients. It is no matter of time: with
  5000 tries in place of 300 it stops by itself at 609, at the same place.
- **The scorer does not always put the truth first.** It does on the whole
  format. Without the list, what the search found has 101 bits more than the
  truth on the 30 files seen: a byte that had only been 0, 1 or 97 there is said
  to be one of these three, which is false. The 200 files kept out tell: the
  truth reads them all and determines 48,632 bits of them, the other reads 195
  and determines 47,175.
- It is one format. The calibration on 50 formats is still to run.

## Commands

The search is deterministic, and its budget is 300 candidates but where said.

```sh
mkdir -p OUT/store/invented/potion
python3 make.py OUT                      # needs the package blake3; seed 20261227
cargo build --release -p trame-search -p trame-score
trame-search OUT/seen.tsv 30 OUT/held.tsv OUT/store --budget 300
trame-search OUT/seen.tsv 30 OUT/held.tsv OUT/store --budget 5000 --minutes 1
trame-score truth.ksy OUT/seen.tsv 30 OUT/held.tsv OUT/store
```

`make.py`:

```python
"""Files of a format that does not exist: recipes of magic potions. Big-endian.
make.py OUT  -> OUT/seen.tsv (30), OUT/held.tsv (200), OUT/store/invented/potion/HASH. Seed 20261227."""
import sys, random, struct, zlib, os
from blake3 import blake3
out = sys.argv[1]
r = random.Random(20261227)
SYL = "ba be bi bo bu cra cre dra fi fo ga glo gri ja ka lu mi mo nu or pa pli ra ro sa ska ti tra ul va ve xi za zo".split()
def name(): return "".join(r.choice(SYL) for _ in range(r.randint(1, 6))).encode()
def ingredient():
    n = name()
    return bytes([len(n)]) + n + struct.pack(">HB", r.randint(1, 900), r.choice([1, 2, 3]))
def step():
    k = r.choice([0x10, 0x20, 0x30, 0x40])
    if k == 0x10: b = struct.pack(">HH", r.randint(20, 400), r.randint(1, 3600))      # heat: degrees, seconds
    elif k == 0x20: b = struct.pack(">BB", r.randint(1, 99), r.choice([0, 1]))        # stir: turns, direction
    elif k == 0x30: b = struct.pack(">I", r.randint(1, 10**6))                        # wait
    else: b = b" ".join(name() for _ in range(r.randint(1, 8)))                       # say the formula
    return struct.pack(">BH", k, len(b)) + b
def potion():
    ing = [ingredient() for _ in range(r.randint(2, 12))]
    body = bytes([len(ing)]) + b"".join(ing)
    body += b"".join(step() for _ in range(r.randint(1, 15))) + b"\xff\x00\x00"
    flags = r.randint(0, 5) << 5 | r.randint(0, 1) << 4 | r.randint(0, 15)            # danger, cursed, colour
    head = b"\xf0\x9fPTN" + bytes([r.choice([1, 2]), flags])
    whole = head + struct.pack(">I", len(head) + 4 + len(body) + 4) + body
    return whole + struct.pack(">I", zlib.crc32(whole))
for part, n in (("seen", 30), ("held", 200)):
    rows = ["type\tsource\tcommit\tpath\tlicence\tsize\tblake3"]
    for i in range(n):
        b = potion(); h = blake3(b).hexdigest()
        open(f"{out}/store/invented/potion/{h}", "wb").write(b)
        rows.append(f"invented/potion\tgenerated\t{'0'*40}\t{part}/{i:03}\tMIT\t{len(b)}\t{h}")
    open(f"{out}/{part}.tsv", "w").write("\n".join(rows) + "\n")
```

`truth.ksy`; without the list, less `ingredient_count`, `ingredients` and the
type `ingredient`:

```yaml
meta:
  id: potion
  endian: be
seq:
  - id: magic
    contents: [0xf0, 0x9f, 0x50, 0x54, 0x4e]
  - id: version
    type: u1
    valid:
      any-of: [1, 2]
  - id: danger
    type: b3
  - id: cursed
    type: b1
  - id: colour
    type: b4
  - id: total_size
    type: u4
    valid:
      eq: _io.size
  - id: ingredient_count
    type: u1
  - id: ingredients
    type: ingredient
    repeat: expr
    repeat-expr: ingredient_count
  - id: steps
    type: step
    repeat: until
    repeat-until: _.kind == 0xff
  - id: checksum
    type: u4
types:
  ingredient:
    seq:
      - id: name_size
        type: u1
      - id: name
        size: name_size
      - id: quantity
        type: u2
      - id: unit
        type: u1
        valid:
          any-of: [1, 2, 3]
  step:
    seq:
      - id: kind
        type: u1
        valid:
          any-of: [0x10, 0x20, 0x30, 0x40, 0xff]
      - id: body_size
        type: u2
      - id: body
        size: body_size
        type:
          switch-on: kind
          cases:
            0x10: heat
            0x20: stir
            0x30: wait
  heat:
    seq:
      - id: degrees
        type: u2
      - id: seconds
        type: u2
  stir:
    seq:
      - id: turns
        type: u1
      - id: direction
        type: u1
        valid:
          any-of: [0, 1]
  wait:
    seq:
      - id: seconds
        type: u4
```
