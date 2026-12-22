# Construct usage in a collection of `.ksy` descriptions

- Source: https://github.com/kaitai-io/kaitai_struct_formats
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Descriptions read: 194
- Files that are not a readable YAML document: 0
- Expressions: 4946, of which trame's parser reads 4946 (100.0 %)

"Files" counts descriptions that use a construct at least once; "uses" counts every occurrence.

## Types

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `seq` | 194 | 100.0 % | 1656 |
| `nested type` | 182 | 93.8 % | 1506 |
| `types` | 182 | 93.8 % | 336 |
| `instances` | 148 | 76.3 % | 448 |
| `enum` | 118 | 60.8 % | 314 |
| `enums` | 118 | 60.8 % | 170 |
| `parameter` | 36 | 18.6 % | 96 |
| `params` | 36 | 18.6 % | 77 |
| `to-string` | 1 | 0.5 % | 1 |

## Meta

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `endian: le` | 113 | 58.2 % | 113 |
| `endian: be` | 61 | 31.4 % | 61 |
| `encoding` | 43 | 22.2 % | 43 |
| `import` | 33 | 17.0 % | 42 |
| `imports` | 33 | 17.0 % | 33 |
| `in a nested type` | 11 | 5.7 % | 13 |
| `bit-endian: le` | 11 | 5.7 % | 12 |
| `endian: switch-on` | 5 | 2.6 % | 6 |
| `bit-endian: be` | 5 | 2.6 % | 5 |

## Attributes

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `size: computed` | 164 | 84.5 % | 510 |
| `size: constant` | 125 | 64.4 % | 551 |
| `value` | 123 | 63.4 % | 819 |
| `contents` | 118 | 60.8 % | 270 |
| `substream: sized user type` | 118 | 60.8 % | 265 |
| `if` | 114 | 58.8 % | 523 |
| `enum` | 114 | 58.8 % | 391 |
| `repeat: expr` | 104 | 53.6 % | 388 |
| `repeat-expr: computed` | 94 | 48.5 % | 335 |
| `pos` | 90 | 46.4 % | 293 |
| `repeat: eos` | 85 | 43.8 % | 139 |
| `encoding` | 80 | 41.2 % | 210 |
| `io` | 47 | 24.2 % | 117 |
| `size-eos` | 43 | 22.2 % | 96 |
| `repeat-until` | 35 | 18.0 % | 43 |
| `repeat: until` | 35 | 18.0 % | 43 |
| `repeat-expr: constant` | 30 | 15.5 % | 53 |
| `terminator` | 16 | 8.2 % | 30 |
| `pad-right` | 11 | 5.7 % | 23 |
| `eos-error` | 4 | 2.1 % | 6 |
| `parent` | 1 | 0.5 % | 6 |

## Types of attributes

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `user type` | 184 | 94.8 % | 1368 |
| `integer, default byte order` | 168 | 86.6 % | 2699 |
| `raw bytes (no type)` | 161 | 83.0 % | 549 |
| `integer, one byte` | 113 | 58.2 % | 669 |
| `switch-on` | 93 | 47.9 % | 213 |
| `string (str)` | 84 | 43.3 % | 322 |
| `bit field, any width` | 58 | 29.9 % | 555 |
| `bit field, several bits` | 56 | 28.9 % | 178 |
| `bit field, one bit (boolean)` | 49 | 25.3 % | 377 |
| `string, zero-terminated (strz)` | 42 | 21.6 % | 107 |
| `user type with arguments` | 33 | 17.0 % | 85 |
| `integer, byte order given` | 16 | 8.2 % | 66 |
| `float, default byte order` | 14 | 7.2 % | 102 |
| `user type named by path` | 1 | 0.5 % | 5 |
| `float, byte order given` | 1 | 0.5 % | 2 |

## Types chosen by a switch

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `user type` | 84 | 43.3 % | 827 |
| `integer, default byte order` | 20 | 10.3 % | 163 |
| `integer, one byte` | 17 | 8.8 % | 104 |
| `default (_)` | 9 | 4.6 % | 12 |
| `user type with arguments` | 5 | 2.6 % | 25 |
| `float, default byte order` | 4 | 2.1 % | 9 |
| `bit field, any width` | 3 | 1.5 % | 6 |
| `bit field, several bits` | 3 | 1.5 % | 6 |
| `integer, byte order given` | 2 | 1.0 % | 12 |
| `string, zero-terminated (strz)` | 2 | 1.0 % | 2 |
| `float, byte order given` | 1 | 0.5 % | 1 |

## Types of parameters

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `integer, default byte order` | 24 | 12.4 % | 55 |
| `other built-in (bytes, bool, io, struct, any)` | 11 | 5.7 % | 15 |
| `integer, one byte` | 7 | 3.6 % | 18 |
| `user type` | 5 | 2.6 % | 6 |
| `with an enum` | 2 | 1.0 % | 2 |
| `string (str)` | 1 | 0.5 % | 2 |

## Instances

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `computed value` | 123 | 63.4 % | 819 |
| `at a position` | 74 | 38.1 % | 177 |
| `at a position in another stream` | 47 | 24.2 % | 116 |
| `at the current position` | 5 | 2.6 % | 13 |

## Validation

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `eq` | 22 | 11.3 % | 44 |
| `expr` | 14 | 7.2 % | 59 |
| `min` | 14 | 7.2 % | 39 |
| `max` | 14 | 7.2 % | 37 |
| `any-of` | 11 | 5.7 % | 15 |
| `in-enum` | 7 | 3.6 % | 28 |

