# Descriptions stored and read back

- Source: https://github.com/kaitai-io/kaitai_struct_tests
- Revision: `8c9dc3dca19b865ab2be69e26decebd7cb693be1`
- Descriptions: 339
- Stored and read back the same, hashes included: 333
- Not the same: 0
- Not read: 6
- Bytes stored: 170514
- Types hashed: 659
- Distinct hashes: 514

A description is stored with those it imports, so their bytes and their
types are counted once for each description that imports them.

## Not the same

| Description | Why |
|---|---|
| `expr_fstring_0.ksy` | not read: attr/value: `f""`: unexpected token at offset 1 |
| `imports_abs.ksy` | not read: import/not found: /common/vlq_base128_le |
| `imports_abs_abs.ksy` | not read: import/not found: /for_abs_imports/imported_and_abs |
| `imports_abs_rel.ksy` | not read: import/not found: /for_abs_imports/imported_and_rel |
| `ks_path/for_abs_imports/imported_and_abs.ksy` | not read: import/not found: /imported_root |
| `str_literals.ksy` | not read: attr/value: `"\0\1\2\a\b\n\r\t\v\f\e\75\7\u000a\u0024\u263b"`: unknown escape at offset 3 |
