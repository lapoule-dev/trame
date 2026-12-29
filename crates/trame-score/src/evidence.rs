//! The evidence that files give for a description, and for each thing that
//! it says.
//!
//! # The evidence of a description
//!
//! Under the code of what a description allows
//! ([`Structure`](crate::Structure)), the files seen take `free_bits` where
//! bytes with no structure take 8 bits each. The description is chosen with
//! the files in sight, among all those that can be written, and is paid by
//! its own bits. Its **evidence** is what is left:
//!
//! ```text
//! evidence_bits = determined_bits - description_bits
//! ```
//!
//! It is the logarithm of how unlikely the files are, were their bytes
//! drawn with no structure: every value as likely, whatever the lengths of
//! the files. The chance that some description then has an evidence of `k`
//! bits or more on them is at most `2^-k`, for any number of files and
//! whatever was tried to find it. "It cannot be chance" is that bound, and
//! no other number is made of it.
//!
//! The proof is the no-hypercompression inequality (Grünwald and Roos 2019,
//! eq. 27; Bloem and de Rooij 2020, eq. 1). Bytes with no structure give
//! every set of files of these lengths the chance `2^-(8 * bytes)`. A
//! description `D` gives the sets that it reads `free(D)` bits, and these
//! sets share one at most: `2^-free(D)` add up to one at most over them
//! (Kraft, which the tests of the code hold by enumeration). The bits of
//! the descriptions are the lengths of a prefix code
//! ([`description_bits`]): `2^-description_bits(D)` add up to one at most
//! over all of them. So the sum over `D` of `2^evidence(D)` has a mean of
//! one at most under bytes with no structure, and by the inequality of
//! Markov it is `2^k` or more with a chance of `2^-k` at most. The evidence
//! of one description is the logarithm of one term of that sum.
//!
//! Two things are needed, and tests hold both: the bits of a description
//! are those of a prefix code, and bytes with no structure are a code that
//! wastes nothing, 8 bits a byte, the lengths of the files being given on
//! both sides.
//!
//! # What the bound does not say
//!
//! What is unlikely is that bytes with no structure look so: bytes each of
//! which is any of 256, whatever the others are, in its file and in the
//! other files. A large evidence says that the files are not that, and no
//! more: it does not say that the description is the right one (Bloem and
//! de Rooij 2018). It is not made smaller by any of these, which each have
//! to be looked at apart:
//!
//! - **Files that are copies of one another.** Two copies of one file of a
//!   hundred bytes drawn at random give 767 bits to the description that
//!   says these hundred bytes, and ten copies 7167. The copies are what is
//!   not chance: the format has nothing in it. The versions of one file and
//!   files that one program wrote on one day are the same, in part. Count
//!   one of them.
//! - **Bytes that are not all as likely.** A thousand letters drawn at
//!   random give 3230 bits to the description that says that each is from
//!   `a` to `z`. So do any text, zeros in a row, and small numbers in a
//!   table: that these bytes are few is true, and it is not a field. The
//!   second evidence is against the bytes that the files are made of
//!   ([`crate::background`]), and these have none of it.
//! - **One construction chosen among many places.** What is paid for one
//!   thing that is said is what is said, not where. When `P` places were
//!   tried, take `log2 P` off its evidence. The evidence of the whole
//!   description needs nothing off: it pays for its places.
//! - **Files that were chosen after a look.** The bound is for files that
//!   were there before any description of them. Files that are taken because
//!   a description reads them, or left out because it does not, are chosen
//!   by it: [`Partial`](crate::Partial) pays which ones, and whoever sorts
//!   them by hand does not.
//! - **Files kept out that were looked at.** Their evidence takes nothing
//!   off for the description, since it was chosen without them. When one of
//!   several descriptions is kept because of what these files said, it was
//!   not.
//! - **Two evidences.** One larger than another is no chance that the first
//!   description is the better one. Two that are far apart say that one
//!   gives a shorter message than the other, by so many bits.
//!
//! # A description that says less and shows more
//!
//! A description that reads all the files that another one reads, and more,
//! says less, and in most cases determines less. It may determine more
//! where the other one refuses a byte **late**: what is counted at a byte is
//! what the run goes on with, and a run that needs another byte to see that
//! this one was wrong goes on with it ([`crate::next`]).
//!
//! The smallest case is a number of two bytes that is 255 at most, the first
//! byte being the high one, in a repetition of as many as are there. The
//! first byte has to be 0. The check is made when both bytes are there, so
//! any first byte is counted as one that may come, and the number
//! determines nothing.
//! A byte that is 0 or 1 and then any byte says less: it reads all these
//! files, and as many again. It determines 7 bits.
//!
//! The bound holds there as elsewhere. What it needs is that the files that
//! a description reads share one **at most**, and those of a description
//! that refuses late share less: some of what it says is not counted, and
//! nothing is counted that it does not say. Such a description has less
//! evidence than it could, never more. Outside of alternatives, and of
//! repetitions of as many as are there, a number is taken whole, and all
//! that is said of it is counted.
//!
//! # The null, and files that disobey
//!
//! The null written as a description says nothing and pays to say so: its
//! evidence is the opposite of its bits. A file that disobeys makes the
//! description impossible ([`Impossible`](crate::Impossible)): it has no
//! score then, and no evidence.
//!
//! # Files that are left out
//!
//! A score over the files that are read ([`Partial`](crate::Partial))
//! leaves out those that are not. Which these are is told by the files
//! themselves: a description that says that the first byte is 0 reads some
//! twenty files of 5000 drawn with no structure, and determines 8 bits of
//! each of them. So which files are read is paid as well, and the evidence
//! of the description, and that of each thing that it says, are less by it:
//!
//! ```text
//! which_bits = log2(N + 1) + log2 C(N, n)
//! ```
//!
//! where `n` files of `N` are read. It is the length of a prefix code over
//! the sets of files: how many are read, any number from none to all, and
//! which among the sets of so many. The bound is the same: over a set of
//! files, those that a description reads share one at most, so
//! `2^determined`, counted as nothing where a file of the set is not read,
//! has a mean of one at most on bytes with no structure; the sum over the
//! sets of `2^(determined - which_bits)` too, and the files that are read
//! are one term of it. It is paid when every file is read, since that is one
//! of the sets: such a score has `log2(N + 1)` bits less than that of a
//! search, for which a description that leaves a file out has no score.
//!
//! # Files kept out
//!
//! A description is not chosen with the files kept out in sight, so its
//! bits are not taken from what it determines of them. It need not read
//! them all: which ones it reads is paid, as above. The evidence of the
//! files kept out is what the description determines of those that it
//! reads, less `which_bits`, and the bound is the same.
//!
//! # The evidence of one thing said
//!
//! A [`Construction`] is one thing that a description says of the bytes of
//! a field, and that it would read the same files without, and more: a
//! `contents`, a `valid`. Its evidence is against the description that
//! says all the rest and not this, the next weaker one ([`without`]):
//! Bloem and de Rooij (2018) credit one pattern by coding everything else
//! exactly as the null does.
//!
//! - `determined_bits`: the bits that the weaker description leaves free
//!   and this one does not, over every place where the field is found, in
//!   one file as from file to file. `views` counts these places and
//!   `files` the files that have one: the support. `view_bits` is what one
//!   place gives.
//! - `stated_bits`: what saying it costs, the bytes being cut the same
//!   way, **when it is said alone**. For a `valid`, the bits that the count
//!   of a description gives to it with all that it names: the values of an
//!   enum, or what a name after a dot is, are in it whole, whether or not
//!   something else names them too. In the count of the description they
//!   are paid once, by the first that names them; were they left out here
//!   for that, two fields that name one enum would each be ahead of what
//!   they say, by values that neither pays.
//!   For a constant, 8 bits a byte: the weaker description reads bytes of
//!   the same size, and the count gives the size of bytes more bits than
//!   the length of a constant, which is not something that the constant
//!   says.
//! - `evidence_bits = determined_bits - stated_bits`, less `which_bits`
//!   where files may be left out.
//!
//! In a text, the bytes of a field may tell where it ends, or which
//! alternative was taken: without what is said there, more could come next
//! at other places too. What is counted for a construction is what its own
//! bytes cost against what they would cost as plain bytes, and the rest
//! shows in the evidence of the whole description only. What is said by a
//! piece of a text that has no name is there only as well.
//!
//! Each place that obeys adds exactly what the construction determines
//! there, and the statement is paid once: the evidence is linear in the
//! views, those of one file as those of many.
//!
//! Under the weaker description, where the bytes of the field are free,
//! the chance that something said at that place has `k` bits of evidence
//! or more is `2^-k` at most. The things that can be said at one place
//! share one: `2^-stated_bits` add up to one at most over every `valid`,
//! since the count is a prefix code, and over the constants of one length,
//! which are `2^(8 * length)`. Then Markov, as above. A search that tries
//! every place of a description has as many chances as places: the
//! evidence that holds whatever was tried is that of the whole
//! description, which pays for every place.
//!
//! One file alone gives evidence when the statement is shorter than what
//! it determines there: a small number in a wide field, an equality with
//! the size of the file. It is evidence by the same bound, and it is all
//! that one file gives. A constant gives none in one file: it is said byte
//! for byte.
//!
//! What another thing already implies has no evidence of its own. A
//! `valid` that allows every value of its type determines nothing, and
//! neither does a `valid` that gives again the bytes of a constant, nor
//! the constant beside it: the weaker description still says it. The
//! evidence is then the opposite of the statement.
//!
//! The bits determined by the constructions add up to those of the
//! description, less those of the numbers that size what follows them
//! ([`fit`](crate::fit)), when no two say the same thing. The statements do
//! not add up to its bits: a description also pays to cut the bytes into
//! fields, and pays once what several of them share, which each of them
//! states here. With `which_bits` taken once, the evidence of the whole is
//! so the sum of those of its constructions, more what the sizes determine
//! and what is stated more than once, less the bits that say none of them.
//! The sum of the entries is never a figure of the whole: that is its own
//! entry.

