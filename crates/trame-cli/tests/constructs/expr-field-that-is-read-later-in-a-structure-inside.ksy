# expr/field that is read later, in a structure inside itself
# Each level reads itself ahead for what the one inside it asks for.
# gives far: 65
seq:
  - {id: x, type: p}
types:
  p: {seq: [{id: a, type: u1}, {id: i, type: p, if: a == 122}, {id: m, type: u1}], instances: {far: {pos: _parent.as<p>.m - 119, type: u1, if: a == 121}}}
