"""The numbers of the files of one type, the fields whose length can vary, and
the claims that a number is a measure of a field: the instrument of the
notebooks on relations, from notebook 08 on. Notebook 07 holds its first
writing. Tested by `test_claims.py`:

    python -m unittest discover -s research
"""

import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field

import numpy as np
import yaml

import lab

NEVER = -(2**62)  # a measure that no number is equal to
ABSENT = NEVER - 1  # where the field is not: a claim says nothing there
VARIES = ("Bytes", "Text", "Structure", "Array", "Column")
MEASURES = ("len", "count", "each")


def kind(reading):
    """What a field is read as, without how."""
    return reading if isinstance(reading, str) else next(iter(reading))


@dataclass
class Found:
    """What the files of one type hold. A class is a field at one place of the
    description: the classes of the fields that hold it, from the outermost,
    then its name. A field read in one way or another is one class."""

    files: int = 0
    labels: dict = field(default_factory=dict)  # a field of the plan: its name
    classes: dict = field(default_factory=dict)  # (the class above, a name): the class
    chains: dict = field(default_factory=lambda: {0: ()})  # a class: the classes that hold it, then itself
    kinds: dict = field(default_factory=dict)  # a class: what it is read as
    numbers: dict = field(default_factory=lambda: defaultdict(list))  # a class: (where, value, bytes, rank)
    fields: dict = field(default_factory=lambda: defaultdict(list))  # a class: (where, (len, count, each), rank)

    def name(self, made):
        return next(name for (_, name), one in self.classes.items() if one == made)


def gather(found, record, data):
    """Adds what a file holds: each whole number that a structure holds, with
    its value; each field whose length can vary, with its length and, for a
    list, its count and the length of each element when they all have the
    same. Where a field is: the file, then the fields that hold it, from the
    outermost, then itself. Its rank is its place among the fields of what
    holds it, values that are worked out left aside."""
    spans, above = record.spans, lab.parents(record).tolist()
    ids, starts, ends = spans["field"].tolist(), spans["start"].tolist(), spans["end"].tolist()
    told = {int(one): what["reading"] for one, what in record.head["fields"].items()}
    found.labels.update((int(one), what["path"].split(".")[-1].replace("[]", "")) for one, what in record.head["fields"].items())
    below = defaultdict(list)
    for at, up in enumerate(above):
        below[up].append(at)
    rank = [0] * len(spans)
    for under in below.values():
        for place, at in enumerate(one for one in under if kind(told[ids[one]]) != "Worth"):
            rank[at] = place
    where, of = [None] * len(spans), [0] * len(spans)
    for at, up in enumerate(above):
        over = of[up] if up >= 0 else 0
        of[at] = found.classes.setdefault((over, found.labels[ids[at]]), len(found.classes) + 1)
        found.chains.setdefault(of[at], found.chains[over] + (of[at],))
        where[at] = (where[up] if up >= 0 else (found.files,)) + (at,)
        reading = told[ids[at]]
        what, how = kind(reading), lab.whole(reading)
        found.kinds.setdefault(of[at], what)
        if how:
            if up < 0 or kind(told[ids[up]]) == "Structure":
                value = int.from_bytes(record.bytes_of(data, spans[at]), how[1], signed=how[2])
                found.numbers[of[at]].append((where[at], value, how[0], rank[at]))
        elif what in VARIES:
            count = each = ABSENT
            if what == "Array":
                longs = {ends[one] - starts[one] for one in below.get(at, ())}
                count = len(below.get(at, ()))
                each = ABSENT if not longs else longs.pop() if len(longs) == 1 else NEVER
            elif what == "Column":
                count = (ends[at] - starts[at]) // (lab.width(reading) or 1)
            found.fields[of[at]].append((where[at], (ends[at] - starts[at], count, each), rank[at]))
    found.files += 1


def with_imports(description, seen=None):
    """A description and those it imports, each read as a tree."""
    seen = {} if seen is None else seen
    if description in seen or not description.is_file():
        return seen
    tree = yaml.safe_load(description.read_text())
    seen[description] = tree
    for name in (tree.get("meta") or {}).get("imports") or []:
        base = lab.GALLERY if name.startswith("/") else description.parent
        with_imports((base / (name.lstrip("/") + ".ksy")).resolve(), seen)
    return seen


WRITTEN = re.compile(r"-?(0x[0-9a-fA-F_]+|0b[01_]+|[0-9_]+)")
PATH = re.compile(r"((?:(?:_parent|_root|[a-z_][a-z0-9_]*)\.)*)([a-z_][a-z0-9_]*)")
NOT_A_FIELD = {"size", "length", "first", "last", "min", "max", "to_i", "eof", "pos"}


