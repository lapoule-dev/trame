
## One layer, by each codec, at each level

| what is read | what is asked | what is done |
|---|---|---|
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | written again | same bytes |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | values and rest | same bytes, nothing kept |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | values alone | same values, same bytes |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | a.x=8 | as asked |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | a.s=weft | as asked, changed too: n |
| deflate frozen; deflate exact; zlib frozen; zlib exact; gzip frozen; gzip exact; lz4 frozen; lz4 exact; lz4-block frozen; lz4-block exact; zstd frozen; zstd exact; snappy frozen; snappy exact; base64 frozen; base64 exact; base64url frozen; base64url exact; hex frozen; hex exact | z=1 | as asked |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | written again | no parser [1] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | values and rest | no parser [1] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | values alone | no parser [1] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | a.x=8 | no parser [1] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | a.s=weft | no parser [1] |
| deflate tree; zlib tree; gzip tree; lz4 tree; lz4-block tree; zstd tree; snappy tree; base64 tree; base64url tree; hex tree | z=1 | no parser [1] |

## Bytes that other programs wrote

| what is read | what is asked | what is done |
|---|---|---|
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact; hex-60.txt frozen; hex-60.txt exact; hex-upper.txt frozen; hex-upper.txt exact; zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-runs.bin exact; zlib-ng-3.bin frozen; zlib-ng-3.bin exact; zlib-ng-8.bin frozen; zlib-ng-8.bin exact; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | written again | same bytes |
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; hex-60.txt frozen; hex-60.txt exact; hex-upper.txt frozen; hex-upper.txt exact; zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-runs.bin exact; zlib-ng-3.bin frozen; zlib-ng-3.bin exact; zlib-ng-8.bin frozen; zlib-ng-8.bin exact; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | values and rest | same bytes, kept encoded |
| base64-76.txt frozen; base64-76.txt exact; base64-crlf.txt frozen; base64-crlf.txt exact; hex-60.txt frozen; hex-upper.txt frozen; zlib-9.bin frozen; zlib-9.bin exact; zlib-runs.bin frozen; zlib-ng-3.bin frozen; zlib-ng-8.bin frozen; deflate.bin frozen; deflate.bin exact; gzip-name.bin frozen; gzip-name.bin exact; gzip-stdin.bin frozen; gzip-stdin.bin exact; lz4-linked.bin frozen; lz4-linked.bin exact; lz4-size.bin frozen; lz4-size.bin exact; lz4-high.bin frozen; lz4-high.bin exact; zstd-3.bin frozen; zstd-3.bin exact; zstd-19.bin frozen; zstd-19.bin exact | a.x=33 | as asked [2] |
| base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact | values and rest | same bytes, nothing kept |
| base64url.txt frozen; base64url.txt exact; hex.txt frozen; hex.txt exact; hex-60.txt exact; hex-upper.txt exact; zlib-runs.bin exact; zlib-ng-3.bin exact; zlib-ng-8.bin exact | a.x=33 | as asked |

## What is said outside the layer

| what is read | what is asked | what is done |
|---|---|---|
| zlib, a size and a checksum; zlib, a position after it; zlib, a count under it; base64, a size and a checksum; base64, a position after it; base64, a count under it | written again | same bytes |
| zlib, a size and a checksum; zlib, a position after it; zlib, a count under it; base64, a size and a checksum; base64, a position after it; base64, a count under it | values alone | same values, same bytes |
| zlib, a size and a checksum; base64, a size and a checksum | a.x=8 | as asked, changed too: crc |
| zlib, a size and a checksum; base64, a size and a checksum | a.s=weft | as asked, changed too: n, crc |
| zlib, a position after it; base64, a position after it | a.s=weft | as asked, changed too: at, n |
| zlib, a count under it; base64, a count under it | a.items[1]=7 | as asked |
| zlib, a count under it; base64, a count under it | a.items[] gets 4 | as asked, changed too: k, n |

## A codec that a value chooses

| what is read | what is asked | what is done |
|---|---|---|
| pages under none, snappy, gzip and zstd; a codec named by an enum: none; a codec named by an enum: zlib; a codec named by an enum: any other; a codec that is chosen, with a setting | written again | same bytes |
| pages under none, snappy, gzip and zstd; a codec named by an enum: none; a codec named by an enum: zlib; a codec named by an enum: any other | values and rest | same bytes, nothing kept |
| pages under none, snappy, gzip and zstd; a codec named by an enum: none; a codec named by an enum: zlib; a codec named by an enum: any other | values alone | same values, same bytes |
| pages under none, snappy, gzip and zstd | pages[0].values.all[1]=9 | as asked |
| pages under none, snappy, gzip and zstd | pages[1].values.all[1]=9 | as asked |
| pages under none, snappy, gzip and zstd | pages[2].values.all[1]=9 | as asked |
| pages under none, snappy, gzip and zstd | pages[3].values.all[1]=9 | as asked |
| pages under none, snappy, gzip and zstd | pages[1].values.all[] gets 4 | as asked, changed too: pages[1].len |
| pages under none, snappy, gzip and zstd | pages[0].codec=1 | as asked, changed too: pages[0].len |
| pages under none, snappy, gzip and zstd | pages[1].codec=0 | as asked, changed too: pages[1].len |
| pages under none, snappy, gzip and zstd | pages[1].codec=6 | as asked, changed too: pages[1].len |
| pages under none, snappy, gzip and zstd | pages[1].codec=3 | refused [3] |
| a codec named by an enum: none; a codec named by an enum: zlib; a codec named by an enum: any other | a.all[1]=9 | as asked |
| a codec named by an enum: none | codec=0 | as asked |
| a codec named by an enum: none; a codec named by an enum: any other | codec=1 | as asked, changed too: n |
| a codec named by an enum: none; a codec named by an enum: zlib | codec=7 | as asked, changed too: n |
| a codec named by an enum: zlib; a codec named by an enum: any other; a codec that is chosen, with a setting | codec=0 | as asked, changed too: n |
| a codec named by an enum: zlib; a codec that is chosen, with a setting | codec=1 | as asked |
| a codec named by an enum: any other | codec=7 | as asked |
| a codec that is chosen, with a setting | values and rest | same bytes, kept encoded |
| a codec that is chosen, with a setting | values alone | same values, other bytes |
| a codec that is chosen, with a setting | a.all[1]=9 | as asked [2] |
| a codec that is chosen, with a setting | codec=2 | as asked, changed too: n |

