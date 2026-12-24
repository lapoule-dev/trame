# switch _on in an expression
# gives z: {"v":"7a79"}
seq:
  - {id: z, type: {switch-on: n + 1, cases: {3: "pa(_on * 2)"}}}
types:
  pa: {params: [{id: p, type: u1}], seq: [{id: v, size: p - 4}]}
