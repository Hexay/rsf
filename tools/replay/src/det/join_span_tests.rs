use super::*;

/// `(stream, send)`.
type S = (u64, &'static str);

fn judged(a: &[S], b: &[S]) -> Result<usize, Fault> {
    judge(a, b, |x| Some(x.0))
}

#[test]
fn span_runs_from_the_first_start_loading_to_the_next_finish_loading() {
    let r = [None, Some(START_LOADING), None, Some(START_LOADING), None, Some(FINISH_LOADING), None, Some(FINISH_LOADING)];
    assert_eq!(span(&r, |x| *x), Some((2, 5)));
    assert_eq!(span(&r[..4], |x| *x), None, "no FinishLoading: judged exactly");
    assert_eq!(span(&r[5..], |x| *x), None, "no StartLoading");
}

#[test]
fn interleaving_that_keeps_every_stream_in_order_passes() {
    let a = [(1, "a"), (2, "x"), (1, "b"), (3, "p"), (2, "y")];
    let b = [(2, "x"), (3, "p"), (1, "a"), (2, "y"), (1, "b")];
    assert_eq!(judged(&a, &b), Ok(5));
    assert_eq!(judged(&a, &a), Ok(0));
}

#[test]
fn an_in_stream_swap_a_missing_send_and_an_extra_one_fail() {
    let a = [(1, "a"), (2, "x"), (1, "b")];
    let swap = judged(&a, &[(1, "b"), (2, "x"), (1, "a")]).unwrap_err();
    assert_eq!((swap.stream, swap.kind, swap.van, swap.ours), (Some(1), Kind::OutOfOrder, Some(0), Some(0)));
    let missing = judged(&a, &[(2, "x"), (1, "a")]).unwrap_err();
    assert_eq!((missing.stream, missing.kind, missing.van, missing.ours), (Some(1), Kind::Missing, Some(2), None));
    let extra = judged(&a, &[(1, "a"), (2, "x"), (2, "z"), (1, "b")]).unwrap_err();
    assert_eq!((extra.stream, extra.kind, extra.ours), (Some(2), Kind::Extra, Some(2)));
    let changed = judged(&a, &[(1, "a"), (2, "X"), (1, "b")]).unwrap_err();
    assert_eq!((changed.stream, changed.kind), (Some(2), Kind::Missing));
}

#[test]
fn the_earliest_fault_on_either_side_is_named() {
    let a = [(1, "a"), (2, "x"), (3, "p")];
    let f = judged(&a, &[(3, "q"), (1, "a"), (2, "x")]).unwrap_err();
    assert_eq!((f.stream, f.ours), (Some(3), Some(0)));
}