use std::collections::HashMap;

use serde::Serialize;
use trame_core::expr::Expr;
use trame_core::hash::Hash;
use trame_core::lower::Lowered;
use trame_core::model::hash::Hashes;
use trame_core::model::tree::Tree;
use trame_core::model::{Attr, Extent, InstanceBody, Library, Size, Text, What};

use crate::description::valid_bits;
use crate::rules::{Pay, Said, Says, Stated, Unscored};

/// One thing that a description says of the bytes of a field, and what
/// the files seen show for it: see the module.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Construction {
    /// The field, as [`Field::path`](crate::Field::path) without what its
    /// type was handed.
    pub path: String,
    /// What is said: `contents` or `valid`.
    pub what: &'static str,
    /// In how many files the field was found, and how many times in all:
    /// every one obeys, or there is no score.
    pub files: u64,
    pub views: u64,
    /// The bits that the description determines and that it would not
    /// without this.
    pub determined_bits: f64,
    /// What one view determines: `determined_bits / views`.
    pub view_bits: f64,
    /// What saying it costs.
    pub stated_bits: f64,
    /// `determined_bits - stated_bits`, less the bits that say which files
    /// are read ([`Structure::which_bits`](crate::Structure::which_bits)).
    pub evidence_bits: f64,
    /// `determined_bits` against the background of the files
    /// ([`Background::determined_bits`](crate::Background::determined_bits)),
    /// by the estimate as it was when it came there. It is what the
    /// description without what is said here would determine less, exactly
    /// where the values of all numbers are coded in the order in which they
    /// are read, and nearly where the run of the file asks for some first.
    pub background_bits: f64,
}

