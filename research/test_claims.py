"""Tests of `claims.py`, on records and descriptions written by hand.

    python -m unittest discover -s research
"""

import tempfile
import unittest
from collections import Counter
from pathlib import Path

import numpy as np

import claims
import lab

U8, U16, BYTES, COLUMN = {"Number": "U8"}, {"Number": "U16Be"}, {"Bytes": {"pad": None, "terminator": None}}, {"Column": {"each": 2, "of": "U8"}}


def record(fields, spans):
    """A record: for each field of the plan its path and what it is read as,
    and the fields found as (start, end, field, how many it holds)."""
    head = {"matches": True, "len": 0, "spans": len(spans), "streams": [],
            "fields": {str(one): {"path": path, "paths": [path], "reading": reading} for one, (path, reading) in fields.items()}}
    return lab.Record(head, np.array(spans, lab.SPAN), [])


def found_in(*files):
    found = claims.Found()
    for fields, spans, data in files:
        claims.gather(found, record(fields, spans), data)
    return found


def by_claim(rows):
    return {(row["number"], claim["field"], claim["what"]): claim for row in rows for claim in row["claims"]}


FLAT = {0: ("len", U8), 1: ("body", BYTES), 2: ("count", U8), 3: ("items", COLUMN)}
FLAT_SPANS = [(0, 1, 0, 0), (1, 4, 1, 0), (4, 5, 2, 0), (5, 7, 3, 0)]


class Gathering(unittest.TestCase):
    def test_numbers_have_their_values_and_fields_their_measures(self):
        found = found_in((FLAT, FLAT_SPANS, b"\x03abc\x02\x07\x08"))
        numbers = {found.name(one): met for one, met in found.numbers.items()}
        fields = {found.name(one): met for one, met in found.fields.items()}
        self.assertEqual(numbers, {"len": [((0, 0), 3, 1, 0)], "count": [((0, 2), 2, 1, 2)]})
        self.assertEqual(fields, {"body": [((0, 1), (3, claims.ABSENT, claims.ABSENT), 1)], "items": [((0, 3), (2, 2, claims.ABSENT), 3)]})
        self.assertEqual(found.files, 1)

    def test_a_number_is_read_with_its_order_and_its_sign(self):
        fields = {0: ("big", U16), 1: ("little", {"Number": "U16Le"}), 2: ("signed", {"Number": "S8"})}
        found = found_in((fields, [(0, 2, 0, 0), (2, 4, 1, 0), (4, 5, 2, 0)], b"\x01\x02\x01\x02\xff"))
        self.assertEqual({found.name(one): met[0][1] for one, met in found.numbers.items()}, {"big": 258, "little": 513, "signed": -1})

    def test_a_list_has_a_count_and_the_length_of_its_elements_when_it_is_one(self):
        fields = {0: ("rows", "Array"), 1: ("rows[]", "Structure"), 2: ("rows[].data", BYTES)}
        even = [(0, 6, 0, 4), (0, 3, 1, 1), (0, 3, 2, 0), (3, 6, 1, 1), (3, 6, 2, 0)]
        uneven = [(0, 5, 0, 4), (0, 3, 1, 1), (0, 3, 2, 0), (3, 5, 1, 1), (3, 5, 2, 0)]
        found = found_in((fields, even, b"abcdef"), (fields, uneven, b"abcde"), (fields, [(0, 0, 0, 0)], b""))
        rows = found.fields[found.classes[0, "rows"]]
        self.assertEqual([measures for _, measures, _ in rows], [(6, 2, 3), (5, 2, claims.NEVER), (0, 0, claims.ABSENT)])
        self.assertEqual([where for where, _, _ in rows], [(0, 0), (1, 0), (2, 0)])

    def test_the_numbers_of_a_column_are_not_numbers_of_their_own(self):
        fields = {0: ("items", "Array"), 1: ("items[]", U8)}
        found = found_in((fields, [(0, 2, 0, 2), (0, 1, 1, 0), (1, 2, 1, 0)], b"\x01\x02"))
        self.assertEqual(dict(found.numbers), {})

    def test_a_value_that_is_worked_out_takes_no_rank(self):
        fields = {0: ("len", U8), 1: ("twice", {"Worth": "Int"}), 2: ("body", BYTES)}
        found = found_in((fields, [(0, 1, 0, 0), (0, 0, 1, 0), (1, 3, 2, 0)], b"\x02ab"))
        self.assertEqual(found.fields[found.classes[0, "body"]][0][2], 1)


