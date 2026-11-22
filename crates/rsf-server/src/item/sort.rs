//! `List<T>.Sort(IComparer<T>)` as Mono's reference-source `ArraySortHelper<T>.IntrospectiveSort`:
//! unstable, so equal elements land where vanilla's land only with the same algorithm.

use std::cmp::Ordering;

/// port: ArraySortHelper.IntrospectiveSort(T[],int,int,Comparison) — `depthLimit` = 2·FloorLog2 of the list's backing
/// array; vanilla's pooled list's capacity is unknown, its count stands in (it only bounds the
/// heapsort fallback, never reached by containers' sizes with median-of-three pivots).
#[crate::probe::hit]
pub fn introsort<T>(keys: &mut [T], cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    if keys.len() < 2 {
        return;
    }
    let depth = 2 * floor_log2(keys.len());
    intro(keys, 0, keys.len() as isize - 1, depth, cmp);
}

fn floor_log2(mut n: usize) -> i32 {
    let mut r = 0;
    while n >= 1 {
        r += 1;
        n /= 2;
    }
    r
}

fn gt<T>(k: &[T], a: isize, b: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) -> bool {
    cmp(&k[a as usize], &k[b as usize]) == Ordering::Greater
}

fn lt<T>(x: &T, y: &T, cmp: &mut impl FnMut(&T, &T) -> Ordering) -> bool {
    cmp(x, y) == Ordering::Less
}

fn swap_if_greater<T>(k: &mut [T], a: isize, b: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    if a != b && gt(k, a, b, cmp) {
        k.swap(a as usize, b as usize);
    }
}

fn intro<T>(k: &mut [T], lo: isize, mut hi: isize, mut depth: i32, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    while hi > lo {
        let size = hi - lo + 1;
        if size <= 16 {
            match size {
                1 => {}
                2 => swap_if_greater(k, lo, hi, cmp),
                3 => {
                    swap_if_greater(k, lo, hi - 1, cmp);
                    swap_if_greater(k, lo, hi, cmp);
                    swap_if_greater(k, hi - 1, hi, cmp);
                }
                _ => insertion(k, lo, hi, cmp),
            }
            return;
        }
        if depth == 0 {
            heapsort(k, lo, hi, cmp);
            return;
        }
        depth -= 1;
        let p = partition(k, lo, hi, cmp);
        intro(k, p + 1, hi, depth, cmp);
        hi = p - 1;
    }
}

fn partition<T>(k: &mut [T], lo: isize, hi: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) -> isize {
    let mid = lo + ((hi - lo) >> 1);
    swap_if_greater(k, lo, mid, cmp);
    swap_if_greater(k, lo, hi, cmp);
    swap_if_greater(k, mid, hi, cmp);
    k.swap(mid as usize, (hi - 1) as usize);
    let pivot = (hi - 1) as usize;
    let (mut left, mut right) = (lo, hi - 1);
    while left < right {
        left += 1;
        while lt(&k[left as usize], &k[pivot], cmp) {
            left += 1;
        }
        right -= 1;
        while lt(&k[pivot], &k[right as usize], cmp) {
            right -= 1;
        }
        if left >= right {
            break;
        }
        k.swap(left as usize, right as usize);
    }
    k.swap(left as usize, (hi - 1) as usize);
    left
}

fn insertion<T>(k: &mut [T], lo: isize, hi: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    for i in lo..hi {
        let mut j = i;
        while j >= lo && lt(&k[(j + 1) as usize], &k[j as usize], cmp) {
            k.swap((j + 1) as usize, j as usize);
            j -= 1;
        }
    }
}

fn heapsort<T>(k: &mut [T], lo: isize, hi: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    let n = hi - lo + 1;
    for i in (1..=n >> 1).rev() {
        down_heap(k, i, n, lo, cmp);
    }
    for i in (2..=n).rev() {
        k.swap(lo as usize, (lo + i - 1) as usize);
        down_heap(k, 1, i - 1, lo, cmp);
    }
}

fn down_heap<T>(k: &mut [T], mut i: isize, n: isize, lo: isize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    while i <= n >> 1 {
        let mut child = 2 * i;
        if child < n && lt(&k[(lo + child - 1) as usize], &k[(lo + child) as usize], cmp) {
            child += 1;
        }
        if !lt(&k[(lo + i - 1) as usize], &k[(lo + child - 1) as usize], cmp) {
            break;
        }
        k.swap((lo + i - 1) as usize, (lo + child - 1) as usize);
        i = child;
    }
}
