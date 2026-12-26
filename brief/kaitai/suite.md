# The suite of Kaitai

Its repositories as the ground truth, and the judge of its tests.

## Point 44. Kaitai's repositories as the ground truth (5.2, step 2 of 11.1)

Decided (2026-12-22): they are submodules, and every definition is to
be parsed. Readings to confirm:
- "parsed" is read at three levels: the description is imported into
  the model; it is lowered to a plan that both engines run; and the
  values the test suite states for it are found. The first measure
  on the test suite is the report of 2026-12-22 on Kaitai's tests:
  337 of 339 imported, 333 read with their imports, 257 lowered. The
  second: all 339 imported and read with their imports, 263 lowered
  (point 49). The third: 271 lowered (point 50). The fourth: 277
  lowered (point 51), and 178 of the 194 of the gallery; and of the
  320 specifications of the suite 253 pass (point 46). The fifth:
  297 lowered, 180 of the gallery, and 271 specifications pass
  (point 57). The sixth: 303 lowered, 181 of the gallery, and 277
  specifications pass (point 58). With the judge of the suite
  asking from around the description, 280 pass (point 62). The
  seventh: 304 lowered, 181 of the gallery of which 160 leave
  nothing unread, and 282 specifications pass (point 65). The
  eighth: 169 of the gallery leave nothing unread, and 283
  specifications pass (point 66). The ninth: 183 of the gallery
  are lowered, of which 175 leave nothing unread (point 70). The
  tenth: 305 lowered, and 286 specifications pass (point 71). The
  eleventh: 184 of the gallery and 318 lowered, and 300
  specifications pass (point 73). The twelfth: 189 of the
  gallery and 321 lowered, and 304 specifications pass (point
  75);
- of the test repository, trame's commands use the descriptions, the
  files of bytes and the specifications of expected values. The rest
  is tests written for each language and code of Kaitai's tools:
  read for bit fields as 5.2 says, never run by trame;
- the submodules are pinned at the revisions the reports used; moving
  one is a change of its own, with the reports made again.

Raised. Eight descriptions of the suite need what no description
holds: four name a `process` written outside (code that Kaitai's
users write in the language they generate), four a type that no
description defines (`ks-opaque-types`). To settle: such a `process`
could be a codec the caller gives by name (5.6), and such a type a
description found by its name; or they are listed and not counted.
The suite holds 156 descriptions that a parser must refuse. A first
look: the importer refuses 43 and accepts 113, of which 100 state an
error, most of a kind trame does not look for: the type of an
expression (38), a name that names nothing (24), an identifier
misspelt or given twice (18). To settle: whether refusing them is
asked of trame, which reads descriptions and does not write them
(done since, point 94). An import that starts with `/` was looked for
in one directory, where the suite needs several: done (point 49).

## Point 46. What Kaitai's test suite says (step 2 of 11.1, point 44)

The
`suite` command reads each of the 320 specifications with both
engines and judges its asserts (report of 2026-12-22 on the suite):
253 pass, 53 are refused by the lowering, 11 are not fully judged,
3 contradict trame, and the engines never disagree. As built, to
confirm:
- what is judged is the data trame writes, the JSON, walked beside
  the model. A computed value was not in it then (point 86): the
  evaluator works it out, and the engines are asked by lowering
  the description again with a field that matches only when the two
  sides are equal, where that can be lowered (120 asserts of 285);
- an error expected passes when both engines say no match: the
  reason is printed, not compared with the name of Kaitai's error;
- the command ends with 0 only when nothing trame read is
  contradicted. A refusal and an assert that cannot be judged do not
  count: they are work left to do;
- a float held in four bytes is compared as four bytes; bytes that
  are not text in the encoding said count as a value found.

A fault of trame that the suite showed, fixed: an instance of the
type's own type was read without end (points 36 and 104). Three
others are fixed: the padding of bytes and strings was cut before
the terminator was looked for, where Kaitai looks for the terminator
first, and a string in UTF-16 ended at one zero byte, not at two
(point 50); a repetition whose element takes no byte was refused
where Kaitai reads it (point 48). A reading to change: `_root`, in a
first type that reads itself, is the outermost structure, where for
trame each is its own root.

Readings the suite confirms: division rounds down and the remainder
has the sign of the divisor, by any divisor (point 30); a bit field
is never signed. Readings it contradicts without a failure: a
computed instance whose `if` does not hold is nothing for Kaitai,
and a number for trame (point 22). On a number cast to a type that
cannot hold it (point 42) the suite is silent.

## Point 49. Every description of the suite, imported (5.2, point 44)

