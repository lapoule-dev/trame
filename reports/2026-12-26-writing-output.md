## From values to bytes

Samples of 20 ms, the fastest of 60.

### JSON, compact

1049774 bytes, 110247 values, which make another file with the same values.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 331.53 ms | 3 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 353.36 ms | 3 | ×1.07 |
| trame, the file alone by the reference | the same, with no code | 322.63 ms | 3 | ×0.97 |
| serde_json, `to_vec` | the same tree, compact | 1.88 ms | 534 | ×0.006 |
| simd-json, `to_vec` | the same tree, compact | 2.15 ms | 465 | ×0.006 |

### YAML, block style

862212 bytes, 88038 values, which make another file with the same values.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 2624.78 ms | 0 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 2622.44 ms | 0 | ×1.00 |
| trame, the file alone by the reference | the same, with no code | 2564.53 ms | 0 | ×0.98 |
| saphyr, `YamlEmitter` | the same tree, block style | 5.41 ms | 152 | ×0.002 |

### PNG

1727099 bytes, 48 values, which make the same file.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 1.66 ms | 994 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 3.59 ms | 458 | ×2.17 |
| trame, the file alone | nothing is read again | 1.35 ms | 1223 | ×0.81 |
| trame, the file alone by the reference | the same, with no code | 3.28 ms | 502 | ×1.98 |
| img-parts, `Png::encoder` | each chunk from its kind and bytes; checksums worked out | 114.3 µs | 14406 | ×0.069 |

### JPEG

1046608 bytes, 111 values, which make the same file.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 1.13 ms | 880 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 2.03 ms | 493 | ×1.79 |
| trame, the file alone | nothing is read again | 974.8 µs | 1024 | ×0.86 |
| trame, the file alone by the reference | the same, with no code | 1.87 ms | 533 | ×1.65 |
| img-parts, `Jpeg::encoder` | each segment from its marker and bytes; the scan as bytes | 32.9 µs | 30359 | ×0.029 |

### WAV

1048620 bytes, 524327 values, which make the same file.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 61.85 ms | 16 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 59.30 ms | 17 | ×0.96 |
| trame, the file alone | nothing is read again | 13.47 ms | 74 | ×0.22 |
| trame, the file alone by the reference | the same, with no code | 11.63 ms | 86 | ×0.19 |
| hound, `WavWriter` | the header; every sample from a number | 1.37 ms | 728 | ×0.022 |
| img-parts, `RiffChunk::encoder` | each chunk with its kind; samples as bytes | 32.6 µs | 30638 | ×0.001 |

### Lines of ASCII

1048601 bytes, 17098 values, which make the same file.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 20.03 ms | 50 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 20.99 ms | 48 | ×1.05 |
| trame, the file alone by the reference | the same, with no code | 17.79 ms | 56 | ×0.89 |
| std, `join` | the lines, not checked | 125.3 µs | 7980 | ×0.006 |

### Base64

1048576 bytes, 3 values, which make the same file.

| Writer | What it does | Time | MiB/s | Against trame |
|---|---|---:|---:|---:|
| **trame**, `make` | the file, read again and compared with the values | 3.48 ms | 287 | ×1.00 |
| trame, `make` by the reference | the same, with no code | 3.36 ms | 298 | ×0.96 |
| trame, the file alone | nothing is read again | 3.22 ms | 310 | ×0.92 |
| trame, the file alone by the reference | the same, with no code | 3.13 ms | 319 | ×0.90 |
| base64-simd, `encode_to_string` | the same bytes | 64.4 µs | 15531 | ×0.018 |
