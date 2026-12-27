meta:
  id: safetensors
  title: Safetensors
  license: MIT
  endian: le
doc: |
  The header is JSON, given as its text: where each tensor stands is said
  there, so the tensors are one run of bytes here.
doc-ref: https://huggingface.co/docs/safetensors/index
seq:
  - id: len_header
    type: u8
  - id: header
    size: len_header
    type: header
  - id: tensors
    size-eos: true
types:
  header:
    seq:
      - id: open
        contents: '{'
      - id: rest
        type: str
        size-eos: true
        encoding: UTF-8
