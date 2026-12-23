//! Instances that are read and have no position.
//!
//! Kaitai's guide says that `pos` gives the position an instance is read
//! from, and nothing of an instance that has none; its test suite has no
//! such instance. The reading taken here is the one that needs nothing
//! added: with no position the instance is read where its stream stands
//! when it is asked for. A plan cannot know where that is, since Kaitai
//! reads an instance when a program asks.
//!
//! It need not know when the instance takes no byte from there: nothing,
//! or a structure with nothing in its sequence, is the same wherever it
//! is read. That is what descriptions write with no position: a size of
//! 0 that only names a place, a structure that is computed values of the
//! numbers it is handed (`flags_obj`), structures that go elsewhere by
//! instances of their own. Such an instance is read where the plan
//! stands, or, with an `io`, at the start of the stream that names: a
//! structure it reads has that stream for its own, and its instances
//! count their positions there.
//!
//! One that would take bytes stays refused under the name it had. One
//! that takes none and is repeated to the end of its stream, or until a
//! condition holds, is refused by a name of its own: how many times it is
//! there depends on the place, or cannot be counted by a plan, in which a
//! repetition that is not counted must move forward.

use crate::expr::Expr;
use crate::model::{Attr, Extent, Repeat, Size, What};
use crate::plan::Num;

use super::Lowerer;
use super::instances::Away;
use super::scope::Scope;

const TAKES: &str = "instance/with no position";

const TO_THE_END: &str = "instance/with no position, repeated to the end of its stream";

const UNTIL: &str = "instance/with no position, repeated until a condition";

impl Lowerer<'_> {
    /// Where an instance with no position is read, when what it reads
    /// takes no byte: `stream` is where the stream that `io` names starts
    /// and how many bytes it has.
    pub(super) fn wherever(
        &mut self,
        scope: &mut Scope,
        stream: Option<(Num, Num)>,
        attr: &Attr,
    ) -> Option<Away> {
        if let Some(construct) = self.stands_somewhere(scope.ty, attr) {
            self.refuse(scope, construct);
            return None;
        }
        Some(match stream {
            None => Away {
                pos: Num::Pos,
                end: Num::Pos + Num::Left,
                good: None,
                stream: None,
            },
            Some((start, size)) => Away {
                pos: start.clone(),
                end: start.clone() + size,
                good: None,
                stream: Some(start),
            },
        })
    }

    /// Why what an instance reads depends on where its stream stands.
    /// Nothing when it does not: it takes no byte, as many times as a
    /// number says.
    fn stands_somewhere(&self, ty: usize, attr: &Attr) -> Option<&'static str> {
        // A type that is not found is refused where it is read.
        let empty = |what: &What| match what {
            What::User { path, .. } => {
                let found = self.find_type(ty, path);
                found.is_none_or(|callee| self.nodes[callee].ty.seq.is_empty())
            }
            _ => false,
        };
        let nothing = match (&attr.extent, &attr.what) {
            (Some(Extent::Sized { size, .. }), _) => matches!(size, Size::Bytes(Expr::Int(0))),
            (Some(Extent::Terminated(_)), _) => false,
            // With no case for the value nothing is read.
            (None, What::Switch(choice)) => choice.cases.iter().all(|(_, what)| empty(what)),
            (None, what) => empty(what),
        };
        match attr.repeat {
            _ if !nothing => Some(TAKES),
            None | Some(Repeat::Times(_)) => None,
            Some(Repeat::Until(_)) => Some(UNTIL),
            Some(Repeat::ToEnd | Repeat::Many { .. }) => Some(TO_THE_END),
        }
    }
}