def stated(description):
    """The sizes and counts that a description and those it imports state by a
    name or by a path that ends with one, each as (the path, the name of the
    number, the name of the field, what of it); and how many sizes and counts
    are stated in each form."""
    said, forms = set(), Counter()
    for tree in with_imports(description).values():
        todo = [tree]
        while todo:
            one = todo.pop()
            todo.extend((one.get("types") or {}).values())
            worked = one.get("instances") or {}
            for part in list(one.get("seq") or []) + [dict(spec, id=name) for name, spec in worked.items()]:
                asked = [(part["size"], "each" if "repeat" in part else "len")] if "size" in part else []
                if part.get("repeat") == "expr":
                    asked.append((part.get("repeat-expr"), "count"))
                for told, what in asked:
                    told = str(told).strip()
                    path = PATH.fullmatch(told)
                    before = path.group(1).rstrip(".").split(".")[-1] if path else ""
                    if WRITTEN.fullmatch(told):
                        form = "a number written out"
                    elif path and not before and told in worked:
                        form = "the name of a value worked out"
                    elif path and not (before not in ("", "_parent", "_root") and path.group(2) in NOT_A_FIELD):
                        form = "a path to a name" if before else "a name"
                        said.add((tuple(filter(None, path.group(1).split("."))), path.group(2), part.get("id"), what))
                    else:
                        form = "another expression"
                    forms[form] += 1
    return said, forms


def claims(found, said=()):
    """For each class of numbers that has a candidate: its values, and each
    claim that it is a measure of a field. The candidates are the fields that
    can be told for each occurrence of the number: the fields that hold it, and
    any field of which there is one only in the closest field that holds both.

    A number and the field of a claim have a name and a path, the names of the
    fields that hold them, then theirs. A claim tells where its field is from
    the number: `up`, how many fields to
    leave from the one that holds the number; `down`, how many to enter from
    there, -1 when the field holds the number; `place`, the same in a word;
    `step`, for a field beside, how far after the number it comes, 3 for three
    or more and -1 for before. It tells where it `applies`, that is where the
    field is, whether it `holds` there, and whether the description states it:
    a stated relation is read from where its field is, `_parent` being what
    holds it, `_root` the file, and a name the structure of that name."""
    chains, classes = found.chains, found.classes
    lists = {one for one, what in found.kinds.items() if what == "Array"}
    label = {made: name for (_, name), made in classes.items()}
    path = {made: ".".join(label[one] for one in chain) for made, chain in chains.items()}

    def holder(one):
        """The structure that holds a field: what holds a list holds its elements."""
        over = chains[one][-2] if len(chains[one]) > 1 else 0
        while over in lists:
            over = chains[over][-2] if len(chains[over]) > 1 else 0
        return over

    by_field = defaultdict(list)
    for steps, number, name, what in said:
        by_field[name, what].append((steps, number))
    states = {}

    def stated_of(one, what):
        if (one, what) not in states:
            out = set()
            for steps, number in by_field.get((label[one], what), ()):
                at = holder(one)
                for name in steps:
                    at = None if at is None else holder(at) if name == "_parent" else 0 if name == "_root" else classes.get((at, name))
                if at is not None and (at, number) in classes:
                    out.add(classes[at, number])
            states[one, what] = out
        return states[one, what]

    alone = {}

    def under(one, depth):
        """The one field of a class in each field of that depth, if there is one only."""
        if (one, depth) not in alone:
            index, several = {}, False
            for at, (where, _, _) in enumerate(found.fields[one]):
                several |= where[: depth + 1] in index
                index[where[: depth + 1]] = at
            alone[one, depth] = None if several else index
        return alone[one, depth]

    rows = []
    for number, met in found.numbers.items():
        values = [value for _, value, _, _ in met]
        near = np.array([min(max(value, NEVER + 1), 2**62) for value in values], np.int64)
        out = []
        for one, occurrences in found.fields.items():
            shared = 0
            while shared < min(len(chains[number]), len(chains[one])) and chains[number][shared] == chains[one][shared]:
                shared += 1
            index = under(one, shared)
            if index is None:
                continue
            at = [index.get(where[: shared + 1], -1) for where, _, _, _ in met]
            if max(at) < 0:
                continue
            measures = np.array([occurrences[here][1] if here >= 0 else (ABSENT,) * 3 for here in at], np.int64)
            up, down = len(chains[number]) - 1 - shared, len(chains[one]) - 1 - shared
            place = "holds it" if down < 0 else "beside" if up == down == 0 else "elsewhere"
            step = 0
            if place == "beside":
                first = next(here for here in range(len(at)) if at[here] >= 0)
                step = occurrences[at[first]][2] - met[first][3]
                step = min(step, 3) if step > 0 else -1
            for column, what in enumerate(MEASURES):
                applies = measures[:, column] != ABSENT
                if applies.any():
                    out.append(dict(
                        field=label[one], path=path[one], what=what, place=place, up=up, down=down, step=step, kind=found.kinds[one],
                        stated=number in stated_of(one, what), holds=bool(np.array_equal(measures[applies, column], near[applies])), applies=applies))
        if out:
            in_first = np.array([where[0] == met[0][0][0] for where, _, _, _ in met])
            rows.append(dict(number=label[number], path=path[number], bytes=met[0][2], values=values, in_first=in_first, K=len(out), claims=out))
    return rows


def first_values(found):
    """How many classes of numbers begin with each value."""
    return Counter(met[0][1] for met in found.numbers.values())


def law_of_values(everywhere, own):
    """The chance of a value that a number did not take yet, for `lab.bits_learnt`:
    half by the code of whole numbers, half by the share of the classes of
    numbers of the other types that begin with it. `everywhere` counts the
    first values of all the types, `own` those of the type that is read."""
    others = sum(everywhere.values()) - sum(own.values())
    return lambda value: 0.5 * 2.0 ** -lab.bits_whole(value) + (0.5 * (everywhere[value] - own[value]) / others if others else 0.0)
