//! The graph of the formats: from any file down to each of them.
//!
//! Its nodes are sets of files, and an arrow goes from one to another that
//! is inside it: the arrows were each proven ([`prove`]), so there is no
//! cycle, and what a format reads, all that is above it reads.
//!
//! What stands between any file and the formats is computed and not chosen:
//! what formats have in common, two by two, then what that has in common,
//! until nothing new comes. Of those that hold the same formats, one stays,
//! the one that says most.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::common::common;
use super::form::{Form, Item, Width};
use super::proof::prove;

/// How many forms may be computed: past it, the graph is not made.
const MAX_FORMS: usize = 20_000;

/// A set of files, and the formats that are in it.
#[derive(Clone, Debug)]
pub struct Node {
    pub form: Form,
    /// The formats whose form is this one or is inside it.
    pub holds: BTreeSet<usize>,
    /// Those whose form is this very one.
    pub exact: Vec<usize>,
    /// The nodes right above: none for any file, the first node.
    pub parents: Vec<usize>,
}

/// The nodes, the most general first.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    /// How many forms were computed before those that say no more than
    /// another were left out.
    pub computed: usize,
}

/// How much a form says: its bytes first, then its lengths and counts.
pub fn weight(items: &[Item]) -> u64 {
    let one = |item: &Item| match item {
        Item::Gap(Width::Any) => 0,
        Item::Gap(_) | Item::Num { .. } => 1,
        Item::Seek(_) => 5,
        Item::Lit(bytes) => 8 * bytes.len() as u64,
        Item::Term(_) => 8,
        Item::Sized { body, .. } | Item::Rep { body, .. } => 10 + weight(body),
        Item::Opt(body) => weight(body) / 2,
        Item::Choice(all) => all.iter().map(|one| weight(one)).min().unwrap_or(0),
    };
    items.iter().map(one).sum()
}

/// The graph of these forms. `None` when what they have in common does not
/// end within the bound.
pub fn graph(formats: &[Form]) -> Option<Graph> {
    let mut forms: Vec<Form> = vec![Form::anything()];
    let mut seen: HashSet<Form> = forms.iter().cloned().collect();
    for form in formats {
        if seen.insert(form.clone()) {
            forms.push(form.clone());
        }
    }
    let mut at = 1;
    while at < forms.len() {
        for before in 1..at {
            if let Some(form) = common(&forms[at], &forms[before])
                && seen.insert(form.clone())
            {
                forms.push(form);
            }
        }
        if forms.len() > MAX_FORMS {
            return None;
        }
        at += 1;
    }
    let computed = forms.len();
    let holds = |form: &Form| -> BTreeSet<usize> {
        let held = formats.iter().enumerate();
        held.filter(|(_, held)| covers(form, held))
            .map(|(i, _)| i)
            .collect()
    };
    // Of those that hold the same formats, the one that says most. The form
    // of a format always stays.
    let own: HashSet<&Form> = formats.iter().collect();
    let mut kept: BTreeMap<BTreeSet<usize>, Form> = BTreeMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    let node = |form: Form, holds| Node {
        exact: (0..formats.len()).filter(|&i| formats[i] == form).collect(),
        parents: Vec::new(),
        form,
        holds,
    };
    for form in forms {
        let held = holds(&form);
        if own.contains(&form) || form.is_anything() {
            nodes.push(node(form, held));
            continue;
        }
        let more = |a: &Form, b: &Form| {
            let said = |form: &Form| form.sequences().map(|one| weight(one)).sum::<u64>();
            let key = |form: &Form| (said(form), 256 - form.bytes.len());
            covers(b, a) && !covers(a, b) || !covers(a, b) && key(a) > key(b)
        };
        match kept.get_mut(&held) {
            Some(before) if more(&form, before) => *before = form,
            Some(_) => {}
            None => {
                kept.insert(held, form);
            }
        }
    }
    for (held, form) in kept {
        // One format alone, or as many as a format that holds them all.
        let said = nodes.iter().any(|node| node.holds == held);
        if held.len() > 1 && !said {
            nodes.push(node(form, held));
        }
    }
    let mut inside: Vec<Vec<bool>> = nodes
        .iter()
        .map(|p| nodes.iter().map(|c| covers(&p.form, &c.form)).collect())
        .collect();
    // Two proofs that follow each other are one, which the search may not have
    // found by itself.
    for through in 0..nodes.len() {
        let below = inside[through].clone();
        for row in &mut inside {
            if row[through] {
                row.iter_mut()
                    .zip(&below)
                    .for_each(|(one, &more)| *one |= more);
            }
        }
    }
    let is_above = |p: usize, c: usize| p != c && inside[p][c] && !inside[c][p];
    let above: Vec<BTreeSet<usize>> = (0..nodes.len())
        .map(|c| (0..nodes.len()).filter(|&p| is_above(p, c)).collect())
        .collect();
    // What is above another has less above it.
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    let key = |&at: &usize| (above[at].len(), Reverse(nodes[at].holds.len()), at);
    order.sort_by_key(key);
    let mut place = vec![0; order.len()];
    order
        .iter()
        .enumerate()
        .for_each(|(to, &at)| place[at] = to);
    let nodes = order
        .iter()
        .map(|&c| {
            // Not one that is above another of them.
            let near = |p: &&usize| !above[c].iter().any(|q| above[*q].contains(p));
            let mut parents: Vec<usize> = above[c].iter().filter(near).map(|&p| place[p]).collect();
            parents.sort_unstable();
            let node = nodes[c].clone();
            Node { parents, ..node }
        })
        .collect();
    Some(Graph { nodes, computed })
}

fn covers(outer: &Form, inner: &Form) -> bool {
    prove(outer, inner).is_some()
}
