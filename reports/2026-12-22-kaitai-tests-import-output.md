# Descriptions imported into the model

- Source: https://github.com/kaitai-io/kaitai_struct_tests
- Revision: `8c9dc3dca19b865ab2be69e26decebd7cb693be1`
- Descriptions read: 339
- Imported: 337 (99.4 %)
- Refused: 2

## What was imported

| | Count |
|---|---:|
| Types | 617 |
| Fields read in order | 1244 |
| Instances | 424 |
| Parameters | 29 |
| Enums | 32 |
| Values of enums | 87 |

## Refused, by construct

| Construct | Descriptions |
|---|---:|
| `attr/value` | 2 |

## Refused descriptions

| Description | Line | Construct | Why |
|---|---:|---|---|
| `expr_fstring_0.ksy` | 15 | `attr/value` | `f""`: unexpected token at offset 1 |
| `str_literals.ksy` | 5 | `attr/value` | `"\0\1\2\a\b\n\r\t\v\f\e\75\7\u000a\u0024\u263b"`: unknown escape at offset 3 |
