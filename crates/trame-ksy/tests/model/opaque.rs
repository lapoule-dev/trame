//! Bytes that nothing explains, as a description says them: `-opaque`.

use trame_core::model::What;
use trame_ksy::import::import;
use trame_testing::tables::table;

#[test]
fn a_field_is_said_to_be_explained_by_nothing() {
    table(
        "
        size: 2 => Bytes
        size: 2, -opaque: false => Bytes
        size: 2, -opaque: true => Opaque
        size-eos: true, -opaque: true => Opaque
        terminator: 0, -opaque: true => Opaque
        size: 2, process: zlib, -opaque: true => Opaque
        size: 2, -layers: [gzip], -opaque: true => Opaque
        # As for bytes, something says where they end.
        -opaque: true => attr/bytes with no size
        # What is known of them would be what explains them.
        size: 2, type: str, -opaque: true => opaque/with a type
        type: u1, -opaque: true => opaque/with a type
        contents: ab, -opaque: true => opaque/with a type
        type: u1, -opaque: false => Number(Exact(U8))
        size: 2, -opaque: 1 => opaque/not a truth
        size: 2, -opaqe: true => unknown key/-opaqe
        size: 2, -Opaque: true => unknown key/-Opaque
        ",
        |cells| {
            let source = format!("{{meta: {{id: t}}, seq: [{{id: a, {}}}]}}", cells[0]);
            match import(&source) {
                Ok(ty) => match &ty.seq[0].what {
                    What::Number(number) => format!("Number({number:?})"),
                    what => format!("{what:?}"),
                },
                Err(why) => why.construct,
            }
        },
    );
    let misplaced = import("{meta: {id: t}, types: {u: {-opaque: true}}}");
    assert_eq!(misplaced.unwrap_err().construct, "misplaced key/-opaque");
}
