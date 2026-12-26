
## One layer, by each codec, at each level

| what is read | what is asked | what is done |
|---|---|---|
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | written again | same bytes |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | values and rest | same bytes, kept BY PLACE |
| deflate frozen; deflate exact | values alone | refused [1] |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | a.x=8 | refused: a.x: its bytes are made by what cannot be undone |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | a.s=weft | refused: a.s: its bytes are made by what cannot be undone |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | z=1 | as asked |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | written again | no parser [2] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | values and rest | no parser [2] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | values alone | no parser [2] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | a.x=8 | no parser [2] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | a.s=weft | no parser [2] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | z=1 | no parser [2] |
| zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; zstd frozen; zstd exact | values alone | refused [3] |
| lz4-block frozen; lz4-block exact; snappy frozen; snappy exact | values alone | refused [4] |
| base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | values alone | refused [5] |

## Bytes that other programs wrote

| what is read | what is asked | what is done |
|---|---|---|
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact; hex-60.txt frozen; hex-60.txt exact; hex-upper.txt frozen; hex-upper.txt exact; zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-runs.bin exact; zlib-ng-3.bin frozen; zlib-ng-3.bin exact; zlib-ng-8.bin frozen; zlib-ng-8.bin exact; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | written again | same bytes |
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact; hex-60.txt frozen; hex-60.txt exact; hex-upper.txt frozen; hex-upper.txt exact | values and rest | refused [6] |
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact; hex-60.txt frozen; hex-60.txt exact; hex-upper.txt frozen; hex-upper.txt exact; zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-runs.bin exact; zlib-ng-3.bin frozen; zlib-ng-3.bin exact; zlib-ng-8.bin frozen; zlib-ng-8.bin exact; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | a.x=33 | refused: a.x: its bytes are made by what cannot be undone |
| zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-runs.bin exact; zlib-ng-3.bin frozen; zlib-ng-3.bin exact; zlib-ng-8.bin frozen; zlib-ng-8.bin exact; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | values and rest | same bytes, kept BY PLACE |

## What is said outside the layer

| what is read | what is asked | what is done |
|---|---|---|
| zlib, a size and a checksum; zlib, a position after it; zlib, a count under it; base64, a size and a checksum; base64, a position after it; base64, a count under it | written again | same bytes |
| zlib, a size and a checksum | values alone | refused [3] |
| zlib, a size and a checksum; base64, a size and a checksum | a.x=8 | refused: a.x: its bytes are made by what cannot be undone |
| zlib, a size and a checksum; zlib, a position after it; base64, a size and a checksum; base64, a position after it | a.s=weft | refused: a.s: its bytes are made by what cannot be undone |
| zlib, a position after it | values alone | refused [7] |
| zlib, a count under it | values alone | refused [8] |
| zlib, a count under it; base64, a count under it | a.items[1]=7 | refused [9] |
| zlib, a count under it; base64, a count under it | a.items[] gets 4 | refused [9] |
| base64, a size and a checksum | values alone | refused [5] |
| base64, a position after it; base64, a count under it | values alone | refused [10] |

## A codec that a value chooses

| what is read | what is asked | what is done |
|---|---|---|
| pages under none, snappy, gzip and zstd | written again | same bytes |
| pages under none, snappy, gzip and zstd | values and rest | same bytes, kept BY PLACE |
| pages under none, snappy, gzip and zstd | values alone | refused [11] |
| pages under none, snappy, gzip and zstd | pages[0].values.all[1]=9 | refused [12] |
| pages under none, snappy, gzip and zstd | pages[1].values.all[1]=9 | refused [13] |
| pages under none, snappy, gzip and zstd | pages[2].values.all[1]=9 | refused [14] |
| pages under none, snappy, gzip and zstd | pages[3].values.all[1]=9 | refused [15] |
| pages under none, snappy, gzip and zstd | pages[1].values.all[] gets 4 | refused [13] |
| pages under none, snappy, gzip and zstd | pages[0].codec=1 | refused [16] |
| pages under none, snappy, gzip and zstd | pages[1].codec=0 | refused [17] |
| pages under none, snappy, gzip and zstd | pages[1].codec=6 | refused [16] |
| pages under none, snappy, gzip and zstd | pages[1].codec=3 | refused [16] |

