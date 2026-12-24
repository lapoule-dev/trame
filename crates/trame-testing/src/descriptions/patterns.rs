//! The patterns that what is drawn is made of, the simplest first.
//!
//! A mark in one stands for something more to draw: `@i` for an integer,
//! `@f` for a condition, `@r` for a float, `@t` for a text, `@b` for bytes,
//! `@e` for a value of an enum, `@n` for a number that is small, `@s` for
//! what says where bytes end, `@k` for a type of integer, `@w` for a number
//! of bits and `@c` for an encoding.

/// What the value of an expression is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Int,
    Flag,
    Text,
    Bytes,
    Float,
    Enum,
}

impl Sort {
    pub const ALL: [Sort; 6] = [
        Sort::Int,
        Sort::Flag,
        Sort::Text,
        Sort::Bytes,
        Sort::Float,
        Sort::Enum,
    ];

    /// What needs no other expression.
    pub(super) fn constants(self) -> &'static [&'static str] {
        match self {
            Sort::Int => &[
                "0",
                "1",
                "2",
                "3",
                "7",
                "255",
                "256",
                "65536",
                "4294967296",
                "0x7fffffffffffffff",
                "0x8000000000000000",
                "0xffffffffffffffff",
            ],
            Sort::Flag => &["true", "false", "_io.eof"],
            Sort::Text => &["\"\"", "\"a\"", "\"ab\"", "\"1\""],
            Sort::Bytes => &["[0]", "[1, 2]", "[255, 0, 97]"],
            Sort::Float => &["0.0", "1.5", "-2.25", "1e10"],
            Sort::Enum => &["kinds::none", "kinds::some", "kinds::last"],
        }
    }

    /// What is made of other expressions. Another could follow each of them:
    /// it is between parentheses, or ends with its own.
    pub(super) fn made(self) -> &'static [&'static str] {
        match self {
            Sort::Int => &[
                "(@i + @i)",
                "(@i - @i)",
                "(@i * @i)",
                "(@i / @i)",
                "(@i % @i)",
                "(@i & @i)",
                "(@i | @i)",
                "(@i ^ @i)",
                "(@i << @i)",
                "(@i >> @i)",
                "(-@i)",
                "(~@i)",
                "(@f ? @i : @i)",
                "@t.length",
                "@b.length",
                "@f.to_i",
                "@e.to_i",
                "@r.to_i",
                "@t.to_i",
                "@t.to_i(16)",
                "@t.to_i(2)",
                "f\"{@i}\".to_i",
                "@i.as<@k>",
                "[@i, @i][@f.to_i]",
                "[@i, @i].max",
                "[@i, @i].min",
                "[@i, @i, @i].last",
                "sizeof<@k>",
                "@b[@n]",
                "@b.first",
                "@b.last",
                "@b.min",
                "@b.max",
                "@b.index_of(@i)",
                "_io.size",
                "_io.pos",
            ],
            Sort::Flag => &[
                "(@i == @i)",
                "(@i != @i)",
                "(@i < @i)",
                "(@i <= @i)",
                "(@i > @i)",
                "(@i >= @i)",
                "(@t == @t)",
                "(@t != @t)",
                "(@t < @t)",
                "(@t >= @t)",
                "(@b == @b)",
                "(@b != @b)",
                "(@b == [@n, @n])",
                "(@b > @b)",
                "(@b <= @b)",
                "(@r == @r)",
                "(@r != @r)",
                "(@r < @r)",
                "(@r >= @r)",
                "([@i, @i] == [@i, @i])",
                "([@i, @r] < [@r, @i])",
                "(@e == @e)",
                "(@e != @e)",
                "(@f == @f)",
                "(@f != @f)",
                "(@f and @f)",
                "(@f or @f)",
                "(not @f)",
                "(@f ? @f : @f)",
            ],
            Sort::Text => &[
                "(@t + @t)",
                "@t.reverse",
                "@i.to_s",
                "@t.substring(0, @n)",
                "@t.substring(@n, @t.length)",
                "@b.to_s(\"@c\")",
                "[@t, @t][@n & 1]",
                "[@t, @t].min",
                "@t.as<str>",
                "f\"{@t}b{@i}\"",
                "(@f ? @t : @t)",
            ],
            Sort::Bytes => &[
                "(@f ? @b : @b)",
                "[@n, @n].as<bytes>",
                "@t.to_b(\"@c\")",
                "[@b, @b][@n & 1]",
                "[@b, @b].max",
                "@b.as<bytes>",
            ],
            Sort::Float => &[
                "(@r + @r)",
                "(@r - @r)",
                "(@r * @r)",
                "(@r / @r)",
                "(@i * @r)",
                "(@f ? @r : @r)",
                "[@r, @r][@n & 1]",
                "[@r, @i].max",
            ],
            Sort::Enum => &["(@f ? @e : @e)"],
        }
    }

    /// How a parameter that is one may be declared, and what follows its name
    /// where it is asked for.
    pub(super) fn handed(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Sort::Int => &[("type: s8", ""), ("type: u8", "")],
            Sort::Flag => &[("type: bool", "")],
            Sort::Text => &[("type: str", ""), ("type: any", ".as<str>")],
            Sort::Bytes => &[("type: bytes", ""), ("doc: bytes", "")],
            Sort::Float => &[("type: f8", "")],
            Sort::Enum => &[("type: u1", "")],
        }
    }
}

