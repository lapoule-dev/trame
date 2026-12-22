## About a mebibyte

Samples of 20 ms, the fastest of 25.

### JSON, compact

1048678 bytes, 110247 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.32 ms | 759 | ×1.00 |
| trame, reference engine | delimits | 11.95 ms | 84 | ×9.07 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 984.6 µs | 1016 | ×0.75 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 7.00 ms | 143 | ×5.31 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.40 ms | 713 | ×1.06 |

### JSON, indented

1048864 bytes, 89778 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.31 ms | 761 | ×1.00 |
| trame, reference engine | delimits | 9.90 ms | 101 | ×7.53 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 929.9 µs | 1076 | ×0.71 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 5.69 ms | 176 | ×4.33 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 1.15 ms | 874 | ×0.87 |

### Base64, one line

1048576 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 325.0 µs | 3077 | ×1.00 |
| trame, reference engine | delimits | 5.86 ms | 171 | ×18.0 |
| base64-simd, `check` | validates, trailing bits included | 20.5 µs | 48863 | ×0.063 |
| base64-simd, `decode` | decodes | 93.8 µs | 10661 | ×0.29 |
| base64, `decode_slice` | decodes | 323.9 µs | 3087 | ×1.00 |

### YAML, block style

1048670 bytes, 92559 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 2.50 ms | 400 | ×1.00 |
| trame, reference engine | delimits | 23.61 ms | 42 | ×9.44 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 19.08 ms | 52 | ×7.63 |

### Lines of ASCII

1048601 bytes, 17097 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 266.1 µs | 3758 | ×1.00 |
| trame, reference engine | delimits | 1.23 ms | 814 | ×4.62 |
| std, `is_ascii` | a weaker test: control bytes pass; no lines | 11.9 µs | 84097 | ×0.045 |
| std, `str::from_utf8` | another test: UTF-8; no lines | 23.2 µs | 43187 | ×0.087 |
| memchr, count of `\n` | finds the lines, tests nothing | 26.2 µs | 38194 | ×0.098 |
| `is_ascii` and memchr | both of the above | 38.0 µs | 26315 | ×0.14 |

### JPEG, 1024 × 1024, restart markers

1046608 bytes, 43 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 58.5 µs | 17064 | ×1.00 |
| trame, reference engine | delimits | 601.5 µs | 1659 | ×10.3 |
| by hand, with memchr | the same segments and the same scan; records nothing | 18.9 µs | 52718 | ×0.32 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 359 ns | — | ×0.006 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 26.0 µs | 38321 | ×0.45 |

### PNG, 1024 × 1024

1727099 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 31 ns | — | ×1.00 |
| trame, reference engine | delimits | 408 ns | — | ×13.1 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 26.7 µs | 61780 | ×858 |
| png, `read_info` | reads the chunks before the image data | 353 ns | — | ×11.4 |
| png, `next_frame` | decodes the image | 8.91 ms | 185 | ×286686 |

### WAV

1048620 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 25 ns | — | ×1.00 |
| trame, reference engine | delimits | 394 ns | — | ×16.0 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 134 ns | — | ×5.46 |

## Small files

The samples of `trame-core/tests/data`: what one call costs.

### sample.json

506 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 739 ns | 653 | ×1.00 |
| trame, reference engine | delimits | 5.5 µs | 87 | ×7.46 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 446 ns | 1081 | ×0.60 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.7 µs | 283 | ×2.31 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 650 ns | 742 | ×0.88 |

### compact.json

292 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 423 ns | 659 | ×1.00 |
| trame, reference engine | delimits | 5.5 µs | 51 | ×12.9 |
| serde_json, `IgnoredAny` | validates, UTF-8 included; builds nothing | 341 ns | 818 | ×0.81 |
| serde_json, `Value` | builds the tree, converts numbers and strings | 1.7 µs | 165 | ×4.00 |
| simd-json, `to_tape` | builds a tape, converts numbers and strings; time of the copy it needs included | 640 ns | 435 | ×1.51 |

### tiny.png.b64, on one line

228 bytes, 2 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 99 ns | 2191 | ×1.00 |
| trame, reference engine | delimits | 1.6 µs | 134 | ×16.3 |
| base64-simd, `check` | validates, trailing bits included | 12 ns | 18828 | ×0.12 |
| base64-simd, `decode` | decodes | 26 ns | 8505 | ×0.26 |
| base64, `decode_slice` | decodes | 75 ns | 2898 | ×0.76 |

### sample.yaml

338 bytes, 63 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 1.0 µs | 308 | ×1.00 |
| trame, reference engine | delimits | 16.6 µs | 19 | ×15.9 |
| saphyr-parser, events | all of YAML; an event for each node, scalars copied | 11.3 µs | 29 | ×10.8 |

### tiny.jpg

1648 bytes, 47 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 194 ns | 8114 | ×1.00 |
| trame, reference engine | delimits | 2.1 µs | 737 | ×11.0 |
| by hand, with memchr | the same segments and the same scan; records nothing | 77 ns | 20301 | ×0.40 |
| img-parts, `Jpeg::from_bytes` | delimits the segments up to the scan and stops there | 385 ns | 4087 | ×1.99 |
| memchr, count of `ff` | not a parser: the fastest look at every byte | 42 ns | 37847 | ×0.21 |

### tiny.png

85 bytes, 16 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 31 ns | 2623 | ×1.00 |
| trame, reference engine | delimits | 415 ns | 195 | ×13.4 |
| img-parts, `Png::from_bytes` | delimits the chunks and verifies each checksum | 90 ns | 897 | ×2.92 |
| png, `read_info` | reads the chunks before the image data | 331 ns | 245 | ×10.7 |
| png, `next_frame` | decodes the image | 739 ns | 110 | ×23.9 |

### tiny.wav

60 bytes, 10 spans.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | delimits | 25 ns | 2335 | ×1.00 |
| trame, reference engine | delimits | 384 ns | 149 | ×15.7 |
| img-parts, `RiffChunk::from_bytes` | delimits the chunks | 134 ns | 426 | ×5.48 |

## From a plan to code

| Plan | Rules | Units | Text of the IR | Plan to text | Plan to code | Text to code | Units already compiled |
|---|---:|---:|---:|---:|---:|---:|---:|
| PNG | 2 | 2 | 7423 bytes | 71.2 µs | 625.1 µs | 773.3 µs | 945 ns |
| RIFF | 2 | 2 | 7834 bytes | 74.5 µs | 665.9 µs | 815.2 µs | 1.1 µs |
| JPEG | 2 | 2 | 15134 bytes | 140.8 µs | 1.23 ms | 1.48 ms | 1.6 µs |
| base64 | 1 | 1 | 10120 bytes | 92.6 µs | 711.8 µs | 883.3 µs | 1.1 µs |
| JSON | 5 | 5 | 47205 bytes | 458.5 µs | 3.78 ms | 4.51 ms | 5.3 µs |
| YAML | 6 | 5 | 143912 bytes | 1.38 ms | 10.08 ms | 11.95 ms | 12.4 µs |
| ASCII lines | 1 | 1 | 6853 bytes | 66.3 µs | 560.3 µs | 691.0 µs | 612 ns |
