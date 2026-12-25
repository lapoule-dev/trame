## From bytes to values

Samples of 20 ms, the fastest of 60.

### JSON, compact

1048678 bytes, 134232 fields, 110247 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: numbers converted, escapes resolved, UTF-8 validated | 4.95 ms | 202 | ×1.00 |
| trame, reference engine | the tree: numbers converted, escapes resolved, UTF-8 validated | 20.61 ms | 49 | ×4.16 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 7.05 ms | 142 | ×1.43 |
| serde_json, `Value` | the same tree; objects as sorted maps | 7.44 ms | 134 | ×1.50 |
| simd-json, `BorrowedValue` | the same tree; objects as hash maps; time of the copy it needs included | 3.87 ms | 259 | ×0.78 |
| trame, compiled, the fields alone | where each field is, and no value | 1.57 ms | 638 | ×0.32 |

### JSON, indented

1048864 bytes, 109298 fields, 89778 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: numbers converted, escapes resolved, UTF-8 validated | 4.36 ms | 230 | ×1.00 |
| trame, reference engine | the tree: numbers converted, escapes resolved, UTF-8 validated | 17.09 ms | 59 | ×3.92 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 6.11 ms | 164 | ×1.40 |
| serde_json, `Value` | the same tree; objects as sorted maps | 6.25 ms | 160 | ×1.43 |
| simd-json, `BorrowedValue` | the same tree; objects as hash maps; time of the copy it needs included | 3.15 ms | 318 | ×0.72 |
| trame, compiled, the fields alone | where each field is, and no value | 1.58 ms | 634 | ×0.36 |

### YAML, block style

1048670 bytes, 97078 fields, 88038 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: scalars resolved by the core schema; block style only | 5.87 ms | 170 | ×1.00 |
| trame, reference engine | the tree: scalars resolved by the core schema; block style only | 55.91 ms | 18 | ×9.52 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 7.68 ms | 130 | ×1.31 |
| saphyr, `Yaml` | the same tree; all of YAML; mappings as hash maps | 36.46 ms | 27 | ×6.21 |
| trame, compiled, the fields alone | where each field is, and no value | 3.56 ms | 281 | ×0.61 |

### PNG

1727099 bytes, 24 fields, 48 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each chunk with its length, kind, bytes and checksum, not verified; the header in full | 624 ns | — | ×1.00 |
| trame, reference engine | each chunk with its length, kind, bytes and checksum, not verified; the header in full | 1.4 µs | — | ×2.31 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 334 ns | — | ×0.54 |
| img-parts, `Png::from_bytes` | each chunk with its kind and bytes; checksums verified | 27.0 µs | 60892 | ×43.3 |
| png, `read_info` | the header; the chunks before the image data | 389 ns | — | ×0.62 |
| trame, compiled, the fields alone | where each field is, and no value | 127 ns | — | ×0.20 |

### JPEG

1046608 bytes, 58 fields, 111 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes | 1.2 µs | — | ×1.00 |
| trame, reference engine | each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes | 2.8 µs | — | ×2.39 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 684 ns | — | ×0.59 |
| img-parts, `Jpeg::from_bytes` | each segment up to the scan with its marker and bytes; the scan as bytes | 374 ns | — | ×0.32 |
| trame, compiled, the fields alone | where each field is, and no value | 198 ns | — | ×0.17 |

### WAV

1048620 bytes, 20 fields, 524327 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each chunk; the format in full; every sample as a number | 35.4 µs | 28216 | ×1.00 |
| trame, reference engine | each chunk; the format in full; every sample as a number | 37.5 µs | 26656 | ×1.06 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 34.1 µs | 29361 | ×0.96 |
| hound, `into_samples` | the format; every sample as a number | 4.62 ms | 216 | ×130 |
| img-parts, `RiffChunk::from_bytes` | each chunk with its kind; samples as bytes | 131 ns | — | ×0.004 |
| trame, compiled, the fields alone | where each field is, and no value | 120 ns | — | ×0.003 |

### Lines of ASCII

1048601 bytes, 17098 fields, 17098 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the list of the lines, each a text, checked as printable ASCII | 909.8 µs | 1099 | ×1.00 |
| trame, reference engine | the list of the lines, each a text, checked as printable ASCII | 1.93 ms | 518 | ×2.12 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 1.06 ms | 941 | ×1.17 |
| std, `is_ascii` and `str::lines` | the list of the lines; control bytes pass | 539.1 µs | 1855 | ×0.59 |
| trame, compiled, the fields alone | where each field is, and no value | 295.1 µs | 3389 | ×0.32 |

### Base64

1048576 bytes, 1 fields, 3 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the bytes decoded | 96.6 µs | 10349 | ×1.00 |
| trame, reference engine | the bytes decoded | 97.4 µs | 10271 | ×1.01 |
| **trame, compiled**, value by value | the same, each told and read, none kept | 96.6 µs | 10357 | ×1.00 |
| base64-simd, `decode_to_vec` | the same bytes | 93.9 µs | 10651 | ×0.97 |
| trame, compiled, the fields alone | where each field is, and no value | 96.8 µs | 10325 | ×1.00 |
