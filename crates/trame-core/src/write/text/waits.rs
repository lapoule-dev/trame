//! What rests on the bytes that follow, while a text is written.

use std::rc::Rc;

use super::{Frame, Has, Taken};

/// Something that rests on what follows a place.
#[derive(Clone)]
pub(super) struct Wait<'a> {
    pub at: usize,
    pub has: Has<'a>,
    pub frame: Rc<Frame<'a>>,
    /// The innermost choice that it was written in.
    pub by: Option<Taken>,
    /// Whether it says that what was written may be read as something else.
    /// Without that, a value is better written in another way.
    pub doubt: bool,
    /// How many choices had been made.
    pub made: u64,
}

/// All that waits. As many as there are pieces may wait at one place, and
/// each piece is one to go back to: so what waits there is shared, and is not
/// copied.
#[derive(Clone, Default)]
pub(super) struct Waits<'a>(Option<Rc<Node<'a>>>);

struct Node<'a> {
    wait: Wait<'a>,
    before: Waits<'a>,
}

impl<'a> Waits<'a> {
    pub fn push(&mut self, wait: Wait<'a>) {
        let before = std::mem::take(self);
        self.0 = Some(Rc::new(Node { wait, before }));
    }

    /// The last one first.
    pub fn iter(&self) -> impl Iterator<Item = &Wait<'a>> {
        self.nodes().map(|node| &node.wait)
    }

    fn nodes(&self) -> impl Iterator<Item = &Rc<Node<'a>>> {
        std::iter::successors(self.0.as_ref(), |node| node.before.0.as_ref())
    }

    /// Keeps some of them. The first one is asked for first.
    pub fn retain(&mut self, mut is_kept: impl FnMut(&Wait<'a>) -> bool) {
        let all: Vec<_> = self.nodes().collect();
        let mut kept = Waits::default();
        let mut is_same = true;
        for node in all.into_iter().rev() {
            match is_kept(&node.wait) {
                true if is_same => kept = Waits(Some(Rc::clone(node))),
                true => kept.push(node.wait.clone()),
                false => is_same = false,
            }
        }
        *self = kept;
    }
}

impl Drop for Waits<'_> {
    /// One after the other: they are too many to be dropped one inside the
    /// other.
    fn drop(&mut self) {
        let mut next = self.0.take();
        while let Some(mut node) = next.and_then(Rc::into_inner) {
            next = node.before.0.take();
        }
    }
}
