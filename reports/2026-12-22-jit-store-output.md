# Compiled units on disk

The fastest of 25 rounds.

| Plan | Units | Bytes on disk | No store | Empty store | Full store | Full store, a unit |
|---|---:|---:|---:|---:|---:|---:|
| PNG | 2 | 1367 | 1.2ms | 1.2ms | 49.7µs | 24.9µs |
| RIFF | 2 | 1400 | 1.2ms | 1.3ms | 49.3µs | 24.6µs |
| JPEG | 2 | 2132 | 1.9ms | 2.1ms | 53.6µs | 26.8µs |
| Base64 | 1 | 1364 | 1.1ms | 1.2ms | 41.2µs | 41.2µs |
| JSON | 5 | 8229 | 6.1ms | 6.4ms | 106.1µs | 21.2µs |
| YAML | 5 | 22448 | 15.2ms | 18.0ms | 153.5µs | 30.7µs |
| Lines of ASCII | 1 | 1225 | 999.7µs | 1.1ms | 45.8µs | 45.8µs |
| ZIP | 3 | 2462 | 2.5ms | 2.8ms | 64.1µs | 21.4µs |
| All of them | 21 | 40627 | 24.8ms | 27.5ms | 284.8µs | 13.6µs |
