# expr/array that is still being read, for a value worked out when it is asked for (by the array itself)
# Kaitai keeps how many there were when the first of them asked: 1.
# gives z: 119
# missing
seq:
  - {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or m == 2}
  - {id: z, type: u1}
instances:
  m: {value: x.size}
