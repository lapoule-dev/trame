//! Lists of numbers that are one field of a file.

use trame_core::contents::Column;
use trame_core::expr::Value;
use trame_core::prim::Kind;
use trame_core::write::List;

use super::*;

/// The numbers of a list that take their eight bytes, or fewer, each way that
/// matters: any of them, those at the ends, and floats that are no number.
fn drawn_bytes(c: &mut Choices, size: usize, count: usize) -> Vec<u8> {
    let nan = |c: &mut Choices| match size {
        4 => 0x7fc0_0000_u32
            .wrapping_add(c.pick(&[0, 1]))
            .to_be_bytes()
            .to_vec(),
        _ => vec![0x7f, 0xf8, 0, 0, 0, 0, 0, c.pick(&[0, 1])],
    };
    let one = |_| match c.below(5) {
        0 => vec![0; size],
        1 if size >= 4 => nan(c),
        _ => (0..size).map(|_| c.byte()).collect(),
    };
    (0..count).flat_map(one).collect()
}

/// Whether two values are the same number.
fn is_same(one: &Put, two: &Put) -> bool {
    match (one, two) {
        (Put::Float(one), Put::Float(two)) => one == two || one.is_nan() && two.is_nan(),
        _ => one == two,
    }
}

/// What is told of a number.
fn told(one: &Put) -> String {
    match one {
        Put::Int(number) => number.to_string(),
        Put::Float(number) => format!("{number:?}"),
        _ => panic!("{one:?} is no number"),
    }
}

/// Lists of numbers are looked at all at once: what is told of the first one
/// that is another is what each says by itself.
#[tag(drawn)]
#[test]
fn the_first_number_that_is_another_is_told() {
    let (same, others) = (Cell::new(0), Cell::new(0));
    drawn(300, 120, |c| {
        let prim = c.pick(Prim::ALL);
        let (name, size) = (prim.name(), prim.size());
        let both = Both::new(&format!(
            "{{meta: {{id: t}}, seq: [{{id: held, type: held, repeat: expr, repeat-expr: 2}}], \
             types: {{held: {{seq: [{{id: n, type: u1}}, \
             {{id: all, type: {name}, repeat: expr, repeat-expr: n}}]}}}}}}"
        ));
        let mut input = Vec::new();
        for _ in 0..2 {
            let count = c.below(9);
            input.push(count as u8);
            input.extend(drawn_bytes(c, size, count));
        }
        let parsed = plan::run(&both.lowered.plan, &input).unwrap().unwrap();
        let read = contents::contents(&both.lowered, &parsed, &input).unwrap();
        let data = Put::from(read.root());
        let made = both.writer().make(&data, None).unwrap();

        // One number in the place of another, or none.
        let mut given = data.clone();
        let mut wanted = None;
        let (list, nth) = (c.below(2), c.below(9));
        let by = match prim.kind() == Kind::Float {
            true => c.pick(&[Put::Float(0.0), Put::Float(-0.0), Put::Float(f64::NAN)].each_ref()),
            false => c.pick(&[&Put::Int(0), &Put::Int(1), &Put::Int(i128::MAX)]),
        };
        let mut at = 0;
        all(&mut given, &mut |one| {
            if let Put::List(numbers) = one
                && matches!(numbers.first(), None | Some(Put::Int(_) | Put::Float(_)))
            {
                if let Some(one) = (at == list).then(|| numbers.get_mut(nth)).flatten() {
                    let is = std::mem::replace(one, by.clone());
                    let path = format!("held[{list}].all[{nth}]");
                    wanted = (!is_same(&is, by)).then(|| (path, told(by), told(&is)));
                }
                at += 1;
            }
        });
        let other = made.same(&given, read.root());
        let other = other.err().map(|one| (one.path, one.given, one.is));
        let what = format!("{name}: {input:?}\n{given:?}");
        assert_eq!(other, wanted, "{what}");
        let count = if wanted.is_some() { &others } else { &same };
        count.set(count.get() + 1);
    });
    assert!(same.get() > 30 && others.get() > 100, "{same:?} {others:?}");
}

