//! What the lowering gives, stored and read back.

use std::cell::Cell;

use trame_core::hash::Hash;
use trame_core::lower::stored::{Refused, parse, to_bytes};
use trame_core::lower::{Field, Lowered, Reading, lower};
use trame_core::model::known;
use trame_core::plan::{MAX_NESTING, Num, NumOp, Op, Plan, Rule};
use trame_testing::descriptions::{description, file};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{library, lowered};
use trame_testing::plans::{fixed, plan};
use trame_testing::tag;
use trame_testing::threads::on_an_ordinary_stack;

/// A plan with nothing said of its fields but that they are there.
fn of(plan: Plan) -> Lowered {
    let field = |name: &String| Field {
        name: name.clone(),
        reading: Reading::Structure,
        names: None,
        instance: None,
        unexplained: false,
    };
    Lowered {
        fields: plan.fields.iter().map(field).collect(),
        plan,
        enums: Vec::new(),
        unread: Vec::new(),
        why_unread: Vec::new(),
        gathered: Default::default(),
    }
}

/// The stored form with this in place of what it holds, and its own hash.
fn forged(change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let whole = to_bytes(&of(nested(1)));
    let mut content = whole[..whole.len() - 32].to_vec();
    change(&mut content);
    let checksum = Hash::of(&content);
    [&content[..], checksum.bytes()].concat()
}

/// A plan whose operations nest so deep.
fn nested(deep: usize) -> Plan {
    let around = |body, _| Op::Ahead(Box::new(body));
    let body = (1..deep).fold(Op::End, around);
    Plan {
        rules: vec![Rule {
            name: "r".into(),
            params: 0,
            slots: 0,
            body,
            gives: Vec::new(),
        }],
        fields: Vec::new(),
    }
}

#[tag(drawn)]
#[test]
fn a_description_drawn_is_the_same_once_stored_and_read_back() {
    let (all, stored) = (Cell::new(0), Cell::new(0));
    drawn(300, 800, |choices| {
        let input = file(choices, 80);
        let source = description(choices);
        all.set(all.get() + 1);
        let Ok(lowered) = lower(&library(&source)) else {
            return;
        };
        let read = parse(&to_bytes(&lowered)).unwrap_or_else(|why| panic!("{why}\n{source}"));
        assert_eq!(read, lowered, "{input:?}\n{source}");
        stored.set(stored.get() + 1);
    });
    assert!(stored.get() * 10 > all.get() * 7, "{stored:?} of {all:?}");
}

#[tag(drawn)]
#[test]
fn a_plan_of_any_operation_is_the_same_once_stored_and_read_back() {
    drawn(500, 200, |choices| {
        let lowered = of(plan(choices));
        assert_eq!(parse(&to_bytes(&lowered)), Ok(lowered));
    });
}

/// What each field is, in every way that a field is read.
#[test]
fn a_syntax_is_the_same_once_stored_and_read_back() {
    for library in [known::json(), known::yaml(), known::lines()] {
        let lowered = lower(&library).unwrap();
        assert_eq!(parse(&to_bytes(&lowered)), Ok(lowered));
    }
}

/// Another writing under the same version line would be read as something
/// else: when this changes, so does the line.
#[test]
fn the_writing_is_the_one_of_this_version() {
    let mut all: Vec<u8> = fixed(200)
        .into_iter()
        .flat_map(|plan| to_bytes(&of(plan)))
        .collect();
    for library in [known::json(), known::yaml(), known::lines()] {
        all.extend(to_bytes(&lower(&library).unwrap()));
    }
    let source = "
meta: {id: t, endian: le, encoding: KOI8-R}
seq:
  - {id: a, type: b3}
  - {id: b, type: u1, enum: e}
  - {id: c, type: f4be, repeat: expr, repeat-expr: 2}
  - {id: d, type: strz, size: 4, pad-right: 32}
  - {id: e, size: 2, process: zlib}
instances:
  f: {pos: a * 2, type: s2, if: b == e::one}
  g: {value: 'c[0] + 1.5'}
  h: {pos: 0, size: 1, -opaque: true}
enums: {e: {1: one}}
";
    all.extend(to_bytes(&lowered(source)));
    assert_eq!(
        Hash::of(&all).to_string(),
        "7de53edcbcce2f21c70b2819a5cc1b518d800d51ac03a6ebdc1c41efb087d575"
    );
}

