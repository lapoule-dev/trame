# endian switch
# gives z: {"v":31353}
seq:
  - {id: z, type: es}
types:
  es: {meta: {endian: {switch-on: _root.n, cases: {2: be, _: le}}}, seq: [{id: v, type: u2}]}
