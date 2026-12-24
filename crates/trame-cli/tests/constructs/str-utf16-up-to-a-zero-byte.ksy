# str utf16 up to a zero byte
# gives z: {"encoding":"UTF-16BE","bytes":"09"}
seq:
  - {id: x, size: 32}
instances:
  z: {pos: 7, type: str, encoding: UTF-16BE, terminator: 0}