## Layers in one another

| what is read | what is asked | what is done |
|---|---|---|
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field; a layer in a structure under a layer, three deep | written again | same bytes |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field; a layer in a structure under a layer, three deep | values and rest | same bytes, kept BY PLACE |
| base64, gzip on one field; hex, zlib, base64url on one field; a layer in a structure under a layer, three deep | values alone | refused [5] |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field | a.x=8 | refused: a.x: its bytes are made by what cannot be undone |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field | a.s=weft | refused: a.s: its bytes are made by what cannot be undone |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field | z=1 | as asked |
| zstd, lz4, snappy, deflate on one field | values alone | refused [3] |
| a layer in a structure under a layer, three deep | a.b.c.x=8 | refused [18] |
| a layer in a structure under a layer, three deep | a.b.c.s=warp and weft | refused [19] |
| a layer in a structure under a layer, three deep | a.b.w=1 | refused: a.b.w: its bytes are made by what cannot be undone |
| a layer in a structure under a layer, three deep | a.y=1 | refused: a.y: its bytes are made by what cannot be undone |

## A process and layers

| what is read | what is asked | what is done |
|---|---|---|
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: xor(key), then hex | written again | refused: a: its bytes are made by what cannot be undone |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | values and rest | same bytes, kept encoded and BY PLACE |
| process: xor(0x5a), then hex | values alone | refused [20] |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | a.x=8 | refused: a: its bytes are made by what cannot be undone |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | a.s=weft | refused: a: its bytes are made by what cannot be undone |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: xor(key), then hex | z=1 | refused: a: its bytes are made by what cannot be undone |
| process: xor(0x5a), then zlib, base64 | values alone | refused [21] |
| process: rol(3), then gzip | values alone | refused [22] |
| process: zlib, then base64 | written again | same bytes |
| process: zlib, then base64 | values alone | refused [23] |
| process: zlib, then base64 | z=1 | as asked |
| process: xor(key), then hex | values alone | refused [24] |
| process: xor(key), then hex | key=3 | refused: a: its bytes are made by what cannot be undone |

## Composites

| what is read | what is asked | what is done |
|---|---|---|
| names; lists; records (a composite that is given types); pairs (a composite given a composite); png (a layer of the model, its settings recorded); json in a file; json in a file, spelled with spaces; json of composites in a file; yaml in a file; lines in a file; json alone | written again | same bytes |
| names; lists; records (a composite that is given types); pairs (a composite given a composite); json in a file; json in a file, spelled with spaces; json of composites in a file; yaml in a file; lines in a file | values and rest | same bytes, nothing kept |
| names; lists; records (a composite that is given types); pairs (a composite given a composite); json in a file; json of composites in a file; yaml in a file; lines in a file | values alone | same values, same bytes |
| names | first.text=abc | as asked, changed too: first.length |
| names | second.text=cdef | as asked, changed too: second.length |
| lists | numbers.items[1]=9 | as asked |
| lists | numbers.items[] gets 5 | as asked, changed too: numbers.count |
| lists | strings.items[0].text=abc | as asked, changed too: strings.items[0].length |
| records (a composite that is given types) | point.value.y=9 | as asked |
| records (a composite that is given types) | bytes.value.items[] gets 99 | as asked, changed too: bytes.length, bytes.value.count |
| pairs (a composite given a composite) | small.second=513 | as asked |
| pairs (a composite given a composite) | great.first.is.long=1 | as asked |
| png (a layer of the model, its settings recorded); json alone | values and rest | same bytes, kept BY PLACE |
| png (a layer of the model, its settings recorded) | values alone | refused [25] |
| png (a layer of the model, its settings recorded) | chunks[1].data.pixels=0000010203040506070900090a0b0c0d0e0f1011 | refused [26] |
| json in a file | body.a[0]=2 | refused: body.a[0]: body is a text, which is given whole |
| json in a file; json in a file, spelled with spaces | body:={"a": [2, 3]} | as asked, changed too: long |
| json in a file, spelled with spaces | values alone | refused [27] |
| json of composites in a file | body.a.b=2 | refused: body.a.b: body is a text, which is given whole |
| json of composites in a file | body:={"a": {"b": [2]}} | as asked, changed too: long |
| yaml in a file | body.a=2 | refused: body.a: body is a text, which is given whole |
| yaml in a file | body:={"a": 2} | as asked |
| lines in a file | body.line=cd | as asked, changed too: long |
| json alone | values alone | same values, other bytes |
| json alone | a[0]=2 | refused: a[0]: the file is a text, which is given whole |