/// The numbers that bytes are, each by itself.
fn one_by_one(prim: Prim, bytes: &[u8]) -> Vec<Put> {
    let one = |bytes: &[u8]| match prim.value(prim.read(bytes).unwrap()) {
        Value::Int(number) => Put::Int(number),
        Value::Float(number) => Put::Float(number),
        other => panic!("{other:?} is no number"),
    };
    bytes.chunks(prim.size()).map(one).collect()
}

/// A list of numbers in every way that it is kept: those of a column, or one
/// by one. The numbers are `Put::Word`s of digits when a text gives them.
fn kept(c: &mut Choices, most: usize) -> [List; 2] {
    let count = c.below(most + 1);
    match c.one_in(3) {
        false => {
            let prim = c.pick(Prim::ALL);
            let bytes = drawn_bytes(c, prim.size(), count);
            let column = Column::new(prim, &bytes);
            [List::of_numbers(column), one_by_one(prim, &bytes).into()]
        }
        true => {
            let bits = c.pick(&[8, 16, 32, 63]);
            let one = |_| {
                let bytes = drawn_bytes(c, 8, 1);
                i64::from_le_bytes(bytes.try_into().unwrap()) >> (64 - bits)
            };
            let numbers: Vec<i64> = (0..count).map(one).collect();
            let words = numbers.iter().map(|one| Put::Word(one.to_string()));
            [List::of_digits(&numbers), words.collect()]
        }
    }
}

/// Two lists that are to be the same: a float that is no number is not the
/// same as itself.
fn told_alike(one: &List, two: &List) -> bool {
    format!("{one:?}") == format!("{two:?}")
}

/// Numbers that are kept together are the list of each of them, whatever is
/// asked of it and done to it.
#[tag(drawn)]
#[test]
fn a_list_is_the_same_however_it_is_kept() {
    drawn(400, 60, |c| {
        let [together, alone] = kept(c, 6);
        let what = format!("{alone:?}");
        assert!(together.is_numbers() && !alone.is_numbers());
        assert_eq!(together.len(), alone.len(), "{what}");
        let has_nan = alone.iter().any(|one| one != one);
        assert_eq!(together == alone, !has_nan, "{what}");
        assert_eq!(together == together.clone(), !has_nan, "{what}");
        assert!(told_alike(&together, &alone), "{what}\n{together:?}");
        let [other, other_alone] = kept(c, 6);
        assert_eq!(together == other, alone == other_alone, "{what} {other:?}");

        // A number is not the text of its digits.
        let (number, digits) = ([c.byte() >> 1], c.pick(&[0, 1]));
        let digits = List::of_digits(&[i64::from(number[0] ^ digits)]);
        let number = List::of_numbers(Column::new(Prim::S8, &number));
        assert_ne!(number, digits);

        let (mut one, mut two) = (together.clone(), alone.clone());
        let at = c.below(alone.len() + 1);
        let by = c.pick(&[&Put::Null, &Put::Int(1)]);
        let change = c.below(6);
        for list in [&mut one, &mut two] {
            match change {
                0 => list.push(by.clone()),
                1 => _ = list.pop(),
                2 => list.insert(at, by.clone()),
                3 if at < list.len() => _ = list.remove(at),
                4 => list.splice(at.., [by.clone(), by.clone()]),
                _ => list.iter_mut().for_each(|one| *one = by.clone()),
            }
        }
        assert!(told_alike(&one, &two), "{what}, {change}: {one:?} {two:?}");
    });
}

