//! How what is wrong is said: where it is, and what it is.

use std::fmt;

/// Something wrong in a library, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The description it is in, by its index in the library.
    pub file: usize,
    /// Where in the description, from its top.
    pub at: Vec<Step>,
    pub wrong: Wrong,
}

impl Fault {
    /// Where it is, as a path of keys: `/types/header/seq/0/if`.
    pub fn path(&self) -> String {
        written(&self.at)
    }

    /// Whether the library means something all the same: it is told and
    /// refuses nothing.
    pub fn is_warning(&self) -> bool {
        matches!(
            self.wrong,
            Wrong::NoSuchEncoding(_) | Wrong::EncodingName { .. } | Wrong::BetterName { .. }
        )
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let warning = if self.is_warning() { "warning: " } else { "" };
        write!(f, "{}: {warning}{}", self.path(), self.wrong)
    }
}

/// One step on the way to a fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// A key of the language.
    Key(&'static str),
    /// What a description names: a type, an instance, an enum.
    Name(String),
    /// An item of a list.
    Item(usize),
    /// A case of a switch or a value of an enum, by its place among the
    /// others, and as it is shown.
    Entry(usize, String),
}

/// Steps as a path. The path of nothing is `/`.
pub(super) fn written(steps: &[Step]) -> String {
    let mut path = String::new();
    for step in steps {
        path.push('/');
        match step {
            Step::Key(key) => path.push_str(key),
            Step::Name(name) | Step::Entry(_, name) => path.push_str(name),
            Step::Item(index) => path.push_str(&index.to_string()),
        }
    }
    if path.is_empty() {
        path.push('/');
    }
    path
}

/// What is wrong. What a value is comes as the words for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// A name that is not written as names are.
    NotAName(String),
    /// The name of another field, parameter or instance of the type, or of
    /// another value of the enum, and where that one is.
    NameTwice {
        name: String,
        first: String,
    },
    /// `_` or `_on` where it stands for nothing.
    Nothing(String),

    /// A name that is no field, parameter or instance of a type.
    NoMember {
        name: String,
        of: String,
    },
    /// Something asked of a value that has no such thing.
    NoMethod {
        name: String,
        of: String,
    },
    NoType(String),
    NoEnum(String),
    /// No value of the enum has this name.
    NoLabel {
        label: String,
        of: String,
    },

    /// A value that is not what its place wants.
    Wanted {
        wanted: &'static str,
        is: String,
    },
    /// What an operator is given, which it does nothing with.
    Operator {
        op: &'static str,
        wanted: &'static str,
        is: String,
    },
    /// Two values that cannot be compared.
    NotCompared {
        one: String,
        other: String,
    },
    /// Values of one enum put in order.
    NoOrder(String),
    /// Two values of which either may be the one, and that are not alike:
    /// after `?`, or in a list.
    NotAlike {
        one: String,
        other: String,
    },
    /// Something asked with what it does not take.
    Given {
        name: String,
        of: String,
        wanted: &'static str,
        given: String,
    },
    /// The name of an encoding that is worked out.
    EncodingNotWritten(String),
    /// The size of what is not always as long.
    NoSize(String),

    /// A type given more or fewer values than it has parameters.
    Count {
        wanted: usize,
        given: usize,
    },
    /// A value given for a parameter that takes another kind.
    Param {
        name: String,
        wanted: String,
        is: String,
    },

    /// A number of several bytes, and nothing says their order.
    NoByteOrder,
    /// A string, and nothing says its encoding.
    NoEncoding,
    /// An enum on what is not a whole number.
    EnumOf(String),
    /// `valid/in-enum` on a field with no enum.
    InNoEnum,

    /// More values worked out from each other than are followed, or an
    /// expression that nests deeper than the stored form keeps.
    TooDeep,

    /// No encoding is known by this name.
    NoSuchEncoding(String),
    /// Another name of an encoding than the one it is usually given.
    EncodingName {
        name: String,
        usual: &'static str,
    },
    /// A name that does not say what its value is for: the size of a field,
    /// or how many times it is read.
    BetterName {
        name: String,
        better: String,
        why: &'static str,
        field: String,
    },
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Wrong::NotAName(name) => write!(
                f,
                "`{name}` is not a name: a small letter, then small letters, digits and `_`"
            ),
            Wrong::NameTwice { name, first } => {
                write!(f, "`{name}` is already the name of {first}")
            }
            Wrong::Nothing(name) => write!(f, "`{name}` stands for nothing here"),
            Wrong::NoMember { name, of } => {
                write!(f, "`{name}` is no field, parameter or instance of {of}")
            }
            Wrong::NoMethod { name, of } => write!(f, "there is no `{name}` of {of}"),
            Wrong::NoType(name) => write!(f, "no type has the name `{name}`"),
            Wrong::NoEnum(name) => write!(f, "no enum has the name `{name}`"),
            Wrong::NoLabel { label, of } => {
                write!(f, "no value of the enum `{of}` has the name `{label}`")
            }
            Wrong::Wanted { wanted, is } => write!(f, "{wanted} is wanted, and this is {is}"),
            Wrong::Operator { op, wanted, is } => {
                write!(f, "`{op}` takes {wanted}, and is given {is}")
            }
            Wrong::NotCompared { one, other } => {
                write!(f, "{one} is not compared with {other}")
            }
            Wrong::NoOrder(name) => write!(
                f,
                "two values of the enum `{name}` are equal or not, and in no order"
            ),
            Wrong::NotAlike { one, other } => {
                write!(f, "{one} or {other}: a value is of one kind")
            }
            Wrong::Given {
                name,
                of,
                wanted,
                given,
            } => write!(f, "`{name}` of {of} takes {wanted}, and is given {given}"),
            Wrong::EncodingNotWritten(name) => write!(
                f,
                "`{name}` takes the name of an encoding as it is written, not worked out"
            ),
            Wrong::NoSize(what) => {
                write!(f, "no size is known for {what} before a file is read")
            }
            Wrong::Count { wanted, given } => {
                write!(f, "the type has {wanted} parameters, and is given {given}")
            }
            Wrong::Param { name, wanted, is } => {
                write!(
                    f,
                    "the parameter `{name}` takes {wanted}, and is given {is}"
                )
            }
            Wrong::NoByteOrder => write!(f, "nothing says the byte order of this number"),
            Wrong::NoEncoding => write!(f, "nothing says the encoding of this string"),
            Wrong::EnumOf(is) => {
                write!(f, "an enum names whole numbers, and this is {is}")
            }
            Wrong::InNoEnum => write!(f, "the field has no enum for its value to be in"),
            Wrong::TooDeep => write!(f, "this goes through more levels than are followed"),
            Wrong::NoSuchEncoding(name) => write!(f, "no encoding is known by the name `{name}`"),
            Wrong::EncodingName { name, usual } => {
                write!(f, "the encoding `{name}` is usually named `{usual}`")
            }
            Wrong::BetterName {
                name,
                better,
                why,
                field,
            } => write!(
                f,
                "`{name}` is {why} `{field}`, which the name `{better}` would say"
            ),
        }
    }
}
