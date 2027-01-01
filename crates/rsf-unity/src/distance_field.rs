//! `DistanceField`: on a square grid the signed distance in texels to the nearest border texel of a
//! mask (inside negative), blurred once, and the unit vectors towards that border. `TerrainTexturing`
//! makes the shore map of it; server (`world::shore_map`) and client (`water::shore`) share it.
//! The jobs are Burst `FloatMode.Fast`: sums and fused steps follow lib_burst_generated.so's AVX2 code, not the C#.

const OFFSETS: [isize; 7] = [-6, -4, -2, 0, 2, 4, 6];
const WEIGHTS: [f32; 7] = [1.0 / 32.0, 7.0 / 64.0, 7.0 / 32.0, 9.0 / 32.0, 7.0 / 32.0, 7.0 / 64.0, 1.0 / 32.0];
const DIAGONAL: f32 = std::f32::consts::SQRT_2;

/// port: Mathf.ClosestPowerOfTwo
#[cover]
pub fn closest_power_of_two(v: usize) -> usize {
    let up = v.next_power_of_two();
    if up - v <= v - up / 2 { up } else { up / 2 }
}

/// `JobsUtility.JobWorkerCount` on this machine: a thread less than it has.
pub fn job_workers() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get() - 1).max(1)
}

/// Both halves of `TerrainTexturing.GenerateShoreVector`'s result, before its topology pass:
/// blurred distances, and per texel (direction x, y, distance, 0).
pub fn field(size: usize, inside: &[bool], workers: usize) -> (Vec<f32>, Vec<[f32; 4]>) {
    let mut distances = generate(size, inside);
    gaussian_blur(size, &mut distances);
    let vectors = generate_vectors(size, &distances, workers);
    (distances, vectors)
}

/// port: DistanceField.GenerateNative — `GenerateJob`: seeds are inside texels with an outside
/// neighbour, none on the two last rows and columns.
#[cover]
pub fn generate(size: usize, inside: &[bool]) -> Vec<f32> {
    let w = size + 2;
    let mut near = vec![(-1i32, -1i32); w * w];
    let mut dist = vec![f32::INFINITY; w * w];
    for z in 1..size.saturating_sub(2) {
        for x in 1..size - 2 {
            let i = z * size + x;
            if inside[i] && !(inside[i - 1] && inside[i + 1] && inside[i - size] && inside[i + size]) {
                let p = (z + 1) * w + x + 1;
                near[p] = (x as i32 + 1, z as i32 + 1);
                dist[p] = 0.0;
            }
        }
    }
    let mut relax = |x: usize, z: usize, from: [(usize, f32); 4]| {
        let p = z * w + x;
        for (q, step) in from {
            if dist[q] + step < dist[p] {
                near[p] = near[q];
                let (dx, dz) = (x as i32 - near[q].0, z as i32 - near[q].1);
                dist[p] = ((dx * dx + dz * dz) as f32).sqrt();
            }
        }
    };
    for z in 1..w - 1 {
        for x in 1..w - 1 {
            let (p, up) = (z * w + x, (z - 1) * w + x);
            relax(x, z, [(up - 1, DIAGONAL), (up, 1.0), (up + 1, DIAGONAL), (p - 1, 1.0)]);
        }
    }
    for z in (1..w - 1).rev() {
        for x in (1..w - 1).rev() {
            let (p, down) = (z * w + x, (z + 1) * w + x);
            // vanilla: the last diagonal steps 1, not √2
            relax(x, z, [(p + 1, 1.0), (down - 1, DIAGONAL), (down, 1.0), (down + 1, 1.0)]);
        }
    }
    let signed = |i: usize| {
        let d = dist[(i / size + 1) * w + i % size + 1];
        if inside[i] { -d } else { d }
    };
    (0..size * size).map(signed).collect()
}

/// port: DistanceField.ApplyGaussianBlurNative — `GaussianBlurJob`, one step.
#[cover]
pub fn gaussian_blur(size: usize, d: &mut [f32]) {
    let tap = |at: usize, o: isize| at.saturating_add_signed(o).min(size - 1);
    let blur = |taps: [usize; 7], src: &[f32]| (1..7).fold(src[taps[0]] * WEIGHTS[0], |s, k| src[taps[k]].mul_add(WEIGHTS[k], s));
    let rows: Vec<f32> = (0..size * size).map(|i| blur(OFFSETS.map(|o| i - i % size + tap(i % size, o)), d)).collect();
    for (i, out) in d.iter_mut().enumerate() {
        *out = blur(OFFSETS.map(|o| tap(i / size, o) * size + i % size), &rows);
    }
}

/// `1 / v` as Burst's fast mode divides: `rcpps` and one Newton step. Gotcha: `rcpps` differs by CPU, in vanilla too.
fn reciprocal(v: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    let r = {
        use core::arch::x86_64::{_mm_cvtss_f32, _mm_rcp_ss, _mm_set_ss};
        // SAFETY: SSE is part of x86_64's baseline
        #[allow(unused_unsafe)]
        unsafe { _mm_cvtss_f32(_mm_rcp_ss(_mm_set_ss(v))) }
    };
    #[cfg(not(target_arch = "x86_64"))]
    let r = 1.0 / v;
    let error = r.mul_add(v, -1.0);
    (-error).mul_add(r, r)
}

/// port: DistanceField.GenerateVectorsNative — `SobelGradientsJob`, then `FixBoundaryGradientsJob`
/// (edge texels copy their inner neighbour, distance included). Gotcha: each batch's last `len % 4` texels take
/// Burst's scalar code, and batches are `JobEx.GetBatchSize`: a few last bits depend on the machine's `workers`.
#[cover]
pub fn generate_vectors(size: usize, d: &[f32], workers: usize) -> Vec<[f32; 4]> {
    let (last, len) = (size - 1, size * size);
    let batch = (len / workers.max(1)).max(64);
    let vectorized = |i: usize| i % batch < (len - i / batch * batch).min(batch) & !3;
    let sobel = |i: usize| {
        let (x, z) = (i % size, i / size);
        let (x0, x1) = (x.saturating_sub(1), (x + 1).min(last));
        let (z0, z1) = (z.saturating_sub(1), (z + 1).min(last));
        let at = |x: usize, z: usize| d[z * size + x];
        let (dx, dz, far) = (at(x1, z) - at(x0, z), at(x, z1) - at(x, z0), at(x1, z1));
        let (ex, ez) = (at(x1, z0) - (at(x0, z0) + at(x0, z1)), at(x0, z1) - (at(x0, z0) + at(x1, z0)));
        let (gx, gz, length, inverse);
        if vectorized(i) {
            (gx, gz) = (dx.mul_add(2.0, far + ex), far + dz.mul_add(2.0, ez));
            length = gx.mul_add(gx, gz * gz).sqrt();
            inverse = reciprocal(length);
        } else {
            (gx, gz) = ((ex + 2.0 * dx) + far, (ez + far) + 2.0 * dz);
            length = (gx * gx + gz * gz).sqrt();
            inverse = 1.0 / length;
        }
        let [nx, nz] = if length > 1e-5 { [-gx * inverse, -gz * inverse] } else { [0.0; 2] };
        [nx, nz, d[i], 0.0]
    };
    let mut v: Vec<[f32; 4]> = (0..len).map(sobel).collect();
    for x in 1..last {
        v[x] = v[size + x];
        v[last * size + x] = v[(last - 1) * size + x];
    }
    for z in 0..size {
        v[z * size] = v[z * size + 1];
        v[z * size + last] = v[z * size + last - 1];
    }
    v
}
