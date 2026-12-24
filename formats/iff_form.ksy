meta:
  id: iff_form
  title: IFF file of one FORM
  license: MIT
  endian: be
doc-ref: https://wiki.amigaos.net/wiki/EA_IFF_85_Standard_for_Interchange_Format_Files
seq:
  - id: magic
    contents: [70, 79, 82, 77]
  - id: len
    type: u4
  - id: body
    type: body
    size: len
types:
  body:
    seq:
      - id: form
        size: 4
      - id: chunks
        type: chunk
        repeat: eos
  chunk:
    seq:
      - id: id
        size: 4
      - id: len
        type: u4
      - id: data
        size: len
      - id: padding
        size: len % 2