## Joined bytes

| what is read | what is asked | what is done |
|---|---|---|
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | written again | same bytes |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | values and rest | refused: all: what it joins is not written yet |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | values alone | refused: all: what it joins is not written yet |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | all.x=8 | refused: all.x: its bytes are made by what cannot be undone |
| the bytes of three parts, joined | all.s=warp and wefts | refused: all.s: its bytes are made by what cannot be undone |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | all.s=weft | refused: all.s: its bytes are made by what cannot be undone |
| the bytes of three parts, joined | parts[0].data=0961 | as asked, changed too: parts[0].len |

## Words

1. refused: with these values the file would not be what the description says: at byte 1, after n: what follows cannot be decoded: corrupt data, at byte 1 of it
2. no parser: wrong in the description:   t: /seq/1/-layers/0: NoTree
3. refused: with these values the file would not be what the description says: at byte 1, after n: what follows cannot be decoded: not a header of this codec, at byte 0 of it
4. refused: with these values the file would not be what the description says: at byte 1, after n: what follows cannot be decoded: corrupt data, at byte 0 of it
5. refused: with these values the file would not be what the description says: at byte 1, after n: what follows cannot be decoded: a byte that is not a digit, at byte 0 of it
6. refused: _rest: its bytes go with other values, by where they are in the file, kept BY PLACE
7. refused: far: another value says 0x66 where it says 0x02, at 29
8. refused: with these values the file would not be what the description says: at byte 2, after n: what follows cannot be decoded: not a header of this codec, at byte 0 of it
9. refused: a.items: its bytes are made by what cannot be undone
10. refused: with these values the file would not be what the description says: at byte 2, after n: what follows cannot be decoded: a byte that is not a digit, at byte 0 of it
11. refused: with these values the file would not be what the description says: at byte 12, in pages/1, after pages/1/len: what follows cannot be decoded: corrupt data, at byte 0 of it
12. refused: pages[0].values.all: its bytes are made by what cannot be undone
13. refused: pages[1].values.all: its bytes are made by what cannot be undone
14. refused: pages[2].values.all: its bytes are made by what cannot be undone
15. refused: pages[3].values.all: its bytes are made by what cannot be undone
16. refused: with these values the file would not be what the description says
17. refused: with these values the file would be read otherwise, from pages[1].values.all on
18. refused: a.b.c.x: its bytes are made by what cannot be undone
19. refused: a.b.c.s: its bytes are made by what cannot be undone
20. refused: with these values the file would not be what the description says: at byte 1, after n: the end comes too soon: 58 bytes wanted, 30 left
21. refused: with these values the file would not be what the description says: at byte 1, after n: the end comes too soon: 33 bytes wanted, 30 left
22. refused: with these values the file would not be what the description says: at byte 1, after n: the end comes too soon: 38 bytes wanted, 30 left
23. refused: with these values the file would not be what the description says: at byte 1, after n: the end comes too soon: 33 bytes wanted, 27 left
24. refused: with these values the file would not be what the description says: at byte 2, after n: the end comes too soon: 58 bytes wanted, 30 left
25. refused: with these values the file would not be what the description says: at byte 41, in chunks/1/data: what follows cannot be decoded: not a header of this codec, at byte 0 of it
26. refused: chunks[1].data.pixels: its bytes are made by what cannot be undone
27. refused: with these values the file would not be what the description says: at byte 11, in body, after body/map: found what must not be there
