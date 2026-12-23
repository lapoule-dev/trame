//! What a mutation run of the reader of the stored form left standing.

use trame_core::expr::parse_stored;

/// Where an expression is to start and an operator stands, the error is
/// told at the place of that operator, not at what follows it.
#[test]
fn an_operator_where_an_expression_starts_is_told_at_its_own_place() {
    for (src, at) in [(")", 0), ("(a + ))", 5), ("[1, ]", 4), ("x.f(*)", 4)] {
        let error = parse_stored(src).unwrap_err();
        assert_eq!(
            (error.msg.as_str(), error.pos),
            ("unexpected token", at),
            "{src}"
        );
    }
}