/// Numbers are written all at once, whatever keeps them: as each is by
/// itself, in a structure of its own, or refused where one is.
#[tag(drawn)]
#[test]
fn a_column_is_written_as_each_of_its_numbers() {
    let of = |prim: &Prim| {
        let name = prim.name();
        let list = format!("type: {name}, repeat: expr, repeat-expr: n");
        // The number of the last says whether there is one more: it is asked
        // of a list that has not been looked at one by one.
        let last = "{id: last, type: u1, if: 'n > 0 and IT != 0'}";
        let file = |list: &str, it: &str| {
            Both::new(&format!(
                "{{meta: {{id: t, endian: be}}, seq: [{{id: n, type: u1}}, {{id: all, {list}}}, {}], \
                 types: {{one: {{seq: [{{id: x, type: {name}}}]}}}}}}",
                last.replace("IT", it)
            ))
        };
        let each = file(&list.replace(name, "one"), "all[n - 1].x");
        (file(&list, "all[n - 1]"), each)
    };
    let types: Vec<(Both, Both)> = Prim::ALL.iter().map(of).collect();
    let (made, refused) = (Cell::new(0), Cell::new(0));
    drawn(1500, 60, |c| {
        let [together, alone] = kept(c, 6);
        let nth = c.below(types.len());
        let (all, each) = &types[nth];
        let what = format!("{:?}: {alone:?}", Prim::ALL[nth]);
        let more = c.below(2);
        let file = |list: List| {
            let count = Put::Int(alone.len() as i128);
            let last = ("last", Put::Int(7));
            let all = [("n", count), ("all", Put::List(list)), last];
            map(&all[..2 + more])
        };
        let one = |one: &Put| map(&[("x", one.clone())]);
        let wanted = bytes(each, &file(alone.iter().map(one).collect()));
        let is = all.made(&file(together), None);
        let one_by_one = all.made(&file(alone.clone()), None);
        // Why there is none is told in the same words.
        let why =
            |made: &Result<Made, Box<Unmade>>| made.as_ref().err().map(|why| why.refused.clone());
        assert_eq!(why(&is), why(&one_by_one), "{what}");
        assert_eq!(is.ok().map(|made| made.written.bytes), wanted, "{what}");
        assert_eq!(
            one_by_one.ok().map(|made| made.written.bytes),
            wanted,
            "{what}"
        );
        let count = if wanted.is_some() { &made } else { &refused };
        count.set(count.get() + 1);
    });
    assert!(
        made.get() > 300 && refused.get() > 300,
        "{made:?} {refused:?}"
    );
}

/// What comes close to a column and is none is written one number after the
/// other, from the same list.
#[test]
fn a_list_that_is_no_column_is_written_too() {
    let numbers: Vec<u8> = [1_u16, 2, 258]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
    let list = Put::List(List::of_numbers(Column::new(Prim::U16Le, &numbers)));
    let words = Put::List(List::of_digits(&[1, 2, 258]));
    let plain = Some(&[0, 1, 0, 2, 1, 2][..]);
    let floats: Vec<u8> = [1_f32, 2., 258.]
        .into_iter()
        .flat_map(f32::to_be_bytes)
        .collect();
    let cases: [(&str, Option<&[u8]>); 11] = [
        ("type: u2", plain),
        ("type: u2, enum: e", plain),
        ("type: u2, valid: {min: 1}", plain),
        ("type: u2, if: 'true'", plain),
        ("type: {switch-on: 1, cases: {1: u2}}", plain),
        ("type: {switch-on: 2, cases: {1: u2}}", None),
        ("type: b16", plain),
        ("type: b12", Some(&[0, 0x10, 0x02, 0x10, 0x20])),
        ("type: u1", None),
        ("type: f4", Some(&floats)),
        ("size: 2", None),
    ];
    for (of, wanted) in cases {
        let both = Both::new(&format!(
            "{{meta: {{id: t, endian: be}}, enums: {{e: {{1: one}}}}, \
             seq: [{{id: a, {of}, repeat: expr, repeat-expr: 3}}]}}"
        ));
        for list in [&list, &words] {
            let made = bytes(&both, &map(&[("a", list.clone())]));
            assert_eq!(made.as_deref(), wanted, "{of}: {list:?}");
        }
    }
}
