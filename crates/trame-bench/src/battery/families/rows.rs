//! Rows: records of one fixed size, to the end of the file.

use trame_core::write::Put;

use super::{Ask, bits, plain, sized};
use crate::battery::piece::{Bound, Held, Names, Piece, held};
use crate::battery::rng::Rng;
use crate::battery::say::{all, times, user};
use trame_core::prim::Order;

/// Structures of one type to the end of the stream, `most` of them at most
/// and one at least.
pub fn to_the_end(names: &mut Names, row: &Held, most: usize) -> Piece {
    let list = names.next("rows");
    let seq = vec![all(user(&list, &row.id))];
    let values = row.values.clone();
    let mut piece = Piece::of(seq, move |draw| {
        let count = draw.some(1, most);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![(list.clone(), Put::List(all?.into()))])
    });
    piece.to_end = true;
    piece.with(row)
}

/// A row: a few numbers. At level 2 it holds bit fields and a fixed number
/// of smaller records too.
fn row(rng: &mut Rng, names: &mut Names, level: u8) -> Result<Held, Bound> {
    let mut pieces = vec![plain::few(rng, names, 2, 6)];
    if level == 2 {
        let order = *rng.pick(&[Order::Big, Order::Little]);
        pieces.push(bits::group(rng, names, order, 2));
        let cell = held(&names.next("cell"), vec![plain::few(rng, names, 1, 3)])?;
        let (cells, fixed) = (names.next("cells"), rng.count(2, 5));
        let values = cell.values.clone();
        let seq = vec![times(user(&cells, &cell.id), &fixed.to_string())];
        let listed = Piece::of(seq, move |draw| {
            let all: Result<Vec<Put>, String> = (0..fixed).map(|_| values(draw)).collect();
            Ok(vec![(cells.clone(), Put::List(all?.into()))])
        });
        pieces.push(listed.with(&cell));
    }
    held(&names.next("row"), pieces)
}

/// Rows to the end of the file. When something follows, they are to the end
/// of a part whose size a number says.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let row = row(rng, names, ask.level)?;
    let rows = to_the_end(names, &row, if ask.level == 1 { 150 } else { 60 });
    let words = match ask.level {
        1 => "rows of a few numbers, to the end",
        _ => "rows of numbers, bit fields and a fixed number of cells, to the end",
    };
    if ask.last {
        return Ok(rows.note(words));
    }
    let part = held(&names.next("table"), vec![rows])?;
    Ok(sized::part_of(rng, names, &part)
        .note(words)
        .note("in a part whose size a number says"))
}