class Claims(unittest.TestCase):
    def test_a_number_is_tried_against_each_measure_of_the_fields_beside(self):
        rows = claims.claims(found_in((FLAT, FLAT_SPANS, b"\x03abc\x02\x07\x08")))
        got = {key: (claim["holds"], claim["place"], claim["step"], claim["kind"]) for key, claim in by_claim(rows).items()}
        self.assertEqual(got, {
            ("len", "body", "len"): (True, "beside", 1, "Bytes"),
            ("len", "items", "len"): (False, "beside", 3, "Column"),
            ("len", "items", "count"): (False, "beside", 3, "Column"),
            ("count", "body", "len"): (False, "beside", -1, "Bytes"),
            ("count", "items", "len"): (True, "beside", 1, "Column"),
            ("count", "items", "count"): (True, "beside", 1, "Column"),
        })
        self.assertEqual({row["number"]: row["K"] for row in rows}, {"len": 3, "count": 3})

    def test_a_field_that_holds_the_number_and_one_elsewhere_are_candidates(self):
        fields = {0: ("header", "Structure"), 1: ("header.size", U8), 2: ("body", BYTES)}
        found = found_in((fields, [(0, 1, 0, 1), (0, 1, 1, 0), (1, 3, 2, 0)], b"\x02ab"))
        got = {key: (claim["holds"], claim["place"], claim["up"], claim["down"], claim["step"]) for key, claim in by_claim(claims.claims(found)).items()}
        self.assertEqual(got, {("size", "header", "len"): (False, "holds it", 0, -1, 0), ("size", "body", "len"): (True, "elsewhere", 1, 0, 0)})

    def test_a_field_that_is_there_several_times_cannot_be_told(self):
        fields = {0: ("n", U8), 1: ("rows", "Array"), 2: ("rows[]", "Structure"), 3: ("rows[].data", BYTES)}
        spans = [(0, 1, 0, 0), (1, 5, 1, 4), (1, 3, 2, 1), (1, 3, 3, 0), (3, 5, 2, 1), (3, 5, 3, 0)]
        got = by_claim(claims.claims(found_in((fields, spans, b"\x02abcd"))))
        self.assertEqual(sorted(got), [("n", "rows", "count"), ("n", "rows", "each"), ("n", "rows", "len")])
        self.assertEqual([got["n", "rows", what]["holds"] for what in ("count", "each", "len")], [True, True, False])

    def test_a_number_of_each_element_is_tried_against_the_field_of_its_element(self):
        fields = {0: ("rows", "Array"), 1: ("rows[]", "Structure"), 2: ("rows[].len", U8), 3: ("rows[].data", BYTES)}
        spans = [(0, 5, 0, 6), (0, 3, 1, 2), (0, 1, 2, 0), (1, 3, 3, 0), (3, 5, 1, 2), (3, 4, 2, 0), (4, 5, 3, 0)]
        rows = claims.claims(found_in((fields, spans, b"\x02ab\x01c")))
        self.assertEqual(rows[0]["values"], [2, 1])
        claim = by_claim(rows)["len", "data", "len"]
        self.assertEqual((claim["holds"], claim["place"], claim["step"]), (True, "beside", 1))
        self.assertFalse(by_claim(rows)["len", "rows", "count"]["holds"])

    def test_a_claim_says_nothing_where_its_field_is_not(self):
        without = ({0: ("len", U8)}, [(0, 1, 0, 0)], b"\x09")
        rows = claims.claims(found_in((FLAT, FLAT_SPANS, b"\x03abc\x02\x07\x08"), without))
        claim = by_claim(rows)["len", "body", "len"]
        self.assertEqual((claim["applies"].tolist(), claim["holds"]), ([True, False], True))
        self.assertEqual(rows[0]["in_first"].tolist(), [True, False])

    def test_a_field_that_is_never_with_the_number_is_no_candidate(self):
        only_len, only_body = ({0: ("len", U8)}, [(0, 1, 0, 0)], b"\x09"), ({1: ("body", BYTES)}, [(0, 2, 1, 0)], b"ab")
        self.assertEqual(claims.claims(found_in(only_len, only_body)), [])

    def test_a_number_with_no_candidate_is_left_out(self):
        self.assertEqual(claims.claims(found_in(({0: ("len", U8)}, [(0, 1, 0, 0)], b"\x09"))), [])


