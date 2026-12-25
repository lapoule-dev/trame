//! Plans compiled on several threads.

use std::collections::HashSet;
use std::num::NonZero;

use super::*;

#[test]
fn a_plan_is_compiled_the_same_on_any_number_of_threads() {
    let mut plans: Vec<(Plan, &[u8])> = known_plans().into();
    let drawn = trame_testing::plans::fixed(40);
    plans.extend(drawn.into_iter().map(|plan| (plan, &b"abc"[..])));
    for threads in [1, 2, 3, 40] {
        let units = Units::new().side_by_side(NonZero::new(threads).unwrap());
        let mut met = HashSet::new();
        for (plan, input) in &plans {
            let program = units.compile(plan).unwrap();
            // Each unit once, however many rules it is and in however many
            // plans.
            met.extend(plan.units().iter().map(|unit| unit.key));
            assert_eq!(units.counts().compiled, met.len() as u64);
            assert_eq!(units.len(), met.len());
            let what = || format!("{threads} threads: {}", plan.rules[0].name);
            agree(plan, &program, input, &what);
        }
    }
}

/// A plan compiled by several threads at once, each on several.
#[test]
fn a_plan_is_compiled_by_all_at_once() {
    let (plan, input) = known_plans()
        .into_iter()
        .max_by_key(|(plan, _)| plan.rules.len())
        .unwrap();
    assert!(plan.rules.len() > 5, "{}", plan.rules.len());
    let units = Units::new().side_by_side(NonZero::new(3).unwrap());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let program = units.compile(&plan).unwrap();
                agree(&plan, &program, input, &|| plan.rules[0].name.clone());
            });
        }
    });
    let keys: HashSet<Hash> = plan.units().iter().map(|unit| unit.key).collect();
    assert_eq!(units.len(), keys.len());
}
