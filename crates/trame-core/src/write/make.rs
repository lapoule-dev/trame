//! A file made from its values: the bytes, and the fields as a run finds
//! them.
//!
//! The description is followed along the values. Each value gives its bytes
//! where its field stands: after those before it, or for an instance at the
//! position that is said. A field with a size of its own, or that something
//! decodes, is a window: it is written apart, and put in what holds it once
//! all that stands in it is there.
//!
//! What is not given is worked out: a field that is always the same is what
//! it is, and a number that is not given is zero until what it says of the
//! file, a size, a number of elements or a position, says otherwise.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::beside::{Original, gaps, gathered};
use super::given::{DEEPEST, Given, Together};
use super::text::{self, Frame, Of, Types};
use super::{
    Dropped, Gap, Left, List, Put, Refused, Rest, Run, UNDER_A_SYNTAX, Undo, Unsaid, Writer, leaf,
};
use crate::computed::{At, FIRST, Known, Slot, Source, Values, most_work};
use crate::expr::{Expr, Value};
use crate::hash::Hash;
use crate::lower::trees::is_of_a_text;
use crate::lower::{Lowered, Reading, ender_width};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Extent, InstanceBody, Library, Number, Process, Repeat, Size, Terminator, What,
};
use crate::plan::{Parsed, Span, Stream};
use crate::prim::Order;

pub mod code;
mod joined;
mod layers;
mod placed;
mod unplaced;
mod window;

pub(super) use placed::{Here, placed};
pub(super) use unplaced::Waiting;
use unplaced::is_unplaced;
use window::Windows;

/// How many bytes of a file may be said by no value: the room that a size or
/// a position leaves, in the file or in what is decoded, with the padding
/// that the description fills it with, and the zeros up to the length that is
/// given for a file ([`Rest::long`]). What is given for such bytes beside the
/// values ([`Rest::left`]) leaves them said by none.
///
/// It is one count for a file. Each such byte is taken from it before it is
/// made, and a zero that a value says later is given back, once. What is left
/// when the values have made the file ([`Made::room`]) is all that
/// [`Rest::put_in`] may add to it. What comes in a file that is there
/// already ([`placed`]) has a count of its own each time.
pub(super) const ROOM: usize = 1 << 28;

/// Why so many bytes more that no value says are not made, where there is
/// `room` for fewer: how many there would be in all, which is past [`ROOM`].
pub(super) fn no_room(more: usize, room: usize) -> String {
    let all = more.saturating_sub(room).saturating_add(ROOM);
    format!("{all} bytes that no value says: a file is made with {ROOM} of them at most")
}

/// How many times a file is made to find how long it is, when positions are
/// counted from its end.
const SIZED: usize = 8;

/// The fields of a plan that a field of the description may be, by its type
/// and its place there. A type of a composite that is given others is one for
/// each list of them, after those of the description ([`uses`]).
pub(super) type Fields = HashMap<(usize, usize), Vec<u32>>;

/// A file as it is made.
pub(super) struct Made {
    pub bytes: Vec<u8>,
    pub fields: Parsed,
    /// The numbers that were not given, by their places among the fields.
    pub free: Vec<usize>,
    /// The lists that were not given and that have an element.
    pub lists: Vec<usize>,
    /// The texts: what each holds is not among the fields.
    pub texts: Vec<usize>,
    /// Where each field is among the values, when it was given.
    pub given: Vec<Option<At>>,
    /// The values that were given and that the description works out.
    pub computed: HashSet<At>,
    pub together: Together,
    pub unsaid: Option<Unsaid>,
    pub dropped: Vec<Dropped>,
    /// What no value says, when it is looked for in another file.
    pub found: Left,
    /// How many bytes that no value says may still be made, of [`ROOM`].
    pub room: usize,
}

/// Where instances are, from their start to their end, by what holds each and
/// its place there.
type Placed = HashMap<(At, usize), Range<usize>>;

/// What a file is made with, but for its values.
#[derive(Default)]
struct With<'r> {
    /// How long the file is, when that is known before it is made.
    long: Option<usize>,
    /// Where each instance was, when it was put after all the rest because
    /// its position asks how long the file is.
    placed: Placed,
    /// The bytes that decode to others, by the hash of these.
    encoded: HashMap<Hash, &'r [u8]>,
    /// What no value says, beside each.
    left: Option<&'r Left>,
    /// The file that this is looked for in.
    from: Option<(&'r [u8], &'r Parsed)>,
    /// How long some windows are at least, by their places: something is put
    /// in them once what follows them is written.
    rooms: Rooms,
}

type Rooms = HashMap<usize, usize>;

/// An instance that is read at a position.
struct Later {
    by: At,
    place: usize,
    at: Option<At>,
    holder: usize,
}

/// A field that was written, where it is in its window.
struct Node {
    window: usize,
    start: usize,
    end: usize,
    field: u32,
    /// Those that it holds.
    kids: Vec<usize>,
    holder: usize,
    at: Option<At>,
}

/// Where the next field stands.
#[derive(Clone, Copy)]
struct Cursor {
    window: usize,
    at: usize,
    /// How many bits of the byte there are taken, and from which end.
    taken: u8,
    order: Order,
}

impl Cursor {
    fn start(window: usize, at: usize) -> Cursor {
        let (taken, order) = (0, Order::Big);
        Cursor {
            window,
            at,
            taken,
            order,
        }
    }

    /// Passes the byte that bits left unfinished.
    fn align(&mut self) {
        self.at += usize::from(self.taken != 0);
        self.taken = 0;
    }

    /// The end of what stands before it.
    fn end(&self) -> usize {
        self.at + usize::from(self.taken != 0)
    }
}

/// The holder of the fields of the first structure.
const NONE: usize = usize::MAX;

struct Maker<'m, 'a> {
    writer: &'m Writer<'a>,
    /// What writes the structures, when it is code.
    run: Option<Rc<dyn code::Run + 'm>>,
    values: Values<'m, Given<'m>>,
    fields: Arc<Fields>,
    /// The types of the composites that are given others, by the name that
    /// the plan has for each, and those that structures are of.
    uses: Arc<HashMap<String, usize>>,
    used: RefCell<HashMap<At, usize>>,
    /// The types, when something in them is text, and which are nothing else.
    texts: Option<Types<'m>>,
    are_text: HashMap<usize, bool>,
    windows: Windows,
    nodes: Vec<Node>,
    /// Those of the first structure.
    first: Vec<usize>,
    free: Vec<usize>,
    lists: Vec<usize>,
    /// The texts, which are written whole.
    whole: Vec<usize>,
    computed: HashSet<At>,
    /// What holds the instances with no position of each structure.
    holders: HashMap<At, usize>,
    /// The place of the next thing that was not given.
    next: At,
    /// How many bytes that no value says may still be made, of [`ROOM`].
    room: usize,
    with: With<'m>,
    /// The instances that are put after all the rest, as in
    /// [`With::placed`].
    last: Placed,
    /// How many bytes the file has to be longer for them to stand there.
    short: usize,
    /// The windows that had to be longer, as [`With::rooms`].
    more: &'m mut Rooms,
    /// What is given beside each value, but for what was used.
    beside: HashMap<At, &'m Left>,
    dropped: Vec<Dropped>,
    original: Option<Original<'m>>,
    found: Vec<(At, Left)>,
    /// Whether structures nest deeper than they may on this stack.
    is_deep: bool,
    /// The names that lead to what is made, when it is no whole file.
    here: Option<String>,
}

/// The fields of a plan, by the fields of the description.
pub(super) fn fields_of(library: &Library, lowered: &Lowered) -> Fields {
    let tree = Tree::with_opaque(library);
    let holders = Known::holders(&tree, lowered);
    let uses = uses(library, lowered);
    let paths: HashMap<String, usize> = match uses.is_empty() {
        true => HashMap::new(),
        false => (tree.roots().iter())
            .filter(|root| !tree.nodes()[**root].ty.type_params.is_empty())
            .flat_map(|root| of_root(&tree, *root))
            .collect(),
    };
    let names = &lowered.plan.fields;
    let mut all = Fields::new();
    for (id, (field, ty)) in lowered.fields.iter().zip(holders).enumerate() {
        let used = || {
            let path = names[id].rsplit_once('/')?.0;
            Some((*uses.get(path)?, *paths.get(&ungiven(path)?)?))
        };
        let Some((key, ty)) = ty.map(|ty| (ty, ty)).or_else(used) else {
            continue;
        };
        let of = tree.nodes()[ty].ty;
        let place = match field.instance {
            Some(index) => Some(of.seq.len() + index),
            None => {
                (0..of.seq.len()).find(|place| crate::computed::is_name(of, *place, &field.name))
            }
        };
        if let Some(place) = place {
            all.entry((key, place)).or_default().push(id as u32);
        }
    }
    all
}