/// Where a description says something, as the walk of the files needs it.
pub(crate) struct Place {
    pub path: String,
    pub says: Says,
    /// The fields of the plan that it is about, and what each would pay
    /// were it not said.
    pub fields: Vec<(usize, Pay)>,
    pub stated_bits: f64,
}

/// How often the fields of a place were found.
#[derive(Clone, Copy, Default)]
pub(crate) struct Support {
    pub views: u64,
    pub files: u64,
    /// The last file where one was found, counted from one.
    pub last: usize,
}

impl Support {
    /// Counts a view in a file, which is counted from one.
    pub(crate) fn add(&mut self, file: usize) {
        self.views += 1;
        if self.last != file {
            self.last = file;
            self.files += 1;
        }
    }
}

/// Every place where a description says something of the bytes of a field,
/// in the order of its types and of their fields.
pub(crate) fn places(
    library: &Library,
    said: &Said,
    lowered: &Lowered,
) -> Result<Vec<Place>, Unscored> {
    if said.stated.is_empty() {
        return Ok(Vec::new());
    }
    let fields = said.stated.iter().map(|(_, one)| (one.ty, one.attr));
    let valid = valid_bits(library, &fields.collect::<Vec<_>>());
    let place = |((path, stated), valid): (&(String, Stated), f64)| {
        let stated_bits = match (stated.says, &stated.attr.what) {
            (Says::Contents, What::Magic(bytes)) => 8.0 * bytes.len() as f64,
            _ => valid,
        };
        Ok(Place {
            path: path.clone(),
            says: stated.says,
            fields: said.without(lowered, path, stated.says)?,
            stated_bits,
        })
    };
    let places = said.stated.iter().zip(valid).map(place);
    // What the plan has no field for, as a piece of text without a name, is
    // seen in the evidence of the whole description only.
    let shown = |place: &Result<Place, Unscored>| match place {
        Ok(place) => !place.fields.is_empty(),
        Err(_) => true,
    };
    places.filter(shown).collect()
}

