//! Compiled units that a program carries: taken up where the processor has
//! what they were made for, and compiled everywhere else.

use super::store::{Dir, counts};
use super::*;
use crate::machine;
use crate::pack::{Pack, Packing, WANTED, made_for};
use crate::store::Found;
use crate::tier::taking;
use cranelift_codegen::isa::TargetIsa;
use trame_testing::drawn::drawn;
use trame_testing::plans;

/// A pack of these plans, all of whose units are in it.
fn pack_for(features: &[&str], plans: &[&Plan]) -> &'static [u8] {
    let packing = Packing::for_features(features).unwrap();
    for plan in plans {
        assert_eq!(packing.add(plan).unwrap(), 0);
    }
    packing.bytes().leak()
}

fn pack(plans: &[&Plan]) -> &'static [u8] {
    pack_for(WANTED, plans)
}

/// The features that this processor has, or those it has not.
fn features(has: bool) -> Vec<&'static str> {
    let flags = machine().unwrap().isa_flags().into_iter();
    let these = flags.filter(|flag| flag.as_bool() == Some(has));
    these.map(|flag| flag.name).collect()
}

#[test]
fn the_known_plans_are_taken_from_a_pack_and_not_compiled() {
    let plans = known_plans().map(|(plan, _)| plan);
    let packing = Packing::new().unwrap();
    assert!(packing.is_empty());
    for plan in &plans {
        assert_eq!(packing.add(plan).unwrap(), 0);
    }
    let units = Units::new().with_pack(packing.bytes().leak());
    for (plan, _) in known_plans() {
        let program = units.compile(&plan).unwrap();
        for (index, sample) in SAMPLES.iter().enumerate() {
            let what = || format!("{} from a pack, on sample {index}", plan.rules[0].name);
            agree(&plan, &program, sample, &what);
        }
    }
    assert_eq!(units.counts(), counts(0, packing.len() as u64, 0, 0));
    assert_eq!(units.len(), packing.len());
    // What is not in it is compiled.
    units.compile(&one(0, lit(b"not in the pack"))).unwrap();
    assert_eq!(units.counts(), counts(1, packing.len() as u64, 0, 0));
}

#[tag(drawn)]
#[test]
fn a_plan_drawn_gives_the_same_from_a_pack() {
    let functions = plans::functions();
    drawn(150, 500, |c| {
        let inputs = [(); 3].map(|()| plans::input(c));
        let plan = plans::plan(c);
        let units = Units::new().with_pack(pack(&[&plan]));
        let program = units.compile(&plan).unwrap();
        let program = program.with_functions(functions.clone());
        assert_eq!(units.counts().compiled, 0, "{plan:?}");
        for input in inputs {
            let most = 5000;
            let expected = run_with(&plan, &input, most, &functions).0;
            let (mut spans, mut streams) = (Vec::new(), Vec::new());
            let found = program
                .run_bounded(&input, &mut spans, &mut streams, most)
                .0;
            let found = found.map(|end| {
                end.map(|end| Parsed {
                    end,
                    spans,
                    streams,
                })
            });
            assert_eq!(found, expected, "{input:?}\n{plan:?}");
        }
    });
}

/// Code is never run on a processor that lacks a feature it was made for.
#[test]
fn a_processor_that_lacks_a_feature_takes_nothing() {
    let plan = one(0, field(0, bytes(ByteSet::of(b"ax"))));
    let key = plan.rules[0].unit().key;
    let here = machine().unwrap();
    let taken = |pack, host: &dyn TargetIsa| Pack::open(pack, host).map(|pack| pack.has(&key));
    let had = features(true);
    for (at, feature) in had.iter().enumerate() {
        let pack = pack_for(&[feature], &[&plan]);
        assert_eq!(taken(pack, here.as_ref()), Some(true), "{feature}");
        // One that has all the others and not this one, and one that has
        // this one alone.
        let others: Vec<&str> = [&had[..at], &had[at + 1..]].concat();
        let lacks = made_for(here.as_ref(), &others).unwrap();
        assert_eq!(taken(pack, lacks.as_ref()), None, "{feature}");
        let has = made_for(here.as_ref(), &[feature]).unwrap();
        assert_eq!(taken(pack, has.as_ref()), Some(true), "{feature}");
    }
    // This one, for a pack made for more than it has: it compiles.
    for feature in features(false) {
        let units = Units::new().with_pack(pack_for(&[feature], &[&plan]));
        let program = units.compile(&plan).unwrap();
        assert_eq!(units.counts(), counts(1, 0, 0, 0), "{feature}");
        agree(&plan, &program, b"xaab", &|| feature.to_string());
    }
    // A feature that nobody knows is one that no processor has.
    let whole = pack(&[&plan]);
    let line = whole.iter().position(|byte| *byte == b'\n').unwrap() + 1;
    let (before, after) = (&whole[..line], &whole[line + 8..]);
    assert_eq!(taken(whole, here.as_ref()), Some(true));
    let unknown = [before, &7u64.to_le_bytes(), b"has_not", after].concat();
    assert!(taken(unknown.leak(), here.as_ref()).is_none());
}

