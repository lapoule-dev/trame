//! What a file holds, told value by value.

use std::cell::OnceCell;

use trame_core::contents::Event;
use trame_core::plan::Parsed;

use crate::{Failed, Parser, Uncomputed, Values};

/// What a file holds, to be told in the order of the file: see
/// [`Parser::told`].
pub struct Told<'a> {
    parser: &'a Parser,
    input: &'a [u8],
    fields: &'a Parsed,
    /// The values in memory, once some had to be made.
    made: OnceCell<Values<'a>>,
}

impl<'a> Told<'a> {
    pub(crate) fn new(parser: &'a Parser, input: &'a [u8], fields: &'a Parsed) -> Told<'a> {
        Told {
            parser,
            input,
            fields,
            made: OnceCell::new(),
        }
    }

    /// Tells each value, and gives the computed instances that are not among
    /// them, as in [`Values`]. They are the values that [`Parser::values`]
    /// gives, and an error is the one that it gives: some values may have been
    /// told before it.
    ///
    /// Text and bytes that need no change are those of the file, or of what
    /// its bytes were decoded to.
    pub fn each<'t>(&'t self, mut to: impl FnMut(Event<'t>)) -> Result<&'t [Uncomputed], Failed> {
        let lowered = &self.parser.lowered;
        let mut told = 0;
        if let Some(pass) = self
            .parser
            .pass
            .as_ref()
            .filter(|_| self.made.get().is_none())
        {
            match pass.tell(lowered, self.fields, self.input, &mut to) {
                Ok(()) => return Ok(&[]),
                Err(stopped) => told = stopped.told,
            }
        }
        // The same values are told again: those that were are passed over.
        let values = match self.made.get() {
            Some(values) => values,
            None => {
                let values = self.parser.values(self.input, self.fields)?;
                self.made.get_or_init(|| values)
            }
        };
        values.contents.root().tell(|event| match told {
            0 => to(event),
            _ => told -= 1,
        });
        Ok(&values.uncomputed)
    }
}