#[test]
fn bytes_cut_short_or_changed_are_refused() {
    let stored = to_bytes(&lowered(
        "meta: {id: t}\nseq: [{id: a, type: u1, enum: e}]\nenums: {e: {1: one}}",
    ));
    assert!(parse(&stored).is_ok());
    for len in 0..stored.len() {
        let refused = parse(&stored[..len]);
        assert!(
            matches!(refused, Err(Refused::Version | Refused::Damaged)),
            "{len}: {refused:?}"
        );
    }
    for at in 0..stored.len() {
        let mut spoilt = stored.clone();
        spoilt[at] ^= 0x10;
        let wanted = match at < b"trame lowered 1\n".len() {
            true => Refused::Version,
            false => Refused::Damaged,
        };
        assert_eq!(parse(&spoilt), Err(wanted), "{at}");
    }
    let more = [&stored[..], b"\0"].concat();
    assert_eq!(parse(&more), Err(Refused::Damaged));
}

/// Whoever writes the hash too can write what no lowering gives.
#[test]
fn what_no_lowering_gives_is_refused_under_a_right_hash() {
    assert!(parse(&forged(|_| {})).is_ok());
    let wrong: [fn(&mut Vec<u8>); 3] = [
        |content| content.push(0),
        |content| content.truncate(content.len() - 1),
        |content| content.truncate(b"trame lowered 1\n".len()),
    ];
    for change in wrong {
        assert_eq!(parse(&forged(change)), Err(Refused::Content));
    }
    let good = lowered(
        "meta: {id: t}\nseq: [{id: a, type: u1, enum: e, repeat: expr, repeat-expr: 3}]\nenums: {e: {1: one}}",
    );
    let changed = |change: fn(&mut Lowered)| {
        let mut lowered = good.clone();
        change(&mut lowered);
        parse(&to_bytes(&lowered)).map(drop)
    };
    assert_eq!(changed(|_| {}), Ok(()));
    let wrong: [fn(&mut Lowered); 4] = [
        |lowered| lowered.enums.clear(),
        |lowered| lowered.fields.truncate(1),
        |lowered| {
            lowered.fields[0].reading = Reading::Column {
                of: trame_core::prim::Prim::U8,
                each: 99,
            }
        },
        |lowered| {
            lowered.gathered.insert(Some(99), Default::default());
        },
    ];
    for change in wrong {
        assert_eq!(changed(change), Err(Refused::Content));
    }
}

/// As deep as a plan that runs, and no deeper, whatever nests.
#[test]
fn what_nests_has_a_bound() {
    let sum = |deep: usize| {
        let more = |a, _| Num::Bin(NumOp::Add, Box::new(a), Box::new(Num::Const(1)));
        Op::Check((1..deep).fold(Num::Const(1), more))
    };
    on_an_ordinary_stack(|| {
        let deepest = of(nested(MAX_NESTING));
        assert_eq!(deepest.plan.check(), Ok(()));
        assert_eq!(parse(&to_bytes(&deepest)), Ok(deepest));
        let too_deep = of(nested(MAX_NESTING + 1));
        assert!(too_deep.plan.check().is_err());
        assert_eq!(parse(&to_bytes(&too_deep)), Err(Refused::Content));

        let mut numbers = of(nested(1));
        numbers.plan.rules[0].body = sum(MAX_NESTING - 1);
        assert_eq!(parse(&to_bytes(&numbers)), Ok(numbers.clone()));
        numbers.plan.rules[0].body = sum(MAX_NESTING);
        assert_eq!(parse(&to_bytes(&numbers)), Err(Refused::Content));
        // One that was refused leaves nothing behind.
        numbers.plan.rules[0].body = sum(MAX_NESTING - 1);
        assert_eq!(parse(&to_bytes(&numbers)), Ok(numbers));

        // Far more than a stack holds.
        let open = Op::Ahead(Box::new(Op::End));
        let tag = postcard_tag(&open);
        let bytes = forged(|content| {
            content.pop();
            content.extend(vec![tag; 1 << 20]);
        });
        assert_eq!(parse(&bytes), Err(Refused::Content));
    });
}

/// The byte that an operation is written after.
fn postcard_tag(op: &Op) -> u8 {
    let one = |body: &Op| {
        let mut lowered = of(nested(1));
        lowered.plan.rules[0].body = body.clone();
        to_bytes(&lowered)
    };
    let (this, end) = (one(op), one(&Op::End));
    let differs = this.iter().zip(&end).position(|(a, b)| a != b);
    this[differs.unwrap()]
}