As
built, to confirm. Kaitai's user guide gives what is followed; where
it is silent the stricter reading is taken, or the suite decides:
- **Escapes** of a string in double quotes are those of the guide
  (section 6.1): eight letters, the two quotes, the backslash, a
  number in octal of one to three digits, `\u` with four hexadecimal
  digits exactly. Silent, and refused: an octal number above
  `\177`, a `\u` that is half of a surrogate pair, any other
  escape;
- **A string with values inside it**, `f"abc={x}"`. The guide says
  nothing of it; the suite expects seven values, which the
  evaluator gives. It is a node of the expression tree, its parts in
  order. Chosen: only `f` against a double quote starts one; a value
  written as a literal string is text, so that a string has one
  tree; a brace of the text is written as an escape; an integer is
  put in as decimal and a string as it is, anything else is an error
  of type. The lowering refuses it by name: no engine works one out
  yet;
- **Directories of imports.** An import that starts with `/` is
  looked for in several directories: those given with `-I`, the
  option the guide names for Kaitai's compiler, once for each, in
  the order given, then the one that is read. The commands of
  `trame-ksy`, `trame parse`, `trame check` and `suite` take it. The
  variable `KSPATH` of the guide is not read: what a command prints
  follows from its arguments alone. `trame corpus read` takes the option
  since point 63;
- **The stored form** keeps the text of an expression, and so gains
  the writing `f"..."`. Nothing stored before changes and the
  version line stays `trame model 3`; a reader from before refuses
  such a text as an expression it cannot read.

## Point 62. The judge of the suite asks from around the description (point 46)

As built in `trame-bench`, to confirm. To have the engines
work a computed value out, the judge added a field at the end of
the first type, in a copy of the description. That changed what it
judged in two ways: the copy was a root of its own, so `_root` and
`_parent` in a first type that is read again were not what the
description says; and the first type had no fixed size any more,
so `_sizeof` of it was refused. The judge now leaves the
description as it is and puts one more around it: a type that
reads the first structure, then the field. Every
name of the question is written as a member of that structure;
`_io` stays; an enum or a type is named from the root of its
description. Neither the type nor its field has a name that a
description can write. Readings to confirm:
- the field at the end of the first type was kept as a second way,
  tried only when the lowering refused the first and nothing read
  the first type again: from around, a division is a value handed
  to another structure, which the lowering refuses where it may be
  by zero. On the suite as it is, the second way changes no line
  of the output (measured by the worker); it goes when that
  refusal goes. The refusal went with point 66, and the second way
  went after point 70: with the first way alone the suite gives
  the same bytes, and the judge asks from around and nowhere else;
- when both ways were refused, the refusal told was that of the
  last tried. It is now that of the one way.

Measured, by the command of the report on the suite: 280
specifications pass, where 277 did; none fails, where
`nav_root_recursive` did; 11 are not judged, where 13 were, the two
of `_sizeof` now passing; 1 269 of the 1 303 asserts hold; the
engines confirm 126 of the 310 asserts that the data alone does not
settle. `nav_parent_recursive` no longer rests on the evaluator
alone. No other line moves, and two runs give the same bytes.

## Point 64. Rules of the judge of the suite that tests now hold (points 46 and 62)

The mutation run over the judge left 14 breaks that no
test caught. Made again by hand where the code now stands: two
fail a test written since, with the judge that asks from around;
twelve fail a new test each; none is left that cannot be seen. On
the real suite, nine of the fourteen change no byte of the output:
for those the tests are the only guard. Readings that follow from
what was built and are now stated by a test, to confirm:
- a float is not seen as a whole number: `as<u1>`, `as<s4>` or
  `as<u8>` on a float is an error of the value, also when the
  float is whole (`2.0.as<s4>`). The other way holds: `3.as<f8>`
  is `3.0`;
- in an expression of a description `null` is a name as another: a
  field may be called so;
- when the evaluator cannot follow a choice, the reason names the
  value first, then the key of the case;
- what holds for one value holds for each element of a list: an
  `f4` is compared as four bytes, an enum value with no name
  equals its number, and a list of another length fails;
- `_sizeof` that no engine gives, as a name or as a member, leaves
  the assert not judged, for the reason `size of a type`;
- a cast to a number of several bytes keeps a value within the
  bounds of the type, both included, and is an error one beyond;
- a bit that is 0 is `false` in the data.

Seen on the way, and not changed:
- a choice on an enum or on a bit, with numbers as keys, is
  lowered and read by the engines, while the evaluator says that
  `==` does not apply to an enum and a number: such an assert is
  settled by the engines alone. What Kaitai says of the
  comparison was not looked up;
- a specification cannot name a field called `null` directly:
  `null == 5` finds `null`, where `_root.null == 5` holds;
- an instance whose value names what the description does not have
  does not get the description refused: its assert is not judged.