## Processing

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `zlib` | 4 | 2.1 % | 8 |

## String encodings

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `ASCII` | 61 | 31.4 % | 118 |
| `UTF-8` | 58 | 29.9 % | 110 |
| `UTF-16LE` | 8 | 4.1 % | 8 |
| `UTF-16BE` | 4 | 2.1 % | 4 |
| `ISO-8859-1` | 1 | 0.5 % | 7 |
| `UTF8` | 1 | 0.5 % | 3 |
| `CP1251` | 1 | 0.5 % | 1 |
| `CP437` | 1 | 0.5 % | 1 |
| `WINDOWS-1252` | 1 | 0.5 % | 1 |

## Expressions

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `name: a field` | 186 | 95.9 % | 3306 |
| `literal: integer` | 175 | 90.2 % | 4110 |
| `member: a field of a field` | 124 | 63.9 % | 1389 |
| `operator: -` | 110 | 56.7 % | 266 |
| `operator: ==` | 99 | 51.0 % | 599 |
| `literal: enum value` | 84 | 43.3 % | 1213 |
| `operator: !=` | 71 | 36.6 % | 334 |
| `operator: ?:` | 71 | 36.6 % | 301 |
| `operator: +` | 68 | 35.1 % | 198 |
| `name: _root` | 66 | 34.0 % | 305 |
| `operator: *` | 59 | 30.4 % | 155 |
| `member: ._io` | 48 | 24.7 % | 121 |
| `literal: array` | 46 | 23.7 % | 788 |
| `name: _` | 45 | 23.2 % | 161 |
| `name: _io` | 45 | 23.2 % | 92 |
| `operator: &` | 44 | 22.7 % | 292 |
| `name: _parent` | 42 | 21.6 % | 208 |
| `index: [...]` | 41 | 21.1 % | 231 |
| `operator: >=` | 36 | 18.6 % | 98 |
| `operator: and` | 35 | 18.0 % | 131 |
| `operator: <<` | 32 | 16.5 % | 80 |
| `operator: not` | 32 | 16.5 % | 66 |
| `operator: or` | 31 | 16.0 % | 157 |
| `literal: string` | 28 | 14.4 % | 259 |
| `operator: %` | 27 | 13.9 % | 61 |
| `stream: _io.pos` | 26 | 13.4 % | 49 |
| `operator: /` | 25 | 12.9 % | 49 |
| `name: _index` | 23 | 11.9 % | 65 |
| `literal: boolean` | 23 | 11.9 % | 52 |
| `operator: >` | 23 | 11.9 % | 40 |
| `stream: _io.size` | 23 | 11.9 % | 31 |
| `operator: <` | 22 | 11.3 % | 53 |
| `method: .size` | 17 | 8.8 % | 30 |
| `operator: <=` | 16 | 8.2 % | 44 |
| `member: ._sizeof` | 16 | 8.2 % | 28 |
| `method: .to_i` | 14 | 7.2 % | 83 |
| `operator: \|` | 14 | 7.2 % | 43 |
| `cast: .as<...>` | 12 | 6.2 % | 51 |
| `operator: >>` | 11 | 5.7 % | 39 |
| `stream: _io.eof` | 10 | 5.2 % | 15 |
| `operator: unary -` | 10 | 5.2 % | 12 |
| `literal: float` | 8 | 4.1 % | 648 |
| `member: ._parent` | 8 | 4.1 % | 22 |
| `method: .last` | 8 | 4.1 % | 18 |
| `method: .length` | 7 | 3.6 % | 12 |
| `operator: ~` | 6 | 3.1 % | 7 |
| `sizeof<...>` | 3 | 1.5 % | 5 |
| `method: .to_s(...)` | 3 | 1.5 % | 3 |
| `method: .to_s` | 2 | 1.0 % | 10 |
| `method: .first` | 2 | 1.0 % | 4 |
| `method: .max` | 2 | 1.0 % | 4 |
| `operator: ^` | 2 | 1.0 % | 3 |
| `method: .substring(...)` | 2 | 1.0 % | 2 |
| `name: _sizeof` | 1 | 0.5 % | 6 |
| `method: .min` | 1 | 0.5 % | 2 |

## Keys that Kaitai ignores (`-` prefix)

| Construct | Files | Share | Uses |
|---|---:|---:|---:|
| `-orig-id` | 55 | 28.4 % | 994 |
| `-webide-representation` | 36 | 18.6 % | 185 |
| `-webide-parse-mode` | 12 | 6.2 % | 47 |
| `-affected-by` | 7 | 3.6 % | 35 |
| `-license` | 1 | 0.5 % | 1 |

## Expressions trame's parser refuses

None.

## Licences of the descriptions

| `meta.license` | Files |
|---|---:|
| `CC0-1.0` | 147 |
| `MIT` | 25 |
| `Unlicense` | 7 |
| `Apache-2.0` | 4 |
| `BSD-2-Clause` | 2 |
| `GPL-3.0-or-later` | 2 |
| `(none)` | 1 |
| `BSD-3-Clause-Attribution` | 1 |
| `GFDL-1.3-or-later` | 1 |
| `GPL-2.0-only` | 1 |
| `GPL-2.0-or-later` | 1 |
| `LGPL-2.1` | 1 |
| `WTFPL` | 1 |
