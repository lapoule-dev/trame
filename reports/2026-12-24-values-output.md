## From bytes to values

Samples of 20 ms, the fastest of 60.

### JSON, compact

1048678 bytes, 134232 fields, 110247 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: numbers converted, escapes resolved, UTF-8 validated | 7.19 ms | 139 | ×1.00 |
| trame, reference engine | the tree: numbers converted, escapes resolved, UTF-8 validated | 21.00 ms | 48 | ×2.92 |
| serde_json, `Value` | the same tree; objects as sorted maps | 7.85 ms | 127 | ×1.09 |
| simd-json, `BorrowedValue` | the same tree; objects as hash maps; time of the copy it needs included | 3.54 ms | 283 | ×0.49 |
| trame, compiled, the fields alone | where each field is, and no value | 2.40 ms | 417 | ×0.33 |

### JSON, indented

1048864 bytes, 109298 fields, 89778 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: numbers converted, escapes resolved, UTF-8 validated | 4.73 ms | 212 | ×1.00 |
| trame, reference engine | the tree: numbers converted, escapes resolved, UTF-8 validated | 16.03 ms | 62 | ×3.39 |
| serde_json, `Value` | the same tree; objects as sorted maps | 5.89 ms | 170 | ×1.25 |
| simd-json, `BorrowedValue` | the same tree; objects as hash maps; time of the copy it needs included | 2.82 ms | 354 | ×0.60 |
| trame, compiled, the fields alone | where each field is, and no value | 2.68 ms | 374 | ×0.57 |

### YAML, block style

1048670 bytes, 97078 fields, 88038 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the tree: scalars resolved by the core schema; block style only | 7.46 ms | 134 | ×1.00 |
| trame, reference engine | the tree: scalars resolved by the core schema; block style only | 50.51 ms | 20 | ×6.77 |
| saphyr, `Yaml` | the same tree; all of YAML; mappings as hash maps | 35.76 ms | 28 | ×4.80 |
| trame, compiled, the fields alone | where each field is, and no value | 6.18 ms | 162 | ×0.83 |

### PNG

1727099 bytes, 24 fields, 48 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each chunk with its length, kind, bytes and checksum, not verified; the header in full | 678 ns | — | ×1.00 |
| trame, reference engine | each chunk with its length, kind, bytes and checksum, not verified; the header in full | 1.4 µs | — | ×2.11 |
| img-parts, `Png::from_bytes` | each chunk with its kind and bytes; checksums verified | 28.0 µs | 58897 | ×41.2 |
| png, `read_info` | the header; the chunks before the image data | 347 ns | — | ×0.51 |
| trame, compiled, the fields alone | where each field is, and no value | 120 ns | — | ×0.18 |

### JPEG

1046608 bytes, 58 fields, 111 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes | 1.3 µs | — | ×1.00 |
| trame, reference engine | each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes | 3.1 µs | — | ×2.38 |
| img-parts, `Jpeg::from_bytes` | each segment up to the scan with its marker and bytes; the scan as bytes | 342 ns | — | ×0.26 |
| trame, compiled, the fields alone | where each field is, and no value | 189 ns | — | ×0.14 |

### WAV

1048620 bytes, 524308 fields, 524327 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | each chunk; the format in full; every sample as a number | 9.55 ms | 105 | ×1.00 |
| trame, reference engine | each chunk; the format in full; every sample as a number | 29.29 ms | 34 | ×3.07 |
| hound, `into_samples` | the format; every sample as a number | 4.52 ms | 221 | ×0.47 |
| img-parts, `RiffChunk::from_bytes` | each chunk with its kind; samples as bytes | 128 ns | — | ×0.000 |
| trame, compiled, the fields alone | where each field is, and no value | 2.86 ms | 349 | ×0.30 |

### Lines of ASCII

1048601 bytes, 17098 fields, 17098 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the list of the lines, each a text, checked as printable ASCII | 844.9 µs | 1184 | ×1.00 |
| trame, reference engine | the list of the lines, each a text, checked as printable ASCII | 1.50 ms | 666 | ×1.78 |
| std, `is_ascii` and `str::lines` | the list of the lines; control bytes pass | 545.0 µs | 1835 | ×0.65 |
| trame, compiled, the fields alone | where each field is, and no value | 640.4 µs | 1562 | ×0.76 |

### Base64

1048576 bytes, 1 fields, 3 values.

| Parser | What it does | Time | MiB/s | Against compiled |
|---|---|---:|---:|---:|
| **trame, compiled** | the bytes decoded | 193.5 µs | 5167 | ×1.00 |
| trame, reference engine | the bytes decoded | 96.1 µs | 10403 | ×0.50 |
| base64-simd, `decode_to_vec` | the same bytes | 93.4 µs | 10711 | ×0.48 |
| trame, compiled, the fields alone | where each field is, and no value | 193.2 µs | 5175 | ×1.00 |
