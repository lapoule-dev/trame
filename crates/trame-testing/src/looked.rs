//! What a file says of itself, looked for in two ways.

use trame_cli::Parser;
use trame_core::lower::Given;
use trame_core::model::Library;
use trame_core::plan::Functions;
use trame_core::write::Writer;

/// What was looked at so far.
#[derive(Clone, Copy, Debug, Default)]
pub struct Looked {
    /// The files, those with other bytes included.
    pub files: usize,
    /// Those of which something is not so.
    pub wrong: usize,
    /// Their fields, and of how many the evaluator was asked.
    pub fields: usize,
    pub asked: usize,
}

/// Holds that what is made ready of a description finds all that is not so in
/// a file, as the evaluator does: in the file as it is read, then with each of
/// its bytes, and of those that are decoded from them, another than it was
/// read with. Its fields are then those of another file, and what is said of
/// them is not so here and there.
#[track_caller]
pub fn alike(
    parser: &Parser,
    library: &Library,
    functions: &Functions,
    input: &[u8],
    looked: &mut Looked,
) {
    let Ok(Some(parsed)) = parser.fields(input) else {
        return;
    };
    let given = Given::of(library, &[]).map_or(Vec::new(), |given| given.values().to_vec());
    let writer = Writer::new(library, parser.lowered(), given).with_functions(functions);
    let other = writer.clone().by_evaluator();
    let mut hold = |input: &[u8], parsed: &_| {
        let wrong = writer.not_so(input, parsed);
        assert_eq!(wrong, other.not_so(input, parsed), "{input:02x?}");
        let held = writer.relations(input, parsed);
        assert_eq!(held, other.relations(input, parsed), "{input:02x?}");
        looked.files += 1;
        looked.wrong += usize::from(!wrong.is_empty());
    };
    hold(input, &parsed);
    let change = |byte: &mut u8, at: usize| *byte ^= [1, 0x80, 0xff, 2][at % 4];
    for at in 0..input.len() {
        let mut bytes = input.to_vec();
        change(&mut bytes[at], at);
        hold(&bytes, &parsed);
    }
    for stream in 0..parsed.streams.len() {
        for at in 0..parsed.streams[stream].bytes.len() {
            let mut parsed = parsed.clone();
            change(&mut parsed.streams[stream].bytes[at], at);
            hold(input, &parsed);
        }
    }
    looked.fields += parsed.spans.len();
    looked.asked += writer.asked_again(input, &parsed);
}
