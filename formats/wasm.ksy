meta:
  id: wasm
  title: WebAssembly module
  license: MIT
  endian: le
doc-ref: https://webassembly.github.io/spec/core/binary/modules.html
seq:
  - id: magic
    contents: [0, 97, 115, 109]
  - id: version
    contents: [1, 0, 0, 0]