/// What the files show for each place: the bits of each field of the plan
/// that the description leaves free, and those that it would leave free
/// without what is said there; and the bits that are `known` against the
/// background of the files by what is said there alone. So many bits say
/// which files it reads.
pub(crate) fn constructions(
    places: &[Place],
    support: &[Support],
    which_bits: f64,
    free: impl Fn(usize, Option<Pay>) -> f64,
    known: impl Fn(usize, &Pay) -> f64,
) -> Vec<Construction> {
    let construction = |(place, support): (&Place, &Support)| {
        let fields = place.fields.iter();
        let determined: f64 = fields
            .map(|(field, without)| free(*field, Some(*without)) - free(*field, None))
            .sum();
        Construction {
            path: place.path.clone(),
            what: place.says.name(),
            files: support.files,
            views: support.views,
            determined_bits: determined,
            view_bits: match support.views {
                0 => 0.0,
                views => determined / views as f64,
            },
            stated_bits: place.stated_bits,
            evidence_bits: determined - place.stated_bits - which_bits,
            background_bits: {
                let fields = place.fields.iter();
                fields.map(|(field, without)| known(*field, without)).sum()
            },
        }
    };
    let mut all: Vec<Construction> = places.iter().zip(support).map(construction).collect();
    // The most evidence first; the order of the description where two have
    // as much.
    all.sort_by(|one, other| other.evidence_bits.total_cmp(&one.evidence_bits));
    all
}

/// The description that says all that this one says but one thing of a
/// field: the next weaker one. `path` is the field
/// ([`Construction::path`]) and `what` is `contents` or `valid`
/// ([`Construction::what`]). Without its `valid`, a field is read as it
/// was; without its `contents`, it is bytes of the same size. None when
/// the description does not say this of that field.
pub fn without(library: &Library, path: &str, what: &str) -> Option<Library> {
    let said = Said::of(library).ok()?;
    let is = |(at, stated): &&(String, Stated)| at == path && stated.says.name() == what;
    let (_, stated) = said.stated.iter().find(is)?;
    weaker(library, &Tree::new(library), stated)
}

