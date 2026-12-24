//! What a composite gives a type as a value: a number of eight bytes
//! without a sign is that number to the type, and not the negative one of
//! the same 64 bits.

use trame_core::expr::parse;
use trame_core::lower::lower;
use trame_core::model::{
    Attr, Endian, Extent, Library, Number, Param, Size, Type, ValueType, What,
};
use trame_core::plan;
use trame_core::prim::{Order, Prim};

/// How many bytes a type takes that is given this argument through a
/// composite: one when its parameter, a number of this type, is more than
/// 5, and two otherwise. Nothing when there is no match.
fn taken(param: &str, arg: &str) -> Option<usize> {
    let field = |what| Attr {
        id: Some("one".into()),
        ..Attr::new(what)
    };
    let said = Attr {
        extent: Some(Extent::Sized {
            size: Size::Bytes(parse("p > 5 ? 1 : 2").unwrap()),
            terminator: None,
            pad_right: None,
        }),
        ..field(What::Bytes)
    };
    let number = Number::Exact(Prim::from_name(param).unwrap());
    let part = Type {
        id: "part".into(),
        params: vec![Param {
            id: "p".into(),
            ty: Some(ValueType::Number(number)),
            enum_name: None,
        }],
        seq: vec![said],
        ..Type::default()
    };
    let holder = Type {
        id: "holder".into(),
        endian: Some(Endian::Fixed(Order::Little)),
        type_params: vec!["of".into()],
        seq: vec![field(What::TypeParam("of".into()))],
        ..Type::default()
    };
    let mut library = Library::alone(Type::default());
    let hash = library.define(holder);
    let given = What::User {
        path: vec!["part".into()],
        args: vec![parse(arg).unwrap()],
    };
    library.roots[0] = Type {
        id: "t".into(),
        seq: vec![field(What::Composite {
            hash,
            args: Vec::new(),
            types: vec![given],
        })],
        types: vec![part],
        ..Type::default()
    };
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let parsed = plan::run(&lowered.plan, &[0; 2]).unwrap();
    parsed.map(|parsed| parsed.end)
}

#[test]
fn a_composite_gives_a_number_as_it_is_written() {
    assert_eq!(taken("u8le", "18446744073709551615"), Some(1));
    assert_eq!(taken("u8le", "9223372036854775808"), Some(1));
    assert_eq!(taken("u8le", "5"), Some(2));
    assert_eq!(taken("s8le", "-1"), Some(2));
    // A type that does not hold the number it is given.
    assert_eq!(taken("u8le", "-1"), None);
    assert_eq!(taken("s8le", "18446744073709551615"), None);
}
