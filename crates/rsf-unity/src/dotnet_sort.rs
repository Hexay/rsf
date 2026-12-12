//! `List<T>.Sort(Comparison<T>)` as Mono's reference-source `ArraySortHelper` runs it:
//! introsort, insertion sort up to 16 elements, a 3-element sorting network — not stable, so
//! ties land where vanilla's land.

use std::cmp::Ordering;

const INTROSORT_SIZE_THRESHOLD: usize = 16;

/// port: ArraySortHelper.IntrospectiveSort(T[],int,int,Comparison)
#[cover]
pub fn sort_by<T>(keys: &mut [T], mut cmp: impl FnMut(&T, &T) -> Ordering) {
    if keys.len() < 2 {
        return;
    }
    let depth = 2 * floor_log2(keys.len());
    intro_sort(keys, 0, keys.len() - 1, depth, &mut cmp);
}

/// port: IntrospectiveSortUtilities.FloorLog2PlusOne (it counts bits: 1 → 1).
#[cover]
fn floor_log2(mut n: usize) -> usize {
    let mut r = 0;
    while n >= 1 {
        r += 1;
        n /= 2;
    }
    r
}

fn swap_if_greater<T>(k: &mut [T], cmp: &mut impl FnMut(&T, &T) -> Ordering, a: usize, b: usize) {
    if a != b && cmp(&k[a], &k[b]) == Ordering::Greater {
        k.swap(a, b);
    }
}

fn intro_sort<T>(k: &mut [T], lo: usize, mut hi: usize, mut depth: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    while hi > lo {
        let size = hi - lo + 1;
        if size <= INTROSORT_SIZE_THRESHOLD {
            match size {
                2 => swap_if_greater(k, cmp, lo, hi),
                3 => {
                    swap_if_greater(k, cmp, lo, hi - 1);
                    swap_if_greater(k, cmp, lo, hi);
                    swap_if_greater(k, cmp, hi - 1, hi);
                }
                _ => insertion_sort(k, lo, hi, cmp),
            }
            return;
        }
        if depth == 0 {
            heapsort(k, lo, hi, cmp);
            return;
        }
        depth -= 1;
        let p = pick_pivot_and_partition(k, lo, hi, cmp);
        intro_sort(k, p + 1, hi, depth, cmp);
        hi = p - 1;
    }
}

fn pick_pivot_and_partition<T>(k: &mut [T], lo: usize, hi: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) -> usize {
    let mid = lo + ((hi - lo) >> 1);
    swap_if_greater(k, cmp, lo, mid);
    swap_if_greater(k, cmp, lo, hi);
    swap_if_greater(k, cmp, mid, hi);
    k.swap(mid, hi - 1);
    let pivot = hi - 1;
    let (mut left, mut right) = (lo, hi - 1);
    while left < right {
        left += 1;
        while cmp(&k[left], &k[pivot]) == Ordering::Less {
            left += 1;
        }
        right -= 1;
        while cmp(&k[pivot], &k[right]) == Ordering::Less {
            right -= 1;
        }
        if left >= right {
            break;
        }
        k.swap(left, right);
    }
    k.swap(left, hi - 1);
    left
}

fn insertion_sort<T>(k: &mut [T], lo: usize, hi: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    for i in lo..hi {
        let mut j = i as isize;
        while j >= lo as isize && cmp(&k[j as usize + 1], &k[j as usize]) == Ordering::Less {
            k.swap(j as usize + 1, j as usize);
            j -= 1;
        }
    }
}

fn heapsort<T>(k: &mut [T], lo: usize, hi: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    let n = hi - lo + 1;
    for i in (1..=n / 2).rev() {
        down_heap(k, i, n, lo, cmp);
    }
    for i in (2..=n).rev() {
        k.swap(lo, lo + i - 1);
        down_heap(k, 1, i - 1, lo, cmp);
    }
}

fn down_heap<T>(k: &mut [T], mut i: usize, n: usize, lo: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    while i <= n / 2 {
        let mut child = 2 * i;
        if child < n && cmp(&k[lo + child - 1], &k[lo + child]) == Ordering::Less {
            child += 1;
        }
        if cmp(&k[lo + i - 1], &k[lo + child - 1]) != Ordering::Less {
            break;
        }
        k.swap(lo + i - 1, lo + child - 1);
        i = child;
    }
}