class Stated(unittest.TestCase):
    def description(self, text):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = Path(folder.name) / "one.ksy"
        path.write_text(text)
        return path

    def test_the_forms_a_size_is_stated_in(self):
        said, forms = claims.stated(self.description("""
meta: {id: one}
seq:
  - {id: len, type: u1}
  - {id: body, size: len}
  - {id: fixed, size: 4}
  - {id: rest, size: len - 8}
  - {id: worked, size: twice}
  - {id: rows, type: row, repeat: expr, repeat-expr: header.count}
  - {id: cells, size: len, repeat: eos}
  - {id: text, size: name.length}
instances:
  twice: {value: len * 2}
types:
  row:
    seq:
      - {id: data, size: _parent.len}
"""))
        self.assertEqual(said, {((), "len", "body", "len"), (("header",), "count", "rows", "count"), ((), "len", "cells", "each"), (("_parent",), "len", "data", "len")})
        self.assertEqual(dict(forms), {"a name": 2, "a number written out": 1, "another expression": 2, "the name of a value worked out": 1, "a path to a name": 2})

    def test_a_description_is_read_with_those_it_imports(self):
        one = self.description("meta: {id: one, imports: [two]}\nseq:\n  - {id: body, size: len}\n")
        (one.parent / "two.ksy").write_text("meta: {id: two}\nseq:\n  - {id: tail, size: n}\n")
        self.assertEqual(claims.stated(one)[0], {((), "len", "body", "len"), ((), "n", "tail", "len")})

    def test_a_stated_relation_is_read_from_where_its_field_is(self):
        fields = {0: ("a", "Structure"), 1: ("a.len", U8), 2: ("a.body", BYTES), 3: ("b", "Structure"), 4: ("b.len", U8), 5: ("b.data", BYTES)}
        spans = [(0, 3, 0, 2), (0, 1, 1, 0), (1, 3, 2, 0), (3, 6, 3, 2), (3, 4, 4, 0), (4, 6, 5, 0)]
        found = found_in((fields, spans, b"\x02ab\x02cd"))
        rows = claims.claims(found, {((), "len", "body", "len"), (("_parent", "a"), "len", "data", "len")})
        got = {(row["path"], claim["path"]): claim for row in rows for claim in row["claims"] if claim["what"] == "len"}
        # `len` of `a` for `body` beside it and, by the path, for `data` of `b`; `len` of `b` for neither.
        self.assertEqual(sorted(key for key, claim in got.items() if claim["stated"]), [("a.len", "a.body"), ("a.len", "b.data")])
        self.assertEqual((got["a.len", "b.data"]["place"], got["b.len", "b.data"]["place"]), ("elsewhere", "beside"))
        self.assertTrue(all(got[key]["holds"] for key in (("a.len", "a.body"), ("a.len", "b.data"), ("b.len", "b.data"), ("b.len", "a.body"))))

    def test_the_file_is_where_a_path_from_the_root_starts(self):
        fields = {0: ("len", U8), 1: ("a", "Structure"), 2: ("a.body", BYTES)}
        found = found_in((fields, [(0, 1, 0, 0), (1, 3, 1, 1), (1, 3, 2, 0)], b"\x02ab"))
        got = by_claim(claims.claims(found, {(("_root",), "len", "body", "len")}))
        self.assertTrue(got["len", "body", "len"]["stated"])
        self.assertFalse(got["len", "a", "len"]["stated"])


class Values(unittest.TestCase):
    def test_the_law_of_values_is_learnt_from_the_other_types(self):
        found = found_in((FLAT, FLAT_SPANS, b"\x03abc\x02\x07\x08"))
        self.assertEqual(claims.first_values(found), {3: 1, 2: 1})
        law = claims.law_of_values(Counter({3: 2, 8: 2, 2: 1}), Counter({3: 1, 2: 1}))
        self.assertAlmostEqual(law(8), 0.5 * 2.0 ** -lab.bits_whole(8) + 0.5 * 2 / 3)
        self.assertAlmostEqual(law(3), 0.5 * 2.0 ** -lab.bits_whole(3) + 0.5 * 1 / 3)
        self.assertAlmostEqual(law(2), 0.5 * 2.0 ** -lab.bits_whole(2))
        alone = claims.law_of_values(Counter({3: 1}), Counter({3: 1}))
        self.assertAlmostEqual(alone(3), 0.5 * 2.0 ** -lab.bits_whole(3))


if __name__ == "__main__":
    unittest.main()
