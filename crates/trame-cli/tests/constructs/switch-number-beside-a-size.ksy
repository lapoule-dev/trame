# switch number beside a size
# The size is that of the cases that are bytes or a structure: a number
# takes the bytes it has.
# gives z2: 121
seq:
  - {id: z, size: 3, type: {switch-on: n, cases: {2: u1, _: sub}}}
  - {id: z2, type: u1}
