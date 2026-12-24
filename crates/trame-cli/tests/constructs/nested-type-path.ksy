# nested type path
# gives z: {"v":122}
seq:
  - {id: z, type: "outer::inner"}
types:
  outer: {types: {inner: {seq: [{id: v, type: u1}]}}}
