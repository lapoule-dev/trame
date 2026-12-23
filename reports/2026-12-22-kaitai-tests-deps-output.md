# What the types of descriptions depend on

- Source: https://github.com/kaitai-io/kaitai_struct_tests
- Revision: `8c9dc3dca19b865ab2be69e26decebd7cb693be1`
- Descriptions: 339
- Read: 333
- Types: 613
- References to types: 382
- References to enums: 86
- Names that name nothing: 5
- Types that can be read alone: 491
- Of which all they depend on can be too: 387
- Components of more than one type: 3
- Longest chain of components: 5

A type is counted with the description that declares it: with those each
description imports, 659 types were looked at. A type can be read alone
when its own text uses neither `_parent` nor `_root` (a root is its own
`_root`), it has no parameter, and it inherits no byte order, bit order
or encoding that it uses. Descriptions that import each other find the
same component: it is listed once.

## References

| Made by | Count |
|---|---:|
| Type of a field of the sequence | 293 |
| Type of an instance | 15 |
| Case of a switch | 53 |
| Type of a parameter | 5 |
| `.as<...>` | 13 |
| `sizeof<...>` or `bitsizeof<...>` | 3 |
| Enum of a field, instance or parameter | 66 |
| `enum::label` | 20 |

## Names that name nothing

| Description | Type | Made by | Name |
|---|---|---|---|
| `opaque_external_type.ksy` | `opaque_external_type` | Type of a field of the sequence | `hello_world` |
| `opaque_external_type_02_parent.ksy` | `opaque_external_type_02_parent::parent_obj` | Type of a field of the sequence | `opaque_external_type_02_child` |
| `opaque_with_param.ksy` | `opaque_with_param` | Type of a field of the sequence | `params_def` |
| `type_ternary_opaque.ksy` | `type_ternary_opaque` | Type of a field of the sequence | `hello_world` |
| `type_ternary_opaque.ksy` | `type_ternary_opaque` | Type of a field of the sequence | `hello_world` |

## Components of more than one type

| Description | Size | Types |
|---|---:|---|
| `enum_to_i_class_border_1.ksy` | 2 | `enum_to_i_class_border_1`, `enum_to_i_class_border_2` |
| `imports_circular_a.ksy` | 2 | `imports_circular_a`, `imports_circular_b` |
| `nav_parent_switch_cast.ksy` | 4 | `nav_parent_switch_cast::foo`, `nav_parent_switch_cast::foo::common`, `nav_parent_switch_cast::foo::one`, `nav_parent_switch_cast::foo::zero` |

## Not read

| Description | Why |
|---|---|
| `expr_fstring_0.ksy` | attr/value: `f""`: unexpected token at offset 1 |
| `imports_abs.ksy` | import/not found: /common/vlq_base128_le |
| `imports_abs_abs.ksy` | import/not found: /for_abs_imports/imported_and_abs |
| `imports_abs_rel.ksy` | import/not found: /for_abs_imports/imported_and_rel |
| `ks_path/for_abs_imports/imported_and_abs.ksy` | import/not found: /imported_root |
| `str_literals.ksy` | attr/value: `"\0\1\2\a\b\n\r\t\v\f\e\75\7\u000a\u0024\u263b"`: unknown escape at offset 3 |