/// The types of the composites that are given others, by the name that the
/// plan has for each: numbers after those of the types of the library.
pub(super) fn uses(library: &Library, lowered: &Lowered) -> HashMap<String, usize> {
    let mut all = HashMap::new();
    let first = Tree::with_opaque(library).nodes().len();
    for name in &lowered.plan.fields {
        if let Some((path, _)) = name.rsplit_once('/')
            && path.contains('<')
        {
            let next = first + all.len();
            all.entry(path.to_string()).or_insert(next);
        }
    }
    all
}

/// The path of a type without what its composite is given.
fn ungiven(path: &str) -> Option<String> {
    let (start, end) = (path.find('<')?, path.rfind('>')?);
    Some(format!("{}{}", &path[..start], path.get(end + 1..)?))
}

/// The types of a description, by their paths.
fn of_root(tree: &Tree<'_>, root: usize) -> Vec<(String, usize)> {
    let (mut all, mut left) = (Vec::new(), vec![root]);
    while let Some(ty) = left.pop() {
        all.push((tree.path(ty), ty));
        left.extend(&tree.nodes()[ty].children);
    }
    all
}

/// The file of these values, with what they do not say when it is given.
///
/// It is made again when it is found, once it is there, that it had to be
/// longer, or that something in it had to be.
///
/// `code` writes the structures that it can, and leaves the others here.
pub(super) fn make(
    writer: &Writer<'_>,
    code: Option<&dyn code::Code>,
    data: &Put,
    rest: Option<&Rest>,
) -> Result<Made, Refused> {
    let writer = (writer, code);
    if let Some((rest, long)) = rest.and_then(|rest| Some((rest, rest.long?))) {
        // As long as the file was, when it still is.
        let made = make_from(writer, data, Some(rest), Some(long));
        if let Ok(made) = made
            && made.bytes.len() == long
            && made.dropped.is_empty()
            // Or it is shorter now, and what follows is of no value.
            && (rest.other.is_some() || made.unsaid.is_none())
        {
            return Ok(made);
        }
    }
    make_from(writer, data, rest, None)
}

/// What the values of a file do not say of it, but for how it is compressed:
/// `encoded` has that.
pub(super) fn left(
    writer: &Writer<'_>,
    data: &Put,
    encoded: &[(Hash, Vec<u8>)],
    (input, parsed): (&[u8], &Parsed),
) -> Result<Left, Refused> {
    let mut rooms = Rooms::new();
    for _ in 0..=DEEPEST {
        let with = || With {
            long: Some(input.len()),
            encoded: by_hash(encoded),
            from: Some((input, parsed)),
            rooms: rooms.clone(),
            ..With::default()
        };
        let mut more = Rooms::new();
        let made = once((writer, None), data, with, &mut more);
        if more.is_empty() {
            return Ok(made?.0.found);
        }
        rooms.extend(more);
    }
    Err(Refused::Endless)
}

fn by_hash(encoded: &[(Hash, Vec<u8>)]) -> HashMap<Hash, &[u8]> {
    let all = encoded.iter().map(|(of, bytes)| (*of, &bytes[..]));
    all.collect()
}

