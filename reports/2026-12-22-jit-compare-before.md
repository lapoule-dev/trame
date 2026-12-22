## About a mebibyte

Samples of 20 ms, the fastest of 25.

### JSON, compact

1048678 bytes, 110247 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.61 ms | 622 | ×1.00 |
| trame, reference engine | delimits | 11.69 ms | 86 | ×7.27 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 959.7 µs | 1042 | ×0.60 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 7.84 ms | 128 | ×4.88 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.39 ms | 722 | ×0.86 |

### JSON, indented

1048864 bytes, 89778 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.62 ms | 616 | ×1.00 |
| trame, reference engine | delimits | 10.02 ms | 100 | ×6.17 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 875.4 µs | 1143 | ×0.54 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 6.01 ms | 166 | ×3.71 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.16 ms | 862 | ×0.72 |

### Base64, one line

1048576 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 324.7 µs | 3080 | ×1.00 |
| trame, reference engine | delimits | 5.88 ms | 170 | ×18.1 |
| base64-simd, `check` | validates, trailing bits included | 20.5 µs | 48774 | ×0.063 |
| base64-simd, `decode` | decodes | 97.9 µs | 10209 | ×0.30 |
| base64, `decode_slice` | decodes | 325.6 µs | 3072 | ×1.00 |

### YAML, block style

1048670 bytes, 92559 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 3.08 ms | 324 | ×1.00 |
| trame, reference engine | delimits | 23.33 ms | 43 | ×7.57 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 19.41 ms | 52 | ×6.29 |

### Lines of ASCII

1048601 bytes, 17097 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 543.8 µs | 1839 | ×1.00 |
| trame, reference engine | delimits | 1.29 ms | 778 | ×2.36 |
| std, `is_ascii` | a weaker test: control bytes pass; no lines | 11.8 µs | 84976 | ×0.022 |
| std, `str::from_utf8` | another test: UTF-8; no lines | 22.9 µs | 43666 | ×0.042 |
| memchr, count of `\n` | finds the lines, tests nothing | 26.0 µs | 38415 | ×0.048 |
| `is_ascii` and memchr | both of the above | 37.7 µs | 26555 | ×0.069 |

### JPEG, 1024 × 1024, restart markers

1046608 bytes, 43 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 311.0 µs | 3209 | ×1.00 |
| trame, reference engine | delimits | 650.1 µs | 1535 | ×2.09 |
| by hand, with memchr | the same segments and the same scan; records nothing | 18.9 µs | 52748 | ×0.061 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 362 ns | — | ×0.001 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 26.0 µs | 38393 | ×0.084 |

### PNG, 1024 × 1024

1727099 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 29 ns | — | ×1.00 |
| trame, reference engine | delimits | 400 ns | — | ×13.6 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 27.1 µs | 60852 | ×919 |
| png, `read_info` | reads the chunks before the image data | 341 ns | — | ×11.6 |
| png, `next_frame` | decodes the image | 9.16 ms | 180 | ×310902 |

### WAV

1048620 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 23 ns | — | ×1.00 |
| trame, reference engine | delimits | 375 ns | — | ×16.2 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 141 ns | — | ×6.09 |

## Small files

The samples of `trame-core/tests/data`: what one call costs.

### sample.json

506 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 701 ns | 689 | ×1.00 |
| trame, reference engine | delimits | 5.6 µs | 86 | ×7.98 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 411 ns | 1173 | ×0.59 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.9 µs | 257 | ×2.68 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 653 ns | 739 | ×0.93 |

### compact.json

292 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 435 ns | 640 | ×1.00 |
| trame, reference engine | delimits | 5.4 µs | 51 | ×12.5 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 338 ns | 823 | ×0.78 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.8 µs | 156 | ×4.10 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 621 ns | 448 | ×1.43 |

### tiny.png.b64, on one line

228 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 94 ns | 2320 | ×1.00 |
| trame, reference engine | delimits | 1.6 µs | 135 | ×17.2 |
| base64-simd, `check` | validates, trailing bits included | 12 ns | 18819 | ×0.12 |
| base64-simd, `decode` | decodes | 26 ns | 8499 | ×0.27 |
| base64, `decode_slice` | decodes | 75 ns | 2896 | ×0.80 |

### sample.yaml

338 bytes, 63 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.0 µs | 307 | ×1.00 |
| trame, reference engine | delimits | 16.6 µs | 19 | ×15.8 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 11.5 µs | 28 | ×10.9 |

### tiny.jpg

1648 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 568 ns | 2768 | ×1.00 |
| trame, reference engine | delimits | 2.1 µs | 766 | ×3.62 |
| by hand, with memchr | the same segments and the same scan; records nothing | 78 ns | 20125 | ×0.14 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 389 ns | 4036 | ×0.69 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 45 ns | 35122 | ×0.079 |

### tiny.png

85 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 30 ns | 2738 | ×1.00 |
| trame, reference engine | delimits | 398 ns | 204 | ×13.4 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 90 ns | 901 | ×3.04 |
| png, `read_info` | reads the chunks before the image data | 320 ns | 253 | ×10.8 |
| png, `next_frame` | decodes the image | 725 ns | 112 | ×24.5 |

### tiny.wav

60 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 23 ns | 2477 | ×1.00 |
| trame, reference engine | delimits | 375 ns | 153 | ×16.2 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 141 ns | 405 | ×6.12 |

## From a plan to code

| Plan | Rules | Text of the IR | Plan to text | Plan to code | Text to code |
|---|---:|---:|---:|---:|---:|
| PNG | 2 | 7272 bytes | 71.3 µs | 559.7 µs | 705.8 µs |
| RIFF | 2 | 7687 bytes | 75.4 µs | 618.1 µs | 768.0 µs |
| JPEG | 2 | 13747 bytes | 130.8 µs | 1.04 ms | 1.28 ms |
| base64 | 1 | 10077 bytes | 93.5 µs | 707.2 µs | 874.1 µs |
| JSON | 5 | 43522 bytes | 419.3 µs | 3.23 ms | 3.84 ms |
| YAML | 6 | 119951 bytes | 1.13 ms | 8.28 ms | 9.77 ms |
| ASCII lines | 1 | 4220 bytes | 40.6 µs | 324.1 µs | 411.4 µs |
