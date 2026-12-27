//! What an expression of a layer is worth, beside the field that it is of.

use super::turned::Read;
use super::{Spans, Values};
use crate::expr::{Expr, Value};

impl<'a> Values<'a, Spans<'a>> {
    /// What an expression of the attribute of a field is worth where the
    /// field stands, as what chooses the codec of a layer or what its
    /// encoder is told: nothing when it cannot be worked out.
    pub(crate) fn said_beside(
        &self,
        index: usize,
        read: &Read<'a>,
        expr: &'a Expr,
    ) -> Option<Value> {
        let at = self.beside_field(index, read);
        self.settle(|| self.whole(self.work_out(expr, at)?)).ok()
    }
}
