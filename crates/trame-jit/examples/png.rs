//! The layout of PNG written as a plan, compiled to machine code and run
//! over a file.
//!
//! ```sh
//! cargo run --release -p trame-jit --example png -- crates/trame-core/tests/data/tiny.png
//! ```

use trame_core::plan::build::*;
use trame_core::plan::{Plan, Rule};
use trame_core::prim::Prim;
use trame_jit::Program;

/// PNG: a signature, then chunks to the end of the file. A chunk is a
/// length, a type, that many bytes of data and a checksum.
fn png() -> Plan {
    let fields = ["signature", "chunk", "length", "type", "data", "crc"];
    let file = seq([
        field(0, lit(b"\x89PNG\r\n\x1a\n")),
        many1(call(1, [])),
        end(),
    ]);
    let chunk = field(
        1,
        seq([
            field(2, keep(Prim::U32Be, 0)), // the length goes to slot 0
            field(3, skip(4)),
            field(4, skip(slot(0))), // and says how long the data is
            field(5, prim(Prim::U32Be)),
        ]),
    );
    let rule = |name: &str, slots, body| Rule {
        name: name.into(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: vec![rule("png", 0, file), rule("chunk", 1, chunk)],
        fields: fields.map(String::from).to_vec(),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: png <file>")?;
    let bytes = std::fs::read(&path)?;
    let plan = png();
    // Machine code for this layout, generated now.
    let program = Program::compile(&plan)?;
    let Some(parsed) = program.run(&bytes)? else {
        return Err(format!("{path} does not follow the layout of PNG").into());
    };
    for span in &parsed.spans {
        let name = &plan.fields[span.field as usize];
        println!("{:>6}..{:<6} {name}", span.start, span.end);
    }
    Ok(())
}