## Layers in one another

| what is read | what is asked | what is done |
|---|---|---|
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field; a layer in a structure under a layer, three deep; a field under a layer, there several times | written again | same bytes |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field; a layer in a structure under a layer, three deep; a field under a layer, there several times | values and rest | same bytes, nothing kept |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field; a layer in a structure under a layer, three deep; a field under a layer, there several times | values alone | same values, same bytes |
| base64, gzip on one field; zstd, lz4, snappy, deflate on one field | a.x=8 | as asked |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field | a.s=weft | as asked, changed too: n |
| base64, gzip on one field; hex, zlib, base64url on one field; zstd, lz4, snappy, deflate on one field | z=1 | as asked |
| hex, zlib, base64url on one field | a.x=8 | as asked, changed too: n |
| a layer in a structure under a layer, three deep | a.b.c.x=8 | as asked |
| a layer in a structure under a layer, three deep | a.b.c.s=warp and weft | as asked, changed too: n, a.m, a.b.l |
| a layer in a structure under a layer, three deep | a.b.w=1 | as asked |
| a layer in a structure under a layer, three deep | a.y=1 | as asked |
| a field under a layer, there several times | a[1].w=9 | as asked |
| a field under a layer, there several times | b[0]=hi | as asked |

## A process and layers

| what is read | what is asked | what is done |
|---|---|---|
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | written again | same bytes |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | values and rest | same bytes, nothing kept |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | values alone | same values, same bytes |
| process: xor(0x5a), then hex; process: rol(3), then gzip; process: xor(key), then hex | a.x=8 | as asked |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | a.s=weft | as asked, changed too: n |
| process: xor(0x5a), then hex; process: xor(0x5a), then zlib, base64; process: rol(3), then gzip; process: zlib, then base64; process: xor(key), then hex | z=1 | as asked |
| process: xor(0x5a), then zlib, base64; process: zlib, then base64 | a.x=8 | as asked, changed too: n |
| process: xor(key), then hex | key=3 | as asked |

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
| png (a layer of the model, its settings recorded) | values and rest | same bytes, kept encoded |
| png (a layer of the model, its settings recorded) | values alone | refused [4] |
| png (a layer of the model, its settings recorded) | chunks[1].data.pixels=0000010203040506070900090a0b0c0d0e0f1011 | as asked, changed too: chunks[1].crc |
| json in a file | body.a[0]=2 | refused: body.a[0]: body is a text, which is given whole |
| json in a file; json in a file, spelled with spaces | body:={"a": [2, 3]} | as asked, changed too: long |
| json in a file, spelled with spaces | values alone | refused [5] |
| json of composites in a file | body.a.b=2 | refused: body.a.b: body is a text, which is given whole |
| json of composites in a file | body:={"a": {"b": [2]}} | as asked, changed too: long |
| yaml in a file | body.a=2 | refused: body.a: body is a text, which is given whole |
| yaml in a file | body:={"a": 2} | as asked |
| lines in a file | body.line=cd | as asked, changed too: long |
| json alone | values and rest | same bytes, kept BY PLACE |
| json alone | values alone | same values, other bytes |
| json alone | a[0]=2 | refused: a[0]: the file is a text, which is given whole |

## Joined bytes

| what is read | what is asked | what is done |
|---|---|---|
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | written again | same bytes |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | values and rest | refused: all: what it joins is not written yet |
| the bytes of three parts, joined; the bytes of three parts, joined, under zlib | values alone | refused: all: what it joins is not written yet |
| the bytes of three parts, joined | all.x=8 | refused: all.x: its bytes are made by what cannot be undone |
| the bytes of three parts, joined | all.s=warp and wefts | refused: all.s: its bytes are made by what cannot be undone |
| the bytes of three parts, joined | all.s=weft | refused: all.s: its bytes are made by what cannot be undone |
| the bytes of three parts, joined | parts[0].data=0961 | as asked, changed too: parts[0].len |
| the bytes of three parts, joined, under zlib | all.x=8 | refused: all: its bytes are made by what cannot be undone |
| the bytes of three parts, joined, under zlib | all.s=weft | refused: all: its bytes are made by what cannot be undone |

## Words

1. no parser: wrong in the description:   t: /seq/1/-layers/0: NoTree
2. as asked, not encoded as it was: a, layer 1: no setting that is known gives the bytes that the file had
3. refused: pages[1].values: the value that chooses the codec of its layer is no case of it
4. refused: chunks[1].crc: 4238922739 is given, and 3797034273 follows from the rest
5. refused: with these values the file would not be what the description says: at byte 11, in body, after body/map: found what must not be there
