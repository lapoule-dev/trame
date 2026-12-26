"""Tests of `lab.py`, the instrument of the notebooks, on records written by
hand in the form `trame-lab spans` gives them.

    python -m unittest discover -s research
"""

import json
import lzma
import unittest
import zlib

import numpy as np

import lab

NUMBER, COLUMN, BYTES = {"Number": "U32Le"}, {"Column": {"each": 3, "of": "U16Be"}}, {"Bytes": {"pad": None, "terminator": None}}


def record(size, readings, spans, streams=()):
    """A record: what each field of the plan is read as, the fields found as
    (start, end, field, how many it holds), and the streams that were decoded
    as (where its addresses start, its bytes, the bytes of the file it came
    from)."""
    head = {
        "matches": True,
        "len": size,
        "spans": len(spans),
        "fields": {str(field): {"path": f"f{field}", "paths": [f"f{field}"], "reading": reading} for field, reading in readings.items()},
        "streams": [{"start": start, "len": len(decoded), "read": list(read)} for start, decoded, read in streams],
    }
    return lab.Record(head, np.array(spans, lab.SPAN), [decoded for _, decoded, _ in streams])


class Codes(unittest.TestCase):
    def test_the_code_of_whole_numbers_gives_a_bit_to_zero_and_is_a_code(self):
        self.assertEqual([lab.bits_int(value) for value in (0, 1, 2, 3, 6, 7)], [1, 4, 4, 5, 5, 8])
        kraft = sum(2.0 ** -lab.bits_int(value) for value in range(1 << 16))
        self.assertLessEqual(kraft, 1.0)
        self.assertGreater(kraft, 0.9)

    def test_a_whole_number_with_a_sign_takes_the_place_of_one_without(self):
        self.assertEqual([lab.bits_whole(value) for value in (0, -1, 1, -2, 2)], [lab.bits_int(place) for place in range(5)])

    def test_a_code_that_learns_gives_more_to_what_it_met(self):
        quarter = lambda value: 0.25
        # A quarter, then (1 + 1/4) / 2, then (2 + 1/4) / 3.
        np.testing.assert_allclose(lab.bits_learnt([7, 7, 7], quarter), -np.log2([0.25, 0.625, 0.75]))
        np.testing.assert_allclose(lab.bits_learnt([7, 5], quarter), -np.log2([0.25, 0.125]))
        np.testing.assert_allclose(lab.bits_learnt([7, 7], quarter, theta=3.0), -np.log2([0.25, (1 + 0.75) / 4]))
        self.assertEqual(len(lab.bits_learnt([], quarter)), 0)

    def test_a_code_that_learns_is_a_code(self):
        quarter = lambda value: 0.25
        chances = [2.0 ** -lab.bits_learnt([one, two, three], quarter).sum() for one in range(4) for two in range(4) for three in range(4)]
        self.assertAlmostEqual(sum(chances), 1.0)

    def test_krichevsky_and_trofimov_is_the_product_of_what_each_symbol_was_given(self):
        # 0, 0, 1 of two symbols: 1/2, then 1.5/2, then 0.5/3.
        self.assertAlmostEqual(lab.bits_kt(bytes([0, 0, 1]), symbols=2), 4.0)
        self.assertAlmostEqual(lab.bits_kt(bytes([1, 0, 0]), symbols=2), 4.0)
        self.assertAlmostEqual(lab.bits_kt(b"", symbols=2), 0.0)

    def test_the_bits_of_a_compressor_are_those_of_a_stream_that_decodes(self):
        data = bytes(range(64)) * 9
        packed = lzma.compress(data, format=lzma.FORMAT_RAW, filters=lab._LZMA2)
        self.assertEqual(lab.unlzma(packed), data)
        self.assertEqual(lab.bits_lzma(data), 8 * len(packed))
        coder = zlib.compressobj(9, zlib.DEFLATED, -15)
        stream = coder.compress(data) + coder.flush()
        self.assertEqual(zlib.decompress(stream, -15), data)
        self.assertEqual(lab.bits_deflate(data), 8 * len(stream))

    def test_planes_are_the_bytes_of_each_place_in_a_number(self):
        data = bytes([0, 7, 0, 9, 0, 7])
        self.assertAlmostEqual(lab.bits_planes(data, 2), lab.bits_kt(bytes(3)) + lab.bits_kt(bytes([7, 9, 7])))
        self.assertEqual(lab.bits_planes(data, 4), float("inf"))
        self.assertEqual(lab.bits_planes(data, None), float("inf"))

    def test_the_best_code_pays_for_the_choice(self):
        self.assertEqual(lab.bits_best(b""), (0.0, "none"))
        data = np.random.default_rng(1).bytes(256)
        bits, name = lab.bits_best(data)
        self.assertEqual(name, "plain")
        self.assertAlmostEqual(bits, 8 * 256 + np.log2(len(lab.CODES)))
        bits, name = lab.bits_best(bytes(4096))
        self.assertIn(name, lab.CODES)
        self.assertLess(bits, 8 * 4096 / 10)

    def test_a_stream_that_must_be_told_from_the_next_pays_for_its_length(self):
        data = b"abcdefgh" * 512
        bits, name = lab.bits_best(data)
        self.assertIn(name, ("deflate", "lzma"))
        alone = lab.bits_deflate(data) if name == "deflate" else lab.bits_lzma(data)
        self.assertAlmostEqual(bits, alone + lab.bits_int(alone // 8) + np.log2(len(lab.CODES)))


class Readings(unittest.TestCase):
    def test_the_bytes_of_a_number(self):
        self.assertEqual(lab.width(NUMBER), 4)
        self.assertEqual(lab.width(COLUMN), 2)
        self.assertEqual(lab.width({"Number": "U8"}), 1)
        self.assertIsNone(lab.width(BYTES))
        self.assertIsNone(lab.width("Structure"))

    def test_how_a_whole_number_is_read(self):
        self.assertEqual(lab.whole(NUMBER), (4, "little", False))
        self.assertEqual(lab.whole({"Number": "S16Be"}), (2, "big", True))
        self.assertEqual(lab.whole({"Number": "U8"}), (1, "big", False))
        for other in ({"Number": "F64Le"}, COLUMN, BYTES, "Array", {"Bits": {"order": "Big", "taken": 0, "width": 5}}):
            self.assertIsNone(lab.whole(other))


class Records(unittest.TestCase):
    def test_records_are_read_back_one_after_the_other(self):
        first = record(4, {0: NUMBER}, [(0, 4, 0, 0)], [(100, b"decoded", (0, 4))])
        second = record(2, {1: BYTES}, [(0, 2, 1, 0)])
        blob = b""
        for one in (first, second):
            blob += json.dumps(one.head).encode() + b"\n" + one.spans.tobytes() + b"".join(one.streams)
        back = list(lab.records(blob))
        self.assertEqual([one.head for one in back], [first.head, second.head])
        self.assertEqual([one.spans.tolist() for one in back], [first.spans.tolist(), second.spans.tolist()])
        self.assertEqual([one.streams for one in back], [[b"decoded"], []])

    def test_the_bytes_of_a_field_are_in_the_file_or_in_what_was_decoded(self):
        one = record(4, {0: BYTES}, [(1, 3, 0, 0), (102, 105, 0, 0), (900, 900, 0, 0), (900, 901, 0, 0)], [(100, b"decoded", (0, 4))])
        self.assertEqual(one.bytes_of(b"abcd", one.spans[0]), b"bc")
        self.assertEqual(one.bytes_of(b"abcd", one.spans[1]), b"cod")
        self.assertEqual(one.bytes_of(b"abcd", one.spans[2]), b"")
        with self.assertRaises(ValueError):
            one.bytes_of(b"abcd", one.spans[3])

    def test_which_field_holds_which(self):
        one = record(12, {field: BYTES for field in range(5)}, [(0, 10, 0, 3), (0, 4, 1, 0), (4, 10, 2, 1), (4, 6, 3, 0), (10, 12, 4, 0)])
        self.assertEqual(lab.parents(one).tolist(), [-1, 0, 0, 2, -1])
        self.assertEqual(one.leaves()["field"].tolist(), [1, 3, 4])

    def test_a_field_that_holds_none_is_not_held_by_the_one_before(self):
        one = record(4, {0: BYTES}, [(0, 1, 0, 0), (1, 2, 0, 0)])
        self.assertEqual(lab.parents(one).tolist(), [-1, -1])


class Bytes(unittest.TestCase):
    def setUp(self):
        # A number, a column of three numbers of two bytes, two bytes that no field names, bytes that an
        # instance reads again, a field of no byte; a stream decoded from bytes 12 to 14.
        self.data = bytes(range(16))
        self.one = record(
            16,
            {0: NUMBER, 1: COLUMN, 2: BYTES, 3: {"Number": "U8"}, 4: BYTES},
            [(0, 4, 0, 0), (4, 10, 1, 0), (12, 16, 2, 0), (13, 14, 3, 0), (100, 103, 4, 0), (10, 10, 4, 0)],
            [(100, b"xyz", (12, 14))],
        )

    def places(self, mask):
        return np.flatnonzero(mask).tolist()

    def test_where_fields_start_and_end(self):
        self.assertEqual(self.places(lab.boundaries(self.one)), [0, 4, 6, 8, 10, 12, 13, 14, 16])
        self.assertEqual(self.places(lab.boundaries(self.one, columns=False)), [0, 4, 10, 12, 13, 14, 16])
        self.assertEqual(self.places(lab.boundaries(self.one, limit=6)), [0, 4, 6])

    def test_which_bytes_a_field_names(self):
        self.assertEqual(self.places(~lab.covered(self.one)), [10, 11])

    def test_a_byte_goes_to_the_shortest_field_that_names_it(self):
        self.assertEqual(lab.owner(self.one).tolist(), [0] * 4 + [1] * 6 + [-1] * 2 + [2, 3, 2, 2])

    def test_the_fields_left_out_name_nothing(self):
        self.assertEqual(lab.owner(self.one, without=[3, 1]).tolist(), [0] * 4 + [-1] * 8 + [2] * 4)

    def test_every_byte_is_in_one_class_only(self):
        once = lab.classes_once(self.one, self.data)
        self.assertEqual(once, {-1: bytes([10, 11]), 0: bytes(range(4)), 1: bytes(range(4, 10)), 2: bytes([12, 14, 15]), 3: bytes([13])})
        self.assertEqual(sum(map(len, once.values())), len(self.data))

    def test_the_bytes_of_a_class_are_those_of_all_its_fields_and_of_what_was_decoded(self):
        self.assertEqual(lab.classes(self.one, self.data), {0: bytes(range(4)), 1: bytes(range(4, 10)), 2: bytes(range(12, 16)), 3: bytes([13]), 4: b"xyz"})


class Sealed(unittest.TestCase):
    def test_a_type_is_sealed_with_its_category(self):
        self.assertEqual({kind for kind in ("firmware", "game", "log", "macos", "ml", "image", "archive") if lab.sealed(f"{kind}/a.ksy")},
                         {"firmware", "game", "log", "macos", "ml"})


if __name__ == "__main__":
    unittest.main()
