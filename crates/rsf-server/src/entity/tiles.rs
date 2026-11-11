//! The cell offsets a visibility radius covers.

/// Appends `x` unless present: vanilla's `ListHashSet`/`HashSet` insertion order.
pub fn push_unique<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}

/// port: NetworkVisibilityGrid.GenerateTileOffsetsUncached — a midpoint-circle disc, ordered by
/// squared distance; ties keep first-insertion order, as C#'s stable `OrderBy` over a HashSet that
/// was never removed from.
#[crate::probe::hit]
pub fn tile_offsets(radius: i32) -> Vec<(i32, i32)> {
    if radius <= 1 {
        return vec![(0, 0)];
    }
    let mut set: Vec<(i32, i32)> = Vec::new();
    let (mut x, mut y, mut err_step, mut dy, mut err) = (radius, 0, 1 - (radius << 1), 0, 0);
    while x >= y {
        for i in -x..=x {
            push_unique(&mut set, (i, y));
            push_unique(&mut set, (i, -y));
        }
        for j in -y..=y {
            push_unique(&mut set, (j, x));
            push_unique(&mut set, (j, -x));
        }
        y += 1;
        err += dy;
        dy += 2;
        if (err << 1) + err_step > 0 {
            x -= 1;
            err += err_step;
            err_step += 2;
        }
    }
    set.sort_by_key(|&(a, b)| a * a + b * b);
    set
}
