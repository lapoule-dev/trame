# switch _on
# gives z: {"v":2}
seq:
  - {id: z, type: {switch-on: n, cases: {2: "pa(_on)", _: u2}}}
types:
  pa: {params: [{id: p, type: u2}], instances: {v: {value: p}}}
