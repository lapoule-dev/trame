## About a mebibyte

Samples of 20 ms, the fastest of 25.

### JSON, compact

1048678 bytes, 110247 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.33 ms | 750 | ×1.00 |
| trame, reference engine | delimits | 12.03 ms | 83 | ×9.02 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 968.7 µs | 1032 | ×0.73 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 7.80 ms | 128 | ×5.85 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.43 ms | 697 | ×1.08 |

### JSON, indented

1048864 bytes, 89778 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.38 ms | 723 | ×1.00 |
| trame, reference engine | delimits | 10.07 ms | 99 | ×7.27 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 917.8 µs | 1090 | ×0.66 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 6.31 ms | 159 | ×4.56 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.17 ms | 858 | ×0.84 |

### Base64, one line

1048576 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 323.6 µs | 3090 | ×1.00 |
| trame, reference engine | delimits | 5.87 ms | 170 | ×18.1 |
| base64-simd, `check` | validates, trailing bits included | 20.4 µs | 48910 | ×0.063 |
| base64-simd, `decode` | decodes | 98.5 µs | 10153 | ×0.30 |
| base64, `decode_slice` | decodes | 326.0 µs | 3067 | ×1.01 |

### YAML, block style

1048670 bytes, 92559 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 2.27 ms | 441 | ×1.00 |
| trame, reference engine | delimits | 23.67 ms | 42 | ×10.4 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 18.92 ms | 53 | ×8.35 |

### Lines of ASCII

1048601 bytes, 17097 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 273.6 µs | 3656 | ×1.00 |
| trame, reference engine | delimits | 1.26 ms | 793 | ×4.61 |
| std, `is_ascii` | a weaker test: control bytes pass; no lines | 11.7 µs | 85146 | ×0.043 |
| std, `str::from_utf8` | another test: UTF-8; no lines | 23.0 µs | 43460 | ×0.084 |
| memchr, count of `\n` | finds the lines, tests nothing | 25.5 µs | 39257 | ×0.093 |
| `is_ascii` and memchr | both of the above | 37.1 µs | 26951 | ×0.14 |

### JPEG, 1024 × 1024, restart markers

1046608 bytes, 43 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 56.5 µs | 17670 | ×1.00 |
| trame, reference engine | delimits | 651.7 µs | 1532 | ×11.5 |
| by hand, with memchr | the same segments and the same scan; records nothing | 19.7 µs | 50677 | ×0.35 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 340 ns | — | ×0.006 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 25.5 µs | 39211 | ×0.45 |

### PNG, 1024 × 1024

1727099 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 30 ns | — | ×1.00 |
| trame, reference engine | delimits | 401 ns | — | ×13.3 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 27.1 µs | 60809 | ×896 |
| png, `read_info` | reads the chunks before the image data | 320 ns | — | ×10.6 |
| png, `next_frame` | decodes the image | 9.19 ms | 179 | ×303767 |

### WAV

1048620 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 24 ns | — | ×1.00 |
| trame, reference engine | delimits | 371 ns | — | ×15.7 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 133 ns | — | ×5.63 |

## Small files

The samples of `trame-core/tests/data`: what one call costs.

### sample.json

506 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 671 ns | 719 | ×1.00 |
| trame, reference engine | delimits | 5.6 µs | 86 | ×8.40 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 463 ns | 1043 | ×0.69 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.8 µs | 261 | ×2.75 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 643 ns | 750 | ×0.96 |

### compact.json

292 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 395 ns | 705 | ×1.00 |
| trame, reference engine | delimits | 5.5 µs | 51 | ×13.8 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 345 ns | 808 | ×0.87 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.8 µs | 159 | ×4.43 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 623 ns | 447 | ×1.58 |

### tiny.png.b64, on one line

228 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 94 ns | 2322 | ×1.00 |
| trame, reference engine | delimits | 1.6 µs | 134 | ×17.3 |
| base64-simd, `check` | validates, trailing bits included | 12 ns | 18613 | ×0.12 |
| base64-simd, `decode` | decodes | 26 ns | 8219 | ×0.28 |
| base64, `decode_slice` | decodes | 75 ns | 2887 | ×0.80 |

### sample.yaml

338 bytes, 63 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 989 ns | 326 | ×1.00 |
| trame, reference engine | delimits | 16.6 µs | 19 | ×16.7 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 11.3 µs | 29 | ×11.4 |

### tiny.jpg

1648 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 182 ns | 8633 | ×1.00 |
| trame, reference engine | delimits | 2.1 µs | 759 | ×11.4 |
| by hand, with memchr | the same segments and the same scan; records nothing | 78 ns | 20240 | ×0.43 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 383 ns | 4103 | ×2.10 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 45 ns | 35224 | ×0.25 |

### tiny.png

85 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 30 ns | 2735 | ×1.00 |
| trame, reference engine | delimits | 400 ns | 203 | ×13.5 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 89 ns | 908 | ×3.01 |
| png, `read_info` | reads the chunks before the image data | 328 ns | 247 | ×11.1 |
| png, `next_frame` | decodes the image | 728 ns | 111 | ×24.6 |

### tiny.wav

60 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 23 ns | 2452 | ×1.00 |
| trame, reference engine | delimits | 367 ns | 156 | ×15.7 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 132 ns | 433 | ×5.66 |

## From a plan to code

| Plan | Rules | Text of the IR | Plan to text | Plan to code | Text to code |
|---|---:|---:|---:|---:|---:|
| PNG | 2 | 7272 bytes | 71.1 µs | 572.6 µs | 711.9 µs |
| RIFF | 2 | 7687 bytes | 75.4 µs | 627.7 µs | 771.4 µs |
| JPEG | 2 | 14838 bytes | 142.4 µs | 1.17 ms | 1.40 ms |
| base64 | 1 | 10077 bytes | 94.1 µs | 703.0 µs | 876.5 µs |
| JSON | 5 | 47147 bytes | 465.6 µs | 3.43 ms | 4.15 ms |
| YAML | 6 | 159377 bytes | 1.53 ms | 10.81 ms | 12.87 ms |
| ASCII lines | 1 | 6820 bytes | 67.4 µs | 551.6 µs | 678.9 µs |
