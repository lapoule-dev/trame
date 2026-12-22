# Tiers: when compiling a plan pays

Samples of 20 ms, the fastest of 25.

## The reference engine

| Plan and file | Bytes | Operations | Bytes in runs | Time | Expected | Expected / time |
|---|---:|---:|---:|---:|---:|---:|
| PNG, `tiny.png` | 85 | 43 | 0 | 355 ns | 408 ns | 1.15 |
| RIFF, `tiny.wav` | 60 | 35 | 0 | 344 ns | 360 ns | 1.05 |
| JPEG, `tiny.jpg` | 1648 | 184 | 1283 | 2.0 µs | 2.1 µs | 1.05 |
| Base64, `tiny.png.b64` | 231 | 347 | 0 | 1.9 µs | 2.2 µs | 1.20 |
| JSON, `sample.json` | 506 | 859 | 407 | 5.6 µs | 5.6 µs | 1.00 |
| YAML, `sample.yaml` | 338 | 2684 | 314 | 16.9 µs | 16.5 µs | 0.97 |
| Lines of ASCII, `LICENSE` | 1068 | 139 | 1047 | 1.5 µs | 1.7 µs | 1.09 |

## Compiling

| Plan | Units | Their size | Time | Expected | Expected / time |
|---|---:|---:|---:|---:|---:|
| PNG | 2 | 246 | 620.2 µs | 569.0 µs | 0.92 |
| RIFF | 2 | 300 | 656.3 µs | 650.0 µs | 0.99 |
| JPEG | 2 | 614 | 1.21 ms | 1.12 ms | 0.93 |
| Base64 | 1 | 533 | 704.9 µs | 899.5 µs | 1.28 |
| JSON | 5 | 2462 | 3.73 ms | 4.19 ms | 1.12 |
| YAML | 5 | 5586 | 9.79 ms | 8.88 ms | 0.91 |
| Lines of ASCII | 1 | 213 | 556.5 µs | 419.5 µs | 0.75 |

## The first files of a plan

Time for all the files, compiling included, the plan being new.

| Plan and file | Files | Reference engine | Compiled first | Tiers | Compiled at file | Tiers, files announced | Compiled at file |
|---|---:|---:|---:|---:|---:|---:|---:|
| PNG, `tiny.png` | 1 | 391 ns | 635.5 µs | 1.9 µs | never | 1.9 µs | never |
| PNG, `tiny.png` | 10 | 3.9 µs | 646.7 µs | 6.0 µs | never | 6.0 µs | never |
| PNG, `tiny.png` | 100 | 39.1 µs | 646.7 µs | 44.8 µs | never | 44.9 µs | never |
| PNG, `tiny.png` | 1000 | 390.0 µs | 669.7 µs | 433.6 µs | never | 429.4 µs | never |
| PNG, `tiny.png` | 10000 | 3.88 ms | 937.4 µs | 1.50 ms | 1395 | 941.1 µs | 2 |
| JSON, `sample.json` | 1 | 5.7 µs | 3.89 ms | 13.8 µs | never | 13.8 µs | never |
| JSON, `sample.json` | 10 | 56.8 µs | 3.94 ms | 65.9 µs | never | 66.3 µs | never |
| JSON, `sample.json` | 100 | 564.4 µs | 4.01 ms | 582.3 µs | never | 579.8 µs | never |
| JSON, `sample.json` | 1000 | 5.62 ms | 4.72 ms | 8.45 ms | 753 | 4.65 ms | 2 |
| JSON, `sample.json` | 10000 | 56.40 ms | 11.58 ms | 15.38 ms | 753 | 11.58 ms | 2 |