/// The same as [`make`], of a file that is this long when that is known.
fn make_from(
    writer: (&Writer<'_>, Option<&dyn code::Code>),
    data: &Put,
    rest: Option<&Rest>,
    mut long: Option<usize>,
) -> Result<Made, Refused> {
    let encoded = rest.map_or(HashMap::new(), |rest| by_hash(&rest.encoded));
    let is_said = long.is_some();
    let mut placed = HashMap::new();
    let (mut rooms, mut deep) = (Rooms::new(), 0);
    let mut again = SIZED;
    while again > 0 {
        let with = || With {
            long,
            placed: placed.clone(),
            encoded: encoded.clone(),
            left: rest.map(|rest| &rest.left),
            from: None,
            rooms: rooms.clone(),
        };
        let held = placed.values().map(|at| at.end - at.start).sum::<usize>();
        let mut more = Rooms::new();
        let made = once(writer, data, with, &mut more);
        // Each time, one that is inside those of before at most.
        if !more.is_empty() && deep < DEEPEST {
            deep += 1;
            rooms.extend(more);
            continue;
        }
        again -= 1;
        let (made, last, short) = match made {
            // They stand on others, which are at the end too.
            // A length that was given is not added to: nothing is placed
            // then. The others are those of what was made.
            Err(_) if held > 0 && again > 0 => {
                long = long.map(|long| long.saturating_add(held));
                continue;
            }
            made => made?,
        };
        let now = made.bytes.len() + short;
        // Nothing asks how long it is, or it is what was said.
        let is_settled = long.map_or(last.is_empty(), |long| now == long);
        if is_settled || is_said {
            return Ok(made);
        }
        (long, placed) = (Some(now), last);
    }
    Err(Refused::Endless)
}

/// How many levels are written on the stack there is, and the room for all
/// that there may be, on a stack of their own: one takes some 12 kB in a debug
/// build, and more when code and this take turns.
const SHALLOW: usize = 32;
const STACK: usize = 32 << 20;

/// What was made: where the instances that come after all the rest are, and
/// how many bytes the file lacks for them.
type Once = Result<(Made, Placed, usize), Refused>;

/// Makes a file. When `more` has windows, it is to be made again with these
/// rooms.
fn once<'m>(
    writer: (&'m Writer<'_>, Option<&'m dyn code::Code>),
    data: &'m Put,
    with: impl Fn() -> With<'m> + Sync,
    more: &'m mut Rooms,
) -> Once {
    let here = |more: &mut Rooms, levels| once_here(writer, data, with(), more, levels);
    with_room(data, more, here)
}

/// Makes something of these values on this stack, or on a larger one when
/// that takes more levels than are written here: `make` then gives nothing.
fn with_room<T: Send>(
    data: &Put,
    more: &mut Rooms,
    make: impl Fn(&mut Rooms, usize) -> Option<Result<T, Refused>> + Sync,
) -> Result<T, Refused> {
    if !data.nests_deeper(SHALLOW) {
        // Structures may nest deeper than the values that are given.
        if let Some(made) = make(more, SHALLOW) {
            return made;
        }
        more.clear();
    }
    std::thread::scope(|scope| {
        let whole = || make(more, DEEPEST);
        let thread = std::thread::Builder::new().stack_size(STACK);
        match thread.spawn_scoped(scope, whole) {
            Ok(thread) => {
                let made = thread.join();
                let made = made.unwrap_or_else(|why| std::panic::resume_unwind(why));
                made.expect("as deep as may be")
            }
            Err(_) => Err(Refused::Given {
                path: String::new(),
                why: "there is no room to write what nests so deep".into(),
            }),
        }
    })
}

/// The same on this stack: nothing when it takes more levels, and there may
/// be more.
fn once_here(
    (writer, code): (&Writer<'_>, Option<&dyn code::Code>),
    data: &Put,
    with: With<'_>,
    more: &mut Rooms,
    levels: usize,
) -> Option<Once> {
    let made = Maker::new(writer, data, with, more).map(|maker| Maker {
        windows: Windows::new(code.is_some()),
        run: code.map(|code| code.start()),
        ..maker
    });
    let mut maker = match made {
        Ok(maker) => maker,
        Err(why) => return Some(Err(why)),
    };
    let end = maker.whole(data, levels);
    if maker.is_deep && levels < DEEPEST {
        return None;
    }
    Some(end.and_then(|end| {
        let (last, short) = (std::mem::take(&mut maker.last), maker.short);
        Ok((maker.laid_out(end)?, last, short))
    }))
}

impl<'m, 'a> Maker<'m, 'a> {
    fn new(
        writer: &'m Writer<'a>,
        data: &'m Put,
        with: With<'m>,
        more: &'m mut Rooms,
    ) -> Result<Maker<'m, 'a>, Refused> {
        let given = Given::new(data).ok_or(Refused::Given {
            path: String::new(),
            why: format!("values nest deeper than {DEEPEST}"),
        })?;
        let count = given.how_many();
        let known = Arc::clone(&writer.known);
        let steps = most_work(count * 8, count);
        let beside = with.left.map_or(HashMap::new(), |left| given.beside(left));
        let from = with.from;
        let original =
            from.map(|(input, parsed)| Original::new(writer.lowered, input, parsed, &given));
        let (unread, library) = (&writer.lowered.unread, writer.library());
        Ok(Maker {
            writer,
            run: None,
            values: Values::new(library, known, given, unread, steps),
            fields: writer.kept.fields(library, writer.lowered),
            uses: writer.kept.uses(library, writer.lowered),
            used: RefCell::default(),
            texts: (writer.kept.has_text(library)).then(|| writer.types(library)),
            are_text: HashMap::new(),
            windows: Windows::default(),
            nodes: Vec::new(),
            first: Vec::new(),
            free: Vec::new(),
            lists: Vec::new(),
            whole: Vec::new(),
            computed: HashSet::new(),
            holders: HashMap::new(),
            next: At::MAX / 2,
            room: ROOM,
            last: with.placed.clone(),
            with,
            short: 0,
            more,
            beside,
            dropped: Vec::new(),
            original,
            found: Vec::new(),
            is_deep: false,
            here: None,
        })
    }

    /// Writes all that there is, and gives where what is read in sequence
    /// ends.
    fn whole(&mut self, data: &Put, levels: usize) -> Result<usize, Refused> {
        let long = self.with.long;
        let file = self.open(None, None, long, Some(FIRST));
        if !matches!(data, Put::Map(_)) {
            let why = "the values of a file are given by the names of its fields".into();
            let path = String::new();
            return Err(Refused::Given { path, why });
        }
        let mut cursor = Cursor::start(file, 0);
        self.structure(FIRST, NONE, &mut cursor, levels)?;
        let end = cursor.end();
        self.windows[file].end = end;
        self.reach(file, end.max(long.unwrap_or(0)), NONE)?;
        self.close(file, NONE, levels)?;
        Ok(end)
    }

    /// Refuses a field, by the names that lead to it.
    fn no<T>(&self, holder: usize, slot: Slot<'m>, why: impl Into<String>) -> Result<T, Refused> {
        if let (NONE, Some(_)) = (holder, &self.here) {
            return self.at(holder, "", why);
        }
        let ty = self.values.type_at(slot.by()).0;
        let mut path = self.values.name_at(ty, slot.place()).into_owned();
        if let Some(index) = slot.index() {
            path = match holder {
                NONE => format!("{path}[{index}]"),
                holder => return self.at(holder, &format!("[{index}]"), why),
            };
        }
        self.at(holder, &path, why)
    }

    /// The same for what has this name in a field.
    fn at<T>(&self, holder: usize, last: &str, why: impl Into<String>) -> Result<T, Refused> {
        Err(Refused::Given {
            path: join(&self.path(holder), last),
            why: why.into(),
        })
    }

    /// The names that lead to a field that was written.
    fn path(&self, node: usize) -> String {
        let mut steps = Vec::new();
        let mut next = node;
        // One that code wrote may not be there yet.
        while next != NONE && next < self.nodes.len() {
            let holder = self.nodes[next].holder;
            let is_array = |one: usize| {
                let field = self.nodes[one].field as usize;
                matches!(self.writer.lowered.fields[field].reading, Reading::Array)
            };
            steps.push(match holder != NONE && is_array(holder) {
                true => {
                    let kids = &self.nodes[holder].kids;
                    let place = kids.iter().position(|one| *one == next);
                    format!("[{}]", place.unwrap_or(kids.len()))
                }
                false => {
                    let field = self.nodes[next].field as usize;
                    self.writer.lowered.fields[field].name.clone()
                }
            });
            next = holder;
        }
        if let Some(here) = &self.here {
            // The last is what is made.
            steps.pop();
            steps.push(here.clone());
        }
        steps
            .iter()
            .rev()
            .fold(String::new(), |all, one| join(&all, one))
    }

    fn open(
        &mut self,
        stands: Option<(usize, usize)>,
        undo: Option<Undo>,
        long: Option<usize>,
        of: Option<At>,
    ) -> usize {
        self.values.source().add_stream(long);
        self.windows.open(stands, undo, of)
    }

    /// Makes a window as long as this at least.
    fn reach(&mut self, window: usize, long: usize, node: usize) -> Result<(), Refused> {
        self.has_room(window, long, node)?;
        self.windows.resize(window, long);
        Ok(())
    }

    /// Whether a window may be this long.
    fn has_room(&mut self, window: usize, long: usize, node: usize) -> Result<(), Refused> {
        let more = long.saturating_sub(self.windows.long(window));
        if more == 0 {
            return Ok(());
        }
        let one = &self.windows[window];
        // What stands in it could be there only once what follows it was.
        if one.closed && one.stands.is_some() {
            let room = self.more.entry(window).or_insert(0);
            *room = long.max(*room);
        }
        match self.room.checked_sub(more) {
            Some(room) => self.room = room,
            None => return self.at(node, "", no_room(more, self.room)),
        }
        Ok(())
    }

    /// Where so many bytes end that stand at a place of a window. Past the
    /// last place that there is, there are more bytes before them that no
    /// value says than a file is made with: that is why not.
    fn ends(&self, window: usize, at: usize, long: usize) -> Result<usize, String> {
        at.checked_add(long).ok_or_else(|| {
            let before = at.saturating_sub(self.windows.long(window));
            no_room(before, self.room)
        })
    }

    /// Of so many bytes that a value says at a place of a window, or of those
    /// that its mask says, how many none said before.
    fn new_in(&self, window: usize, at: usize, long: usize, mask: Option<&[u8]>) -> usize {
        let said = self.windows.said(window).get(at..).unwrap_or_default();
        let is_said = |mask: &&u8| **mask != 0;
        let Some(mask) = mask else {
            return long - said.iter().take(long).filter(is_said).count();
        };
        let old = said
            .iter()
            .zip(mask)
            .filter(|(said, mask)| **said != 0 && **mask != 0);
        mask.iter().filter(is_said).count() - old.count()
    }

    /// Writes bytes in a window, and in those that have it in them already.
    fn put(
        &mut self,
        window: usize,
        at: usize,
        bytes: &[u8],
        mask: Option<&[u8]>,
        node: usize,
    ) -> Result<(), Refused> {
        let end = match self.ends(window, at, bytes.len()) {
            Ok(end) => end,
            Err(why) => return self.at(node, "", why),
        };
        let new = self.new_in(window, at, bytes.len(), mask);
        self.room = self.room.saturating_add(new);
        if self.run.is_some() && self.windows.goes_on(window, at) {
            // Nothing is there: it is not made of zeros first.
            self.has_room(window, end, node)?;
            self.windows.add(window, at, bytes, mask);
            return Ok(());
        }
        self.reach(window, end, node)?;
        let (old, said) = self.windows.from(window, at);
        let is_new = match window::over(old, said, bytes, mask) {
            Ok(is_new) => is_new,
            Err(index) => {
                let (old, new) = (old[index], bytes[index]);
                let why = format!(
                    "another value says {old:#04x} where it says {new:#04x}, at {}",
                    at + index
                );
                return self.at(node, "", why);
            }
        };
        // What is among the bytes of another window is written there too.
        let (window, base) = self.windows.owner(window);
        let (one, at) = (&self.windows[window], base + at);
        if !one.closed || !is_new || self.more.contains_key(&window) {
            return Ok(());
        }
        match (one.stands, &one.undo) {
            (_, Some(_)) => self.at(node, "", "it stands in bytes that are encoded already"),
            (Some((window, from)), None) => {
                // Its bytes are those of that window now: they count there.
                self.room = self.room.saturating_sub(new);
                self.put(window, from + at, bytes, mask, node)
            }
            (None, None) => Ok(()),
        }
    }

    /// Writes what is left of a window, and puts it where it stands: its
    /// instances first.
    fn close(&mut self, window: usize, node: usize, deep: usize) -> Result<(), Refused> {
        while let Some(later) = self.windows[window].later.pop_front() {
            self.instance(later, window, deep)?;
        }
        self.fill_gaps(window, node)?;
        let functions = &self.writer.functions;
        if self.windows.close(window) {
            return Ok(());
        }
        let (one, decoded) = (&self.windows[window], self.windows.bytes(window));
        let Some((into, at)) = one.stands else {
            return Ok(());
        };
        let (bytes, mask) = match &one.undo {
            None => (decoded.to_vec(), Some(self.windows.said(window).to_vec())),
            Some(undo) => {
                let known = match self.with.encoded.is_empty() {
                    true => None,
                    false => self.with.encoded.get(&undo.key(decoded)),
                };
                let bytes = match known {
                    Some(bytes) => Ok(Some(bytes.to_vec())),
                    None => undo.encode(&[], &[], Some(decoded), functions, node),
                };
                let bytes = match bytes {
                    Ok(Some(bytes)) => bytes,
                    Err(Refused::Value { why, .. }) => return self.at(node, "", why),
                    _ => {
                        let why = "nothing encodes it: what decodes it has no way back";
                        return self.at(node, "", why);
                    }
                };
                (bytes, None)
            }
        };
        self.windows[window].takes = bytes.len();
        let end = match self.ends(into, at, bytes.len()) {
            Ok(end) => end,
            Err(why) => return self.at(node, "", why),
        };
        self.windows[into].held.push(at..end);
        // Those that no value says are counted where they are put.
        let left = mask.iter().flatten().filter(|mask| **mask == 0).count();
        self.room = self.room.saturating_add(left);
        self.put(into, at, &bytes, mask.as_deref(), node)?;
        if mask.is_some() {
            self.put_beside(into, at, &bytes);
        }
        Ok(())
    }

    /// Puts in a window what no value says of it, when that is given.
    fn fill_gaps(&mut self, window: usize, node: usize) -> Result<(), Refused> {
        let Some(of) = self.windows[window].of else {
            return Ok(());
        };
        // It is as long as what is in it, when nothing says how long it is.
        let is_open = self.values.source().left(window, 0).is_none();
        if let Some(original) = &self.original {
            let Some(bytes) = original.bytes(of) else {
                return Ok(());
            };
            if is_open {
                self.reach(window, bytes.len(), node)?;
            }
            let said = self.windows.said(window);
            let (places, end) = gaps(said, &self.windows[window].held);
            let long = said.len();
            if long != bytes.len() {
                return Ok(());
            }
            let of_none = |place: Range<usize>| {
                let (bytes, said) = (&bytes[place.clone()], &said[place]);
                let bytes = bytes.iter().zip(said).map(|(byte, said)| byte & !said);
                Gap::of(&bytes.collect::<Vec<u8>>())
            };
            let left = Left {
                gaps: places.iter().cloned().map(of_none).collect(),
                after: Some(of_none(end..long)).filter(|after| after.long() > 0),
                ..Left::default()
            };
            if left.has_bytes() {
                self.put_beside(window, 0, bytes);
                self.found.push((of, left));
            }
            return Ok(());
        }
        let Some(given) = self
            .beside
            .get(&of)
            .copied()
            .filter(|left| left.has_bytes())
        else {
            return Ok(());
        };
        self.beside.remove(&of);
        let said = self.windows.said(window);
        let (places, end) = gaps(said, &self.windows[window].held);
        let long = said.len();
        let after = given.after.as_ref().map_or(0, Gap::long);
        let is_same = given
            .gaps
            .iter()
            .map(Gap::long)
            .eq(places.iter().map(Range::len))
            && (after == long - end || is_open && end == long);
        if !is_same {
            let there = places.iter().map(Range::len);
            let there = there.chain(Some(long - end).filter(|long| *long > 0));
            let is = given.gaps.iter().chain(&given.after).map(Gap::long);
            let why = format!(
                "{} that no value says are given, and there is room for {}",
                sizes(is),
                sizes(there)
            );
            self.drop_beside(of, false, why);
            return Ok(());
        }
        let Some(all) = end.checked_add(after) else {
            return self.at(node, "", no_room(after, self.room));
        };
        self.reach(window, all, node)?;
        self.windows[window].is_filled = true;
        let places = places.into_iter().map(|place| place.start).chain([end]);
        for (at, gap) in places.zip(given.gaps.iter().chain(&given.after)) {
            let mut at = at;
            for run in &gap.0 {
                if let Run::Bytes(bytes) = run {
                    self.put_beside(window, at, bytes);
                }
                at += run.long();
            }
        }
        Ok(())
    }

    /// Puts bytes in a window, which is long enough, and in those that have it
    /// in them already, where no value says them.
    fn put_beside(&mut self, window: usize, at: usize, bytes: &[u8]) {
        let (old, said) = self.windows.from(window, at);
        for ((old, said), new) in old.iter_mut().zip(said).zip(bytes) {
            *old = *old & *said | new & !*said;
        }
        let (window, base) = self.windows.owner(window);
        let (one, at) = (&self.windows[window], base + at);
        // One that had to be longer has no room yet where it stands.
        if let (true, Some((into, from)), None) = (one.closed, one.stands, &one.undo)
            && !self.more.contains_key(&window)
        {
            self.put_beside(into, from + at, bytes);
        }
    }

    /// Leaves out what is given beside a value.
    fn drop_beside(&mut self, of: At, is_spelled: bool, why: String) {
        let path = self.values.source().path(of);
        self.dropped.push(Dropped {
            path,
            is_spelled,
            why,
        });
    }

    /// The bytes of a value that is read as one piece, as it is spelled beside
    /// it. Only a text may be spelled in more bytes, or in fewer.
    fn spelled(&mut self, value: Option<At>, bytes: Cow<'m, [u8]>, is_text: bool) -> Cow<'m, [u8]> {
        let Some(of) = value else {
            return bytes;
        };
        if let Some(original) = &self.original {
            let is = original.bytes(of);
            let is = is.filter(|is| (is_text || is.len() == bytes.len()) && **is != bytes[..]);
            let Some(is) = is else {
                return bytes;
            };
            let spelled = Some((is.to_vec(), bytes.into_owned()));
            let left = Left {
                spelled,
                ..Left::default()
            };
            self.found.push((of, left));
            return is.into();
        }
        let given = self.beside.get(&of).and_then(|left| left.spelled.as_ref());
        match given {
            Some((is, instead)) if *instead == *bytes => is.into(),
            Some(_) => {
                let why = "the bytes given for it are of another value";
                self.drop_beside(of, true, why.into());
                bytes
            }
            None => bytes,
        }
    }

    /// Adds a field to what holds it.
    fn add(&mut self, holder: usize, node: Node) -> usize {
        let index = self.nodes.len();
        self.nodes.push(node);
        match holder {
            NONE => self.first.push(index),
            holder => self.nodes[holder].kids.push(index),
        }
        index
    }

    /// The field of the plan that this is, when `is` says so of one.
    fn field(&self, slot: Slot<'m>, is: impl Fn(&Reading) -> bool) -> Option<u32> {
        let all = self.fields.get(&(self.key(slot.by()), slot.place()))?;
        let fields = &self.writer.lowered.fields;
        all.iter()
            .copied()
            .find(|id| is(&fields[*id as usize].reading))
    }

    /// The type of a structure among [`Maker::fields`].
    fn key(&self, at: At) -> usize {
        let ty = self.values.type_at(at).0;
        if self.uses.is_empty() {
            return ty;
        }
        let find = || {
            let path = self.values.path_at(at)?;
            self.uses.get(&path).copied()
        };
        let mut used = self.used.borrow_mut();
        *used.entry(at).or_insert_with(|| find().unwrap_or(ty))
    }

    fn structure(
        &mut self,
        at: At,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let Some(deep) = deep.checked_sub(1) else {
            self.is_deep = true;
            return self.at(holder, "", format!("structures nest deeper than {DEEPEST}"));
        };
        self.values.source().is_in(at, cursor.window);
        self.values.hand(at);
        if let Some(done) = self.by_code(at, holder, cursor, deep) {
            return done;
        }
        let (ty, of) = self.values.type_at(at);
        self.all_known(at, ty, holder)?;
        self.wait(at, holder);
        self.asks(cursor, deep, |values| _ = values.order_at(at))?;
        self.in_sequence(at, 0..of.seq.len(), holder, cursor, deep)?;
        self.left_for_later(at, holder, cursor)
    }

    /// Writes the fields of a structure at these places of its sequence.
    fn in_sequence(
        &mut self,
        at: At,
        places: Range<usize>,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let ty = self.values.type_at(at).0;
        for place in places {
            let slot = self
                .values
                .slot(at, place)
                .expect("a field of the sequence");
            let name = self.values.name_at(ty, place);
            let value = self.values.source().under(at, &name);
            self.attr(slot, value, holder, cursor, deep)?;
        }
        Ok(())
    }

    /// Leaves the instances of a structure that are given for when what they
    /// stand in is over, but for those that have no position of their own.
    fn left_for_later(&mut self, at: At, holder: usize, cursor: &Cursor) -> Result<(), Refused> {
        let of = self.values.type_at(at).1;
        let last = self.last_unplaced(at);
        for (index, one) in of.instances.iter().enumerate() {
            let place = of.seq.len() + index;
            let value = self.values.source().under(at, &one.id);
            let given = self.values.source();
            let is_there = match one.body {
                // One that is not given is before the others.
                ref body if is_unplaced(body) => {
                    given.is_waiting(at, index) && last.is_some_and(|last| index <= last)
                }
                InstanceBody::Read { .. } => value.is_some(),
                // It may ask for one that is written then.
                InstanceBody::Value { .. } => given.has_waiting(),
            };
            if !is_there {
                continue;
            }
            // It is written with what is left of the stream that it is of.
            let (by, at) = (at, value);
            // One that is closed already is looked at no more.
            let open = self.open_around(Some(cursor.window));
            self.windows[open.expect("the file, closed last")]
                .later
                .push_back(Later {
                    by,
                    place,
                    at,
                    holder,
                });
        }
        Ok(())
    }

    /// Refuses a value under a name that the type does not have.
    fn all_known(&mut self, at: At, ty: usize, holder: usize) -> Result<(), Refused> {
        let of = self.values.type_at(at).1;
        let Some(Put::Map(given)) = self.values.source().get(at) else {
            return Ok(());
        };
        for (index, (name, _)) in given.iter().enumerate() {
            if given[..index].iter().any(|(one, _)| one == name) {
                return self.at(holder, name, "it is given twice");
            }
            let mut fields = 0..of.seq.len() + of.instances.len();
            let is_read = |place: usize| match place.checked_sub(of.seq.len()) {
                Some(index) => matches!(of.instances[index].body, InstanceBody::Read { .. }),
                None => true,
            };
            match fields.find(|place| self.values.name_at(ty, *place) == *name) {
                Some(place) if is_read(place) => {}
                None if !of.params.iter().any(|param| param.id == *name) => {
                    return self.at(holder, name, "the description has no such field");
                }
                _ => {
                    let at = self.values.source().held(at).get(index);
                    self.computed.extend(at);
                }
            }
        }
        Ok(())
    }

    /// The first window that is not closed, of one and of those around it.
    fn open_around(&self, mut window: Option<usize>) -> Option<usize> {
        while let Some(one) = window
            .map(|one| &self.windows[one])
            .filter(|one| one.closed)
        {
            window = one.stands.map(|(window, _)| window);
        }
        window
    }

    /// Writes an instance that is read at a position, or leaves it to a
    /// window around `within`, the one that is being closed.
    fn instance(&mut self, later: Later, within: usize, deep: usize) -> Result<(), Refused> {
        let of = self.values.type_at(later.by).1;
        let index = later.place - of.seq.len();
        let Some(slot) = self.values.slot(later.by, later.place) else {
            return self.at_the_end(later.by, deep, |values| values.ask(later.by, index));
        };
        let InstanceBody::Read { pos, io, attr } = &of.instances[index].body else {
            return Ok(());
        };
        // Its position is among bytes that other fields say, and in no stream
        // of the file.
        if attr.joined.is_some() {
            // The elements say them, and what is given of it follows.
            self.follows_from_what_it_joins(later.at);
            return Ok(());
        }
        if is_unplaced(&of.instances[index].body) {
            return self.at_the_end(later.by, deep, |values| {
                let _ = values
                    .source()
                    .member(later.by, &of.instances[index].id, Some(index));
            });
        }
        self.first_asked(slot, pos.as_ref(), deep)?;
        let stream = match io {
            Some(io) => self.values.stream_said(slot, io),
            None => Some(later.by),
        };
        let window = stream.and_then(|of| self.values.source().stream_of(of));
        // What it stands in may be written after this one is.
        let around = self.windows[within].stands.map(|(window, _)| window);
        let open = self.open_around(window.or(around));
        let window = match (window, open) {
            (_, Some(open)) if open != within => {
                self.windows[open].later.push_back(later);
                return Ok(());
            }
            (Some(window), _) => window,
            (None, _) => {
                return self.no(
                    later.holder,
                    slot,
                    "the stream that it stands in is not known",
                );
            }
        };
        let said = pos.as_ref().and_then(|pos| self.number(slot, pos));
        let at = match said.map(usize::try_from) {
            Some(Ok(at)) => at,
            // After what is read in sequence.
            None if pos.is_none() => self.windows[window].end,
            Some(Err(_)) => return self.no(later.holder, slot, "its position is not one"),
            // After all that is there, as it was when the file was not as
            // long.
            None => {
                let placed = self.with.placed.get(&(later.by, later.place));
                let end = placed.map_or(self.windows.long(window), |at| at.start);
                if self.windows[window].stands.is_none() && self.with.long.is_none() {
                    self.last.insert((later.by, later.place), end..end);
                }
                end
            }
        };
        // The file is made again, longer.
        let placed = self.with.placed.get(&(later.by, later.place));
        if let Some(short) = placed
            .and_then(|placed| placed.start.checked_sub(at))
            .filter(|by| *by > 0)
        {
            self.short = self.short.max(short);
            return Ok(());
        }
        let mut cursor = Cursor::start(window, at);
        let key = (later.by, later.place);
        self.attr(slot, later.at, later.holder, &mut cursor, deep)?;
        if let Some(placed) = self.last.get_mut(&key) {
            placed.end = cursor.end();
        }
        Ok(())
    }

    /// The whole number that an expression is, when what it needs is given.
    fn number(&self, slot: Slot<'m>, expr: &'m Expr) -> Option<i128> {
        match self.values.said(slot, expr).ok()? {
            Value::Int(number) | Value::Enum { value: number, .. } => Some(number),
            _ => None,
        }
    }

    fn attr(
        &mut self,
        slot: Slot<'m>,
        value: Option<At>,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let attr = slot.attr();
        self.values.source().stand(cursor.window, cursor.at);
        if let Some(cond) = &attr.cond {
            self.asks(cursor, deep, |values| _ = values.said(slot, cond))?;
            let holds = match self.values.said(slot, cond) {
                Ok(Value::Bool(holds)) => Some(holds),
                Ok(Value::Int(number)) => Some(number != 0),
                _ => None,
            };
            match (value, holds) {
                (None, Some(false) | None) => return Ok(()),
                (Some(_), Some(false)) => {
                    let cond = self.values.told_of(slot, cond);
                    let why = format!("it is given, and its condition does not hold: {cond}");
                    return self.no(holder, slot, why);
                }
                _ => {}
            }
        }
        self.all(slot, value, holder, cursor, deep)
    }

    /// Writes a field that is there, with all its elements.
    fn all(
        &mut self,
        slot: Slot<'m>,
        value: Option<At>,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let attr = slot.attr();
        let Some(repeat) = &attr.repeat else {
            return self.one(slot, value, holder, cursor, deep);
        };
        if let Repeat::Times(times) = repeat {
            self.asks(cursor, deep, |values| _ = values.said(slot, times))?;
        }
        let count = match value.map(|at| self.values.source().get(at)) {
            Some(Some(Put::List(items))) => items.len(),
            Some(_) => return self.no(holder, slot, "a list is asked for"),
            None => match repeat {
                Repeat::Times(times) if self.number(slot, times) != Some(0) => {
                    return self.no(holder, slot, "it is not given");
                }
                // Its elements may say a number together.
                Repeat::Until(_) if matches!(attr.what, What::User { .. }) => 1,
                Repeat::Until(_) => return self.no(holder, slot, "it is not given"),
                _ => 0,
            },
        };
        // What ends it is asked of an element.
        if let (Repeat::Until(end), 0) = (repeat, count) {
            let why = format!("it has one element at least, for which {end} holds");
            return self.no(holder, slot, why);
        }
        let is_array = |of: &Reading| matches!(of, Reading::Array | Reading::Column { .. });
        let Some(field) = self.field(slot, is_array) else {
            return self.no(holder, slot, "no file that is read gives it");
        };
        let start = cursor.at;
        let node = Node {
            window: cursor.window,
            start,
            end: start,
            field,
            kids: Vec::new(),
            holder,
            at: value,
        };
        let fields = &self.writer.lowered.fields;
        if let Reading::Column { each, .. } = fields[field as usize].reading {
            cursor.align();
            let node = self.add(
                holder,
                Node {
                    start: cursor.at,
                    ..node
                },
            );
            if let Some(list) = value {
                self.numbers(each, list, cursor, node)?;
            }
            self.nodes[node].end = cursor.at;
            return Ok(());
        }
        let node = self.add(holder, node);
        if value.is_none() && count > 0 {
            self.lists.push(node);
        }
        let items: Vec<At> = match value {
            Some(list) => self.values.source().held(list).iter().collect(),
            None => vec![At::MAX; count],
        };
        for (index, at) in items.into_iter().enumerate() {
            let at = Some(at).filter(|at| self.values.source().get(*at).is_some());
            self.one(slot.element(index), at, node, cursor, deep)?;
        }
        // Where the first starts, which may be past bits.
        if let Some(first) = self.nodes[node]
            .kids
            .first()
            .map(|first| &self.nodes[*first])
            && first.window == cursor.window
        {
            self.nodes[node].start = first.start;
        }
        self.nodes[node].end = cursor.end();
        Ok(())
    }

    /// Writes numbers that follow one another, and are one field.
    fn numbers(
        &mut self,
        each: u32,
        list: At,
        cursor: &mut Cursor,
        node: usize,
    ) -> Result<(), Refused> {
        let of = &self.writer.lowered.fields[each as usize];
        let Some(Put::List(items)) = self.values.source().get(list) else {
            return self.at(node, "", "a list is asked for");
        };
        if let Some(bytes) = self.column(&of.reading, list, items) {
            self.put(cursor.window, cursor.at, &bytes, None, node)?;
            cursor.at += bytes.len();
            return Ok(());
        }
        for (index, given) in items.iter().enumerate() {
            let at = self.values.source().held(list).get(index);
            let bytes = match leaf::fresh(self.writer.lowered, of, given, None) {
                Ok(bytes) => bytes,
                Err(why) => return self.at(node, &format!("[{index}]"), why),
            };
            let bytes = self.spelled(at, bytes, false);
            self.put(cursor.window, cursor.at, &bytes, None, node)?;
            cursor.at += bytes.len();
        }
        Ok(())
    }

    /// The bytes of all the elements of a column at once, when none of them is
    /// to be looked at by itself.
    fn column<'l>(&self, each: &Reading, list: At, items: &'l List) -> Option<Cow<'l, [u8]>> {
        let Reading::Number(prim) = each else {
            return None;
        };
        let held = self.values.source().held(list);
        let is_spelled = |(at, left): (&At, &&Left)| left.spelled.is_some() && held.has(*at);
        if self.original.is_some() || self.beside.iter().any(is_spelled) {
            return None;
        }
        leaf::column(*prim, items)
    }

    /// Writes a field that is not repeated, or an element.
    fn one(
        &mut self,
        slot: Slot<'m>,
        value: Option<At>,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        self.values.source().stand(cursor.window, cursor.at);
        self.asks(cursor, deep, |values| values.ask_how(slot))?;
        let at = value.unwrap_or_else(|| {
            self.next += 1;
            self.next
        });
        let what = match (self.values.read_as(at, slot), value) {
            (Ok(Some(what)), _) => what,
            // With no case, it is the bytes that it takes.
            (Ok(None), _) if slot.attr().extent.is_some() => &What::Bytes,
            (Ok(None), None) => return Ok(()),
            (Ok(None), Some(_)) => return self.no(holder, slot, "no case of its choice is taken"),
            (Err(why), _) => {
                return self.no(holder, slot, format!("its type is not known: {why}"));
            }
        };
        let Some((by, what)) = self.values.said_by(slot.by(), what) else {
            return self.no(holder, slot, "nothing says which type it is given");
        };
        match what {
            What::User { .. } | What::Composite { .. } | What::Text(_) => {
                self.held(slot, (at, value), what, holder, cursor, deep)
            }
            What::Bits { width, order } => {
                let order = order.or(self.bit_order(slot)).unwrap_or(Order::Big);
                self.bits(slot, value, (*width, order), holder, cursor)
            }
            what => self.leaf(slot, value, (by, what), holder, cursor),
        }
    }

    /// The order of the bits of a field that says none.
    fn bit_order(&self, slot: Slot<'m>) -> Option<Order> {
        self.values.bit_order_at(slot.by())
    }

    /// How many bytes a field takes, when that is said by what is given.
    fn size(&self, slot: Slot<'m>) -> Option<usize> {
        match &slot.attr().extent {
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }) => usize::try_from(self.number(slot, size)?).ok(),
            _ => None,
        }
    }

    /// What undoes the decoding of a field.
    fn undo(&self, slot: Slot<'m>, holder: usize) -> Result<Option<Undo>, Refused> {
        let Some(process) = &slot.attr().process else {
            return Ok(None);
        };
        let key = |key: &'m Expr| match self.values.said(slot, key) {
            Ok(Value::Int(number)) => Ok(vec![number as u8]),
            Ok(Value::Bytes(bytes)) if !bytes.is_empty() => Ok(bytes),
            Ok(Value::Array(all)) if !all.is_empty() => {
                let byte = |one: &Value| match one {
                    Value::Int(number) => Some(*number as u8),
                    _ => None,
                };
                match all.iter().map(byte).collect() {
                    Some(bytes) => Ok(bytes),
                    None => self.no(holder, slot, "its key is no bytes"),
                }
            }
            _ => self.no(holder, slot, "its key is not known"),
        };
        Ok(Some(match process {
            Process::Zlib => Undo::Zlib,
            Process::Xor(by) => Undo::Xor(key(by)?),
            Process::Rol(by) => Undo::Rotate(key(by)?[0] & 7),
            Process::Ror(by) => Undo::Rotate(key(by)?[0].wrapping_neg() & 7),
            Process::Custom { name, args } => {
                let value = |arg| self.values.said(slot, arg).ok();
                Undo::Function(name.clone(), args.iter().map(value).collect())
            }
        }))
    }

    /// The text that a field is worth: nothing when it is no text.
    fn text(
        &mut self,
        slot: Slot<'m>,
        (at, value): (At, Option<At>),
        what: &'m What,
        holder: usize,
    ) -> Result<Option<Vec<u8>>, Refused> {
        let Some(types) = &self.texts else {
            return Ok(None);
        };
        let is_field = matches!(what, What::Text(_));
        let frame = self.frame(types, if is_field { slot.by() } else { at });
        let of = match (is_field, frame) {
            (true, Some(frame)) => Of::Field(frame, slot.attr()),
            (false, Some(frame)) => {
                let ty = frame.ty;
                let is_text = || types.is_text(frame.clone());
                let is_text = match frame.given.is_empty() {
                    true => *self.are_text.entry(ty).or_insert_with(is_text),
                    false => is_text(),
                };
                if !is_text {
                    return Ok(None);
                }
                Of::Type(frame)
            }
            (true, None) => return self.no(holder, slot, "what its text is given is not known"),
            (false, None) => return Ok(None),
        };
        let data = value.and_then(|at| self.values.source().get(at));
        if data.is_none() && slot.attr().id.is_some() {
            return self.no(holder, slot, "it is not given");
        }
        match text::text(types, of, data) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(Refused::Given { path, why }) => {
                let at = self.no::<()>(holder, slot, why);
                Err(match at {
                    Err(Refused::Given { path: field, why }) => Refused::Given {
                        path: join(&field, &path),
                        why,
                    },
                    _ => unreachable!("it is refused"),
                })
            }
            Err(why) => Err(why),
        }
    }

    /// The type of a structure for a text, with what it is handed as far as
    /// that is numbers, and what its composite is given.
    fn frame(&self, types: &Types<'m>, at: At) -> Option<Frame<'m>> {
        let ty = self.values.type_at(at).0;
        let given = match types.is_given(ty) {
            false => Vec::new(),
            true => {
                let (by, given) = self.values.given_to(at)?;
                let by = self.frame(types, by)?;
                let given = given.iter().map(|what| text::Given {
                    what,
                    by: by.clone(),
                });
                given.collect()
            }
        };
        let mut frame = Frame::new(ty);
        (frame.params, frame.given) = (self.values.numbers_handed(at), given.into());
        Some(frame)
    }

    /// Writes what a field holds, in a window or where the next one stands.
    fn body(
        &mut self,
        at: At,
        text: Option<&[u8]>,
        node: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let Some(text) = text else {
            return self.structure(at, node, cursor, deep);
        };
        self.put(cursor.window, cursor.at, text, None, node)?;
        cursor.at += text.len();
        self.whole.push(node);
        Ok(())
    }

    /// Writes a field that is a structure, or a text.
    fn held(
        &mut self,
        slot: Slot<'m>,
        (at, value): (At, Option<At>),
        what: &'m What,
        holder: usize,
        cursor: &mut Cursor,
        deep: usize,
    ) -> Result<(), Refused> {
        let is_opened = match what {
            What::Text(_) => Ok(()),
            _ => self.values.opened(at, slot),
        };
        if let Err(why) = is_opened {
            return self.no(holder, slot, format!("its type is not known: {why}"));
        }
        if matches!(what, What::User { .. }) && is_of_a_text(self.values.type_at(at).1) {
            return self.no(holder, slot, UNDER_A_SYNTAX);
        }
        let text = self.text(slot, (at, value), what, holder)?;
        let text = text.map(|text| self.spelled(value, text.into(), true));
        if let (None, Some(given)) = (&text, value.and_then(|at| self.values.source().get(at)))
            && !matches!(given, Put::Map(_))
        {
            return self.no(holder, slot, "it holds others: they are asked for");
        }
        if text.is_none() && self.is_elsewhere(at) {
            return Ok(());
        }
        if slot.attr().extent.is_none() && slot.attr().process.is_none() {
            self.asks(cursor, deep, |values| values.hand(at))?;
        }
        let is_text = text.is_some();
        let is = |of: &Reading| match of {
            Reading::Structure => true,
            Reading::Array | Reading::Column { .. } => false,
            _ => is_text,
        };
        let Some(field) = self.field(slot, is) else {
            let why = "it is not written from its values yet";
            return self.no(holder, slot, why);
        };
        if is_text {
            cursor.align();
        }
        let attr = slot.attr();
        let mut node = Node {
            window: cursor.window,
            start: cursor.at,
            end: cursor.at,
            field,
            kids: Vec::new(),
            holder,
            at: value,
        };
        if attr.extent.is_none() && attr.process.is_none() {
            let node = self.add(holder, node);
            self.body(at, text.as_deref(), node, cursor, deep)?;
            self.nodes[node].end = cursor.end();
            return Ok(());
        }
        cursor.align();
        let undo = self.undoes(slot, holder, cursor.window)?;
        let is_decoded = !undo.is_empty();
        let size = self.size(slot).filter(|_| !is_decoded);
        let long = match &attr.extent {
            // All that is left of what holds it.
            Some(Extent::Sized {
                size: Size::ToEnd, ..
            }) if !is_decoded => self.values.source().left(cursor.window, cursor.at),
            _ => size,
        };
        let (stands, undo, around) = self.open_each((cursor.window, cursor.at), undo);
        let room = self.with.rooms.get(&self.windows.how_many()).copied();
        let long = long.max(room);
        let window = self.open(Some(stands), undo, long, value);
        let mut inner = Cursor::start(window, 0);
        (node.window, node.start) = (window, 0);
        let node = self.add(holder, node);
        self.body(at, text.as_deref(), node, &mut inner, deep)?;
        self.windows[window].end = inner.end();
        self.reach(window, inner.end(), node)?;
        if let Some(long) = long {
            self.fill(attr.extent.as_ref(), window, long, node)?;
        }
        self.close(window, node, deep)?;
        let outer = self.close_each(&around, window, node)?;
        self.nodes[node].end = self.windows.long(window);
        cursor.at += self.windows[outer].takes;
        if let Some(Extent::Terminated(ender)) = &attr.extent {
            self.ended(ender, 1, cursor, node)?;
        }
        Ok(())
    }

    /// Whether a value is the way to a structure that stands elsewhere, as
    /// an instance that is one read around it gives: it is written there.
    fn is_elsewhere(&self, at: At) -> bool {
        let of = self.values.type_at(at).1;
        let is_field = |place| self.values.name_at(self.values.type_at(at).0, place) == "path";
        match self.values.source().get(at) {
            Some(Put::Map(items)) if items.len() == 1 => {
                let (name, way) = &items[0];
                let is_way = name == "path" && way.as_text().is_some();
                is_way && !(0..of.seq.len() + of.instances.len()).any(is_field)
            }
            _ => false,
        }
    }

    /// Fills the room that a size leaves after what a structure holds.
    fn fill(
        &mut self,
        extent: Option<&Extent>,
        window: usize,
        size: usize,
        node: usize,
    ) -> Result<(), Refused> {
        let Some(Extent::Sized {
            terminator,
            pad_right,
            ..
        }) = extent
        else {
            return Ok(());
        };
        let long = self.windows.long(window);
        if long >= size {
            return Ok(());
        }
        if terminator.is_none() && pad_right.is_none() {
            return self.reach(window, size, node);
        }
        // No value says them: there is room for them before one is made.
        self.has_room(window, size, node)?;
        let mut rest = vec![pad_right.unwrap_or(0); size - long];
        if let Some(ender) = terminator {
            rest[0] = ender.byte;
        }
        self.put(window, long, &rest, None, node)
    }

    /// Writes the end of a field that stops at a terminator of so many
    /// bytes.
    fn ended(
        &mut self,
        ender: &Terminator,
        width: usize,
        cursor: &mut Cursor,
        node: usize,
    ) -> Result<(), Refused> {
        // It may lack at the end of what holds it.
        let is_end = self.values.source().left(cursor.window, cursor.at) == Some(0);
        if !ender.eos_error && is_end {
            return Ok(());
        }
        if ender.consume && !ender.include {
            self.put(
                cursor.window,
                cursor.at,
                &vec![ender.byte; width],
                None,
                node,
            )?;
            cursor.at += width;
        }
        // What follows reads the end again.
        if ender.include && !ender.consume {
            cursor.at -= width;
        }
        Ok(())
    }

    /// The value of a field that is not given: nothing when only a file says
    /// it. The second says that it is to be worked out.
    fn missing(&self, slot: Slot<'m>, what: &What) -> Option<(Put, bool)> {
        if let What::Magic(bytes) = what {
            return Some((Put::Bytes(bytes.clone()), false));
        }
        let is = slot
            .attr()
            .valid
            .as_ref()
            .and_then(|valid| valid.eq.as_ref());
        let is = is.and_then(|is| self.values.said(slot, is).ok());
        let is = is.and_then(|is| match is {
            Value::Int(number) | Value::Enum { value: number, .. } => Some(Put::Int(number)),
            Value::Float(number) => Some(Put::Float(number)),
            Value::Bool(truth) => Some(Put::Bool(truth)),
            Value::Str(text) => Some(Put::Str(text)),
            Value::Bytes(bytes) => Some(Put::Bytes(bytes)),
            Value::Array(all) => {
                let byte = |one: &Value| match one {
                    Value::Int(number) => u8::try_from(*number).ok(),
                    _ => None,
                };
                all.iter()
                    .map(byte)
                    .collect::<Option<Vec<u8>>>()
                    .map(Put::Bytes)
            }
            _ => None,
        });
        if let Some(is) = is {
            return Some((is, false));
        }
        match what {
            What::Number(_) | What::Bits { .. } => Some((Put::Int(0), true)),
            What::Bytes | What::Opaque if self.size(slot) == Some(0) => {
                Some((Put::Bytes(Vec::new()), false))
            }
            What::Str { .. } if self.size(slot) == Some(0) => {
                Some((Put::Str(String::new()), false))
            }
            // What says it has the place of all its digits, or of its bytes.
            What::Bytes | What::Opaque | What::Str { .. } if slot.attr().relation.is_some() => {
                let long = self.size(slot).filter(|long| *long <= super::PADDING)?;
                let zeros = match what {
                    What::Str { .. } => Put::Str("0".repeat(long)),
                    _ => Put::Bytes(vec![0; long]),
                };
                Some((zeros, true))
            }
            _ => None,
        }
    }

    /// The value of a field that holds no other, and whether it is to be
    /// worked out.
    fn worth(
        &self,
        slot: Slot<'m>,
        value: Option<At>,
        what: &What,
        holder: usize,
    ) -> Result<(Cow<'m, Put>, bool), Refused> {
        match value.and_then(|at| self.values.source().get(at)) {
            Some(value) => match what {
                What::Magic(is) if leaf::bytes_in(value).as_deref() != Some(&is[..]) => {
                    self.no(holder, slot, leaf::always(is))
                }
                _ => Ok((Cow::Borrowed(value), false)),
            },
            None => match self.missing(slot, what) {
                Some((value, is_free)) => Ok((Cow::Owned(value), is_free)),
                None => self.no(holder, slot, "it is not given"),
            },
        }
    }

    /// Writes bits, which may share their first and their last byte with
    /// others.
    fn bits(
        &mut self,
        slot: Slot<'m>,
        value: Option<At>,
        (width, order): (u8, Order),
        holder: usize,
        cursor: &mut Cursor,
    ) -> Result<(), Refused> {
        if cursor.taken != 0 && cursor.order != order {
            cursor.align();
        }
        cursor.order = order;
        let is = |of: &Reading| {
            matches!(of, Reading::Bits { taken, width: wide, order: way }
                if (*taken, *wide, *way) == (cursor.taken, width, order))
        };
        let Some(field) = self.field(slot, is) else {
            return self.no(holder, slot, "no file that is read has its bits there");
        };
        let what = What::Bits {
            width,
            order: Some(order),
        };
        let (to, is_free) = self.worth(slot, value, &what, holder)?;
        let bits = usize::from(cursor.taken) + usize::from(width);
        let old = vec![0; bits.div_ceil(8)];
        let lowered = self.writer.lowered;
        let of = &lowered.fields[field as usize];
        let (bytes, mask) = match leaf::bytes(lowered, of, &old, &to) {
            Ok(bytes) => bytes,
            Err(why) => return self.no(holder, slot, why),
        };
        self.named(value, of, &to);
        let start = cursor.at;
        let end = match self.ends(cursor.window, start, bytes.len()) {
            Ok(end) => end,
            Err(why) => return self.no(holder, slot, why),
        };
        let node = self.add(
            holder,
            Node {
                window: cursor.window,
                start,
                end,
                field,
                kids: Vec::new(),
                holder,
                at: value,
            },
        );
        self.put(cursor.window, start, &bytes, mask.as_deref(), node)?;
        cursor.at += bits / 8;
        cursor.taken = (bits % 8) as u8;
        if is_free {
            self.free.push(node);
        }
        Ok(())
    }

    /// Says which number was given by its name, for the expressions that ask
    /// for it.
    fn named(&self, value: Option<At>, of: &crate::lower::Field, to: &Put) {
        if let Some(at) = value
            && (to.as_text().is_some() || matches!(to, Put::Map(_)))
            && of.names.is_some()
            && let Ok(number) = leaf::whole(self.writer.lowered, of, to)
        {
            self.values.source().is_named(at, number);
        }
    }

    /// Writes a field that holds no other, on whole bytes.
    fn leaf(
        &mut self,
        slot: Slot<'m>,
        value: Option<At>,
        (by, what): (At, &'m What),
        holder: usize,
        cursor: &mut Cursor,
    ) -> Result<(), Refused> {
        cursor.align();
        let order = self.values.order_at(by);
        let is = |of: &Reading| match (what, of) {
            (What::Magic(_) | What::Bytes | What::Opaque, Reading::Bytes(_)) => true,
            (What::Str { encoding, .. }, Reading::Text { encoding: is, .. }) => {
                let same = |name: &String| {
                    is.as_ref()
                        .is_some_and(|is| is.name().eq_ignore_ascii_case(name))
                };
                encoding.as_ref().is_none_or(same)
            }
            (What::Number(Number::Exact(prim)), Reading::Number(is)) => prim == is,
            (What::Number(number), Reading::Number(is)) => match order {
                Some(order) => number.prim(order) == *is,
                None => true,
            },
            _ => false,
        };
        let Some(field) = self.field(slot, is) else {
            return self.no(holder, slot, "no file that is read gives it");
        };
        let (to, is_free) = self.worth(slot, value, what, holder)?;
        let of = &self.writer.lowered.fields[field as usize];
        // What is a number stands as it is, whatever is said of its bytes.
        let is_number = matches!(of.reading, Reading::Number(_));
        let undo = match is_number && !slot.attr().is_layered() {
            true => Vec::new(),
            false => self.undoes(slot, holder, cursor.window)?,
        };
        let room = match &slot.attr().extent {
            Some(Extent::Sized {
                size: Size::ToEnd, ..
            }) => self.values.source().left(cursor.window, cursor.at),
            _ => self.size(slot),
        };
        let room = room.filter(|_| undo.is_empty());
        let lowered = self.writer.lowered;
        let room = room.map(|room| (room, &mut self.room));
        let bytes = match &to {
            Cow::Borrowed(to) => leaf::fresh(lowered, of, to, room),
            Cow::Owned(to) => leaf::fresh(lowered, of, to, room).map(|one| one.into_owned().into()),
        };
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(why) => return self.no(holder, slot, why),
        };
        self.named(value, of, &to);
        let bytes = self.spelled(value, bytes, false);
        let end = match self.ends(cursor.window, cursor.at, bytes.len()) {
            Ok(end) => end,
            Err(why) => return self.no(holder, slot, why),
        };
        let mut node = Node {
            window: cursor.window,
            start: cursor.at,
            end,
            field,
            kids: Vec::new(),
            holder,
            at: value,
        };
        if !undo.is_empty() {
            let (stands, undo, around) = self.open_each((cursor.window, cursor.at), undo);
            let window = self.open(Some(stands), undo, None, None);
            (node.window, node.start, node.end) = (window, 0, bytes.len());
            let node = self.add(holder, node);
            self.put(window, 0, &bytes, None, node)?;
            self.close(window, node, 0)?;
            let outer = self.close_each(&around, window, node)?;
            cursor.at += self.windows[outer].takes;
            if let Some((ender, width)) = ender(slot.attr(), what) {
                self.ended(&ender, width, cursor, node)?;
            }
            return Ok(());
        }
        let node = self.add(holder, node);
        self.put(cursor.window, cursor.at, &bytes, None, node)?;
        cursor.at += bytes.len();
        if let Some((ender, width)) = ender(slot.attr(), what) {
            self.ended(&ender, width, cursor, node)?;
        }
        if is_free {
            self.free.push(node);
        }
        Ok(())
    }

    /// The bytes and the fields, in the order of a walk from the root. A
    /// window that is decoded is a stream, after those that hold it. A field
    /// of no byte may stand anywhere in its window: where that is past the
    /// last place that a file has, it is refused.
    fn laid_out(mut self, end: usize) -> Result<Made, Refused> {
        let mut unsaid: Option<Unsaid> = None;
        for window in 0..self.windows.how_many() {
            let one = &self.windows[window];
            if one.is_filled {
                continue;
            }
            // What holds one may be written where it stands once it is over:
            // it has all that is said there, but when there is no room for
            // the window in it, and the file is made again.
            let (mut around, mut base) = (window, 0);
            while let Some((into, at)) = self.windows[around].stands
                && self.windows[around].undo.is_none()
                && !self.more.contains_key(&around)
            {
                (around, base) = (into, base + at);
            }
            let long = self.windows.long(window);
            let said = &self.windows.said(around)[base..base + long];
            let (gaps, end) = gaps(said, &one.held);
            let mut gaps = gaps
                .into_iter()
                .chain(Some(end..long).filter(|after| !after.is_empty()))
                .peekable();
            let Some(first) = gaps.peek().map(|first| first.start) else {
                continue;
            };
            let path = one.of.map(|of| self.values.source().path(of));
            let all = unsaid.get_or_insert(Unsaid {
                count: 0,
                path: path.unwrap_or_default(),
                at: first,
            });
            all.count += gaps.map(|gap| gap.len()).sum::<usize>();
        }
        // What was given beside a value that has no room for it.
        let mut left: Vec<At> = (self.beside.iter())
            .filter(|(_, left)| left.has_bytes())
            .map(|(of, _)| *of)
            .collect();
        left.sort_unstable();
        for of in left {
            let is = self.beside[&of];
            let is = sizes(is.gaps.iter().chain(&is.after).map(Gap::long));
            let why = format!("{is} that no value says are given, and there is no room for them");
            self.drop_beside(of, false, why);
        }
        let found = gathered(self.values.source(), std::mem::take(&mut self.found));
        let mut bases = Vec::with_capacity(self.windows.how_many());
        let mut streams: Vec<Stream> = Vec::new();
        let mut next = self.windows.long(0) as u64 + 1;
        for window in 0..self.windows.how_many() {
            let one = &self.windows[window];
            let stands = one.stands.map(|(window, at)| bases[window] + at as u64);
            bases.push(match (stands, &one.undo) {
                (None, _) => 0,
                (Some(at), None) => at,
                (Some(at), Some(_)) => {
                    let start = next;
                    next += self.windows.long(window) as u64 + 1;
                    let read = at..at + one.takes as u64;
                    streams.push(Stream {
                        start,
                        bytes: self.windows.take(window),
                        read,
                    });
                    start
                }
            });
        }
        let mut spans = Vec::with_capacity(self.nodes.len());
        let mut given = Vec::with_capacity(self.nodes.len());
        let mut places = vec![0; self.nodes.len()];
        // Those that are left to do, the next one last, and those whose end
        // is come to once all that they hold is there.
        enum Step {
            Start(usize),
            End(usize),
        }
        let start = |all: &[usize]| all.iter().rev().map(|one| Step::Start(*one)).collect();
        let mut left: Vec<Step> = start(&self.first);
        while let Some(step) = left.pop() {
            match step {
                Step::Start(index) => {
                    let node = &self.nodes[index];
                    let base: u64 = bases[node.window];
                    places[index] = spans.len();
                    let stands = (
                        base.checked_add(node.start as u64),
                        base.checked_add(node.end as u64),
                    );
                    let (Some(from), Some(to)) = stands else {
                        let why = "it stands past the last place that a file has";
                        return self.at(index, "", why);
                    };
                    spans.push(Span {
                        start: from,
                        end: to,
                        field: node.field,
                        inside: 0,
                    });
                    given.push(node.at);
                    if !node.kids.is_empty() {
                        left.push(Step::End(index));
                        left.extend::<Vec<Step>>(start(&node.kids));
                    }
                }
                Step::End(index) => {
                    let inside = spans.len() - places[index] - 1;
                    spans[places[index]].inside = inside as u32;
                }
            }
        }
        Ok(Made {
            bytes: self.windows.take(0),
            fields: Parsed {
                end,
                spans,
                streams,
            },
            free: self.free.iter().map(|node| places[*node]).collect(),
            lists: self.lists.iter().map(|node| places[*node]).collect(),
            texts: self.whole.iter().map(|node| places[*node]).collect(),
            given,
            computed: self.computed,
            together: self.values.source().together().clone(),
            unsaid,
            dropped: self.dropped,
            found,
            room: self.room,
        })
    }
}

/// What ends a field that holds no other, and how wide it is, when it is read
/// up to that.
pub(super) fn ender(attr: &Attr, what: &What) -> Option<(Terminator, usize)> {
    let (encoding, zero_ended) = match what {
        What::Str {
            encoding,
            zero_ended,
        } => (encoding.as_deref(), *zero_ended),
        _ => (None, false),
    };
    let ender = match &attr.extent {
        Some(Extent::Terminated(ender)) => *ender,
        None if zero_ended => Terminator::new(0),
        _ => return None,
    };
    let width = ender_width(ender.byte, encoding, zero_ended);
    Some((ender, width.into()))
}

/// How many bytes there are in each place.
fn sizes(all: impl Iterator<Item = usize>) -> String {
    let all: Vec<usize> = all.collect();
    match all[..] {
        [] => "none".into(),
        [1] => "1 byte".into(),
        _ => {
            let all: Vec<String> = all.iter().map(usize::to_string).collect();
            format!("{} bytes", all.join(" + "))
        }
    }
}

/// A path and one step more.
pub(super) fn join(path: &str, step: &str) -> String {
    match path.is_empty() || step.is_empty() || step.starts_with('[') {
        true => format!("{path}{step}"),
        false => format!("{path}.{step}"),
    }
}
