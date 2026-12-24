# type/arguments that ask first for an instance that depends on where the stream is
# Values compared. Where a stream is, when that is asked.
# gives z: {"v":"7a79"}
# missing
seq:
  - {id: z, type: pa(w), size: w - 17}
types:
  pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p - 18}]}
instances:
  w: {value: _io.pos}
