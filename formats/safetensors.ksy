meta:
  id: safetensors
  title: Safetensors
  license: MIT
  endian: le
doc-ref: https://huggingface.co/docs/safetensors/index
seq:
  - id: len_header
    type: u8
  - id: header
    size: len_header
    type: header
types:
  header:
    seq:
      - id: open
        contents: '{'