/// What this crate makes runs on every processor of its kind, and a program
/// built for tests makes the same as one that is not.
#[test]
fn a_pack_asks_for_no_feature() {
    let bare = made_for(machine().unwrap().as_ref(), &[]).unwrap();
    assert!(!bare.flags().enable_verifier());
    let plan = known::jpeg();
    let packing = Packing::new().unwrap();
    assert_eq!(packing.add(&plan).unwrap(), 0);
    let pack = Pack::open(packing.bytes().leak(), bare.as_ref()).unwrap();
    assert!(plan.rules.iter().all(|rule| pack.has(&rule.unit().key)));
}

#[test]
fn a_pack_cut_or_changed_anywhere_gives_no_other_code() {
    let plan = one(0, field(0, bytes(ByteSet::of(b"ax"))));
    let key = plan.rules[0].unit().key;
    let whole = pack(&[&plan]);
    let host = machine().unwrap().as_ref();
    let found = |bytes: Vec<u8>| {
        let pack = Pack::open(bytes.leak(), host);
        pack.map_or(Found::Nothing, |pack| pack.get(&key))
    };
    assert!(matches!(found(whole.to_vec()), Found::Code(_)));
    for len in 0..whole.len() {
        let found = found(whole[..len].to_vec());
        assert!(!matches!(found, Found::Code(_)), "{len} bytes");
    }
    for at in 0..whole.len() {
        for bit in [1, 0x80] {
            let mut spoilt = whole.to_vec();
            spoilt[at] ^= bit;
            let found = found(spoilt);
            assert!(!matches!(found, Found::Code(_)), "byte {at}");
        }
    }
    // The unit is compiled, and right.
    let mut spoilt = whole.to_vec();
    *spoilt.last_mut().unwrap() ^= 1;
    let cut = |len: usize| whole[..len].to_vec();
    for (bytes, damaged) in [(spoilt, 1), (cut(100), 1), (cut(50), 0), (cut(0), 0)] {
        let units = Units::new().with_pack(bytes.leak());
        let program = units.compile(&plan).unwrap();
        assert_eq!(units.counts(), counts(1, 0, damaged, 0));
        agree(&plan, &program, b"xaab", &|| "damaged".into());
    }
}

/// The table says where an entry is: a length or a place past any other
/// is damage too.
#[test]
fn a_table_that_leads_nowhere_is_damage() {
    let plan = one(0, end());
    let key = plan.rules[0].unit().key;
    let whole = pack(&[&plan]);
    let host = machine().unwrap().as_ref();
    let line = Pack::open(whole, host).unwrap();
    assert!(matches!(line.get(&key), Found::Code(_)));
    let table = b"trame pack of units 1\n".len() + 8 + WANTED.join("\n").len() + 8;
    for at in [table + 32, table + 40] {
        let mut spoilt = whole.to_vec();
        spoilt[at..at + 8].fill(0xff);
        let pack = Pack::open(spoilt.leak(), host).unwrap();
        assert_eq!(pack.get(&key), Found::Damaged);
    }
}

#[test]
fn the_same_units_make_the_same_pack() {
    let (json, yaml, png) = (known::json(), known::yaml(), known::png());
    let first = pack(&[&json, &yaml, &png]);
    assert_eq!(first, pack(&[&png, &json, &yaml, &json]));
    // A unit that two plans have is there once.
    let mut both = one(0, lit(b"another plan"));
    both.rules.push(json.rules[0].clone());
    both.rules[1].body = lit(b"shared");
    let mut other = both.clone();
    other.rules[0].body = lit(b"one more plan");
    let packing = Packing::new().unwrap();
    packing.add(&both).unwrap();
    packing.add(&other).unwrap();
    assert_eq!(packing.len(), 3);
}

#[test]
fn a_pack_goes_beside_a_store() {
    let (dir, json) = (Dir::new(), known::json());
    let packed = pack(&[&json]);
    let units = dir.units().with_pack(packed);
    // What is in it costs a plan that waits as little as from the store.
    let count = json.rules.len() as u32;
    assert_eq!(units.cost(&json).unwrap(), taking() * count);
    units.compile(&json).unwrap();
    assert_eq!(units.counts(), counts(0, u64::from(count), 0, 0));
    // Nothing is written of what was not compiled.
    assert!(dir.files().is_empty());
    units.compile(&known::png()).unwrap();
    assert_eq!(dir.files().len() as u64, units.counts().compiled);
    // What the pack has not is taken from the store.
    let units = dir.units().with_pack(packed);
    units.compile(&known::png()).unwrap();
    assert_eq!(units.counts().compiled, 0);
}