/// The description without one thing that it says. A composite that says
/// one thing less has another hash, which is put where it is used.
fn weaker(library: &Library, tree: &Tree, stated: &Stated) -> Option<Library> {
    let mut weaker = library.clone();
    let attr = attr_mut(&mut weaker, tree, stated.ty, &stated.place)?;
    match (stated.says, &attr.what) {
        (Says::Valid, _) => attr.valid = None,
        (Says::Contents, What::Magic(bytes)) => {
            let size = Size::Bytes(Expr::Int(bytes.len() as i128));
            attr.extent = Some(Extent::Sized {
                size,
                terminator: None,
                pad_right: None,
            });
            attr.what = What::Bytes;
        }
        (Says::Contents, _) => return None,
    }
    named_again(&mut weaker, tree);
    Some(weaker)
}

/// Puts the hash that each composite of a library has where it is used,
/// when some of them have changed since `before`, where they were used by
/// the hash that they had. One that uses another changes with it: none uses
/// itself, so there is an end, after as many rounds as there are
/// descriptions at most.
fn named_again(library: &mut Library, before: &Tree) {
    let hashes = |tree: &Tree| -> Vec<Hash> {
        let hashes = Hashes::of(tree);
        tree.roots().iter().map(|&root| hashes.get(root)).collect()
    };
    if library.roots.len() < 2 {
        return;
    }
    let mut used_by = hashes(before);
    for _ in 0..library.roots.len() {
        let now = hashes(&Tree::new(library));
        // The first of a hash is the one that is used by it.
        let mut changed = HashMap::new();
        for (old, new) in used_by.iter().zip(&now) {
            changed.entry(*old).or_insert(*new);
        }
        changed.retain(|old, new| old != new);
        if changed.is_empty() {
            return;
        }
        used_by = now;
        for root in &mut library.roots {
            let mut types = vec![root];
            while let Some(ty) = types.pop() {
                for attr in &mut ty.seq {
                    named_as(&mut attr.what, &changed);
                }
                for instance in &mut ty.instances {
                    if let InstanceBody::Read { attr, .. } = &mut instance.body {
                        named_as(&mut attr.what, &changed);
                    }
                }
                types.extend(&mut ty.types);
            }
        }
    }
}

/// The same for what a field is, and for what it holds.
fn named_as(what: &mut What, changed: &HashMap<Hash, Hash>) {
    match what {
        What::Composite { hash, types, .. } => {
            if let Some(new) = changed.get(hash) {
                *hash = *new;
            }
            types.iter_mut().for_each(|one| named_as(one, changed));
        }
        What::Switch(switch) => {
            let cases = switch.cases.iter_mut();
            cases.for_each(|(_, one)| named_as(one, changed));
        }
        What::Text(Text::Choice(alternatives)) => {
            let alternatives = alternatives.iter_mut();
            alternatives.for_each(|one| named_as(&mut one.what, changed));
        }
        What::Text(Text::Ahead(one) | Text::Not(one)) => named_as(one, changed),
        What::Text(Text::Run { .. })
        | What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::Number(_)
        | What::Bits { .. }
        | What::User { .. }
        | What::TypeParam(_)
        | What::Opaque => {}
    }
}

/// A field of a library, by the type that holds it in the tree of the
/// same library and by its place there ([`Stated::place`]).
fn attr_mut<'a>(
    library: &'a mut Library,
    tree: &Tree,
    ty: usize,
    place: &[usize],
) -> Option<&'a mut Attr> {
    // The names of the types from the one that holds the field up to the
    // first of its description.
    let nodes = tree.nodes();
    let mut names = Vec::new();
    let mut at = ty;
    while let Some(parent) = nodes.get(at)?.parent {
        names.push(nodes[at].ty.id.as_str());
        at = parent;
    }
    let mut found = library.roots.get_mut(nodes[at].file)?;
    for name in names.iter().rev() {
        found = found.types.iter_mut().find(|one| one.id == *name)?;
    }
    let (first, inwards) = place.split_first()?;
    let mut attr = found.seq.get_mut(*first)?;
    for place in inwards {
        let What::Text(Text::Choice(alternatives)) = &mut attr.what else {
            return None;
        };
        attr = alternatives.get_mut(*place)?;
    }
    Some(attr)
}
