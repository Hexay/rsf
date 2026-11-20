use rsf_server::math::dotnet_sort::sort_by;

#[test]
fn three_elements_are_not_stable() {
    let mut v = [(1, 'a'), (1, 'b'), (0, 'c')];
    sort_by(&mut v, |x, y| x.0.cmp(&y.0));
    assert_eq!(v, [(0, 'c'), (1, 'b'), (1, 'a')]);
}

#[test]
fn insertion_sort_is_stable_and_large_inputs_sort() {
    let mut v: Vec<(i32, usize)> = (0..10).map(|i| (i % 3, i as usize)).collect();
    sort_by(&mut v, |x, y| x.0.cmp(&y.0));
    assert_eq!(v.iter().map(|p| p.1).collect::<Vec<_>>(), [0, 3, 6, 9, 1, 4, 7, 2, 5, 8]);
    let mut big: Vec<i32> = (0..200).map(|i| (i * 7919) % 101).collect();
    sort_by(&mut big, |x, y| x.cmp(y));
    assert!(big.windows(2).all(|w| w[0] <= w[1]));
}