/// How one element of an array is taken.
pub(super) const TAKEN: &[&str] = &["[0]", "[@n]", ".first", ".last", "[1]"];

/// Encodings of every form: of one byte, of several, and that write a
/// character in several ways.
pub(super) const ENCODINGS: &[&str] = &[
    "UTF-8",
    "ASCII",
    "UTF-16LE",
    "IBM437",
    "ISO-8859-1",
    "UTF-16BE",
    "UTF-32LE",
    "Shift_JIS",
];

/// What is read that is no structure, and what its value is.
pub(super) const READ: &[(&str, Sort)] = &[
    ("type: u1", Sort::Int),
    ("type: @k", Sort::Int),
    ("type: @k", Sort::Int),
    ("type: b@w", Sort::Int),
    ("type: b1", Sort::Flag),
    ("type: str, @s", Sort::Text),
    ("type: str, @s", Sort::Text),
    ("type: strz", Sort::Text),
    ("type: strz, encoding: @c", Sort::Text),
    ("type: str, @s, encoding: @c", Sort::Text),
    ("@s", Sort::Bytes),
    ("@s", Sort::Bytes),
    ("type: u1, enum: kinds", Sort::Enum),
    ("type: f4", Sort::Float),
    ("type: f8be", Sort::Float),
    ("contents: [0]", Sort::Bytes),
    ("size: '@n', process: 'xor(@i & 255)'", Sort::Bytes),
    ("size: '@n', process: 'xor([1, 254])'", Sort::Bytes),
    ("@s, process: 'xor(@b)'", Sort::Bytes),
    ("size: '@n', process: rol(3)", Sort::Bytes),
    ("size: '@n', process: ror(5)", Sort::Bytes),
    (
        "type: {switch-on: '@i', cases: {0: u1, 1: u2be, _: s4}}",
        Sort::Int,
    ),
    (
        "type: {switch-on: '@t', cases: {'\"a\"': u1, '\"\"': u2be, _: s4}}",
        Sort::Int,
    ),
    (
        "type: {switch-on: '@t', cases: {'@t': u1, _: s2}}",
        Sort::Int,
    ),
    (
        "type: {switch-on: '@b', cases: {'@b': u1, _: s2}}",
        Sort::Int,
    ),
    (
        "type: {switch-on: '@e', cases: {kinds::none: u1, _: s2}}",
        Sort::Int,
    ),
];

/// Where bytes end.
pub(super) const SIZED: &[&str] = &[
    "size: '@n'",
    "size: '@n'",
    "size: '@n'",
    "size: '@n', terminator: 0",
    "size: '@n', pad-right: 0",
    "terminator: 0",
    "terminator: 0, include: true",
    "terminator: 1, consume: false",
    "terminator: 0, eos-error: false",
    "size-eos: true",
];

/// What is checked of a value of this sort.
pub(super) fn checks(sort: Sort) -> &'static [&'static str] {
    match sort {
        Sort::Int => &[
            "{expr: '_ != @i'}",
            "{expr: '@f or _ > 3'}",
            "{max: '@i'}",
            "{min: '@i'}",
            "{min: '-@i', max: '@i'}",
            "{any-of: ['_io.pos', 0, 1, '@i']}",
            "'@i'",
        ],
        Sort::Text => &[
            "{expr: '_ != @t'}",
            "{min: '@t'}",
            "{max: '@t'}",
            "{any-of: ['\"\"', '\"a\"', '@t']}",
            "'@t'",
        ],
        Sort::Bytes => &[
            "{expr: '_ != @b'}",
            "{min: '@b'}",
            "{max: '@b'}",
            "'@b'",
            "{any-of: ['[0]', '[]', '[255, 0, 97]', '[97, 98]']}",
        ],
        Sort::Float => &["{expr: '_ != @r'}", "{max: '@r'}", "{min: '@r'}"],
        Sort::Enum => &["{in-enum: true}", "{expr: '_ != @e'}", "'@e'"],
        Sort::Flag => &["{expr: '_ == _'}", "'@f'"],
    }
}

/// A structure whose type is chosen: `#` stands for how it is called.
pub(super) const CHOSEN: &[&str] = &[
    "{switch-on: '@i', cases: {0: #, _: #}}",
    "{switch-on: '@i & 1', cases: {0: #, 1: u2}}",
    "{switch-on: '@t', cases: {'\"a\"': u1, _: #}}",
    "{switch-on: '@e', cases: {kinds::some: s2be, _: #}}",
    "{switch-on: '@f', cases: {true: #, false: u1}}",
];

/// The bytes that are drawn most: what ends a range or a string, and the
/// characters of what is written in descriptions.
pub(super) const BYTES: &[u8] = b"\0\x01\x0212ab\xff\x7f\x80";
