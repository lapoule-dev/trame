## About a mebibyte

Samples of 20 ms, the fastest of 25.

### JSON, compact

1048678 bytes, 110247 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.63 ms | 614 | ×1.00 |
| trame, reference engine | delimits | 11.80 ms | 85 | ×7.25 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 973.8 µs | 1027 | ×0.60 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 7.80 ms | 128 | ×4.79 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.45 ms | 692 | ×0.89 |

### JSON, indented

1048864 bytes, 89778 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.64 ms | 609 | ×1.00 |
| trame, reference engine | delimits | 10.11 ms | 99 | ×6.16 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 896.6 µs | 1116 | ×0.55 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 5.70 ms | 175 | ×3.48 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.14 ms | 874 | ×0.70 |

### Base64, one line

1048576 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 323.2 µs | 3094 | ×1.00 |
| trame, reference engine | delimits | 6.16 ms | 162 | ×19.0 |
| base64-simd, `check` | validates, trailing bits included | 20.4 µs | 49065 | ×0.063 |
| base64-simd, `decode` | decodes | 101.4 µs | 9861 | ×0.31 |
| base64, `decode_slice` | decodes | 338.1 µs | 2958 | ×1.05 |

### YAML, block style

1048670 bytes, 92559 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 3.13 ms | 319 | ×1.00 |
| trame, reference engine | delimits | 24.14 ms | 41 | ×7.71 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 19.59 ms | 51 | ×6.26 |

### Lines of ASCII

1048601 bytes, 17097 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 646.5 µs | 1547 | ×1.00 |
| trame, reference engine | delimits | 1.29 ms | 774 | ×2.00 |
| std, `is_ascii` | a weaker test: control bytes pass; no lines | 11.8 µs | 84864 | ×0.018 |
| std, `str::from_utf8` | another test: UTF-8; no lines | 30.7 µs | 32557 | ×0.048 |
| memchr, count of `\n` | finds the lines, tests nothing | 26.0 µs | 38417 | ×0.040 |
| `is_ascii` and memchr | both of the above | 37.8 µs | 26464 | ×0.058 |

### JPEG, 1024 × 1024, restart markers

1046608 bytes, 43 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 312.4 µs | 3195 | ×1.00 |
| trame, reference engine | delimits | 654.4 µs | 1525 | ×2.10 |
| by hand, with memchr | the same segments and the same scan; records nothing | 20.3 µs | 49259 | ×0.065 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 354 ns | — | ×0.001 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 26.0 µs | 38374 | ×0.083 |

### PNG, 1024 × 1024

1727099 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 29 ns | — | ×1.00 |
| trame, reference engine | delimits | 404 ns | — | ×13.9 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 25.4 µs | 64838 | ×877 |
| png, `read_info` | reads the chunks before the image data | 342 ns | — | ×11.8 |
| png, `next_frame` | decodes the image | 9.29 ms | 177 | ×320641 |

### WAV

1048620 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 27 ns | — | ×1.00 |
| trame, reference engine | delimits | 548 ns | — | ×20.4 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 150 ns | — | ×5.57 |

## Small files

The samples of `trame-core/tests/data`: what one call costs.

### sample.json

506 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 822 ns | 587 | ×1.00 |
| trame, reference engine | delimits | 5.6 µs | 86 | ×6.82 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 475 ns | 1015 | ×0.58 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.9 µs | 258 | ×2.28 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 642 ns | 752 | ×0.78 |

### compact.json

292 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 432 ns | 645 | ×1.00 |
| trame, reference engine | delimits | 7.1 µs | 39 | ×16.5 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 334 ns | 833 | ×0.77 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.8 µs | 155 | ×4.16 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 650 ns | 428 | ×1.50 |

### tiny.png.b64, on one line

228 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 93 ns | 2349 | ×1.00 |
| trame, reference engine | delimits | 1.7 µs | 130 | ×18.1 |
| base64-simd, `check` | validates, trailing bits included | 10 ns | 20923 | ×0.11 |
| base64-simd, `decode` | decodes | 25 ns | 8551 | ×0.27 |
| base64, `decode_slice` | decodes | 75 ns | 2900 | ×0.81 |

### sample.yaml

338 bytes, 63 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.1 µs | 305 | ×1.00 |
| trame, reference engine | delimits | 17.2 µs | 19 | ×16.3 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 11.6 µs | 28 | ×11.0 |

### tiny.jpg

1648 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 565 ns | 2784 | ×1.00 |
| trame, reference engine | delimits | 2.4 µs | 643 | ×4.33 |
| by hand, with memchr | the same segments and the same scan; records nothing | 76 ns | 20805 | ×0.13 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 378 ns | 4159 | ×0.67 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 43 ns | 36891 | ×0.075 |

### tiny.png

85 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 29 ns | 2764 | ×1.00 |
| trame, reference engine | delimits | 403 ns | 201 | ×13.7 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 88 ns | 920 | ×3.00 |
| png, `read_info` | reads the chunks before the image data | 589 ns | 138 | ×20.1 |
| png, `next_frame` | decodes the image | 1.4 µs | 59 | ×46.7 |

### tiny.wav

60 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 34 ns | 1692 | ×1.00 |
| trame, reference engine | delimits | 649 ns | 88 | ×19.2 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 165 ns | 348 | ×4.86 |

## From a plan to code

| Plan | Rules | Text of the IR | Plan to text | Plan to code | Text to code |
|---|---:|---:|---:|---:|---:|
| PNG | 2 | 7272 bytes | 115.1 µs | 904.2 µs | 1.14 ms |
| RIFF | 2 | 7687 bytes | 118.1 µs | 701.0 µs | 917.3 µs |
| JPEG | 2 | 13747 bytes | 131.1 µs | 1.02 ms | 1.27 ms |
| base64 | 1 | 10077 bytes | 94.0 µs | 693.4 µs | 970.3 µs |
| JSON | 5 | 43522 bytes | 415.0 µs | 3.21 ms | 3.89 ms |
| YAML | 6 | 119951 bytes | 1.13 ms | 8.29 ms | 9.64 ms |
| ASCII lines | 1 | 4220 bytes | 40.6 µs | 311.3 µs | 402.1 µs |
