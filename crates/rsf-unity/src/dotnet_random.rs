//! `System.Random` as Unity's mscorlib ships it (build 26139947): the legacy Knuth subtractive
//! generator (Numerical Recipes ran3, MSEED 161803398), not .NET 6's xoshiro. C#'s unchecked int
//! arithmetic is spelled `wrapping_*`. Oracle proof: tools/mono-oracle `sysrandom`.

const MBIG: i32 = i32::MAX;
const MSEED: i32 = 161_803_398;

#[derive(Debug, Clone)]
pub struct DotnetRandom {
    inext: usize,
    inextp: usize,
    seed_array: [i32; 56],
}

impl DotnetRandom {
    /// port: System.Random..ctor(System.Int32)
    pub fn new(seed: i32) -> Self {
        let mut a = [0i32; 56];
        let mut mj = MSEED.wrapping_sub(if seed == i32::MIN { MBIG } else { seed.abs() });
        a[55] = mj;
        let mut mk = 1i32;
        let mut ii = 0usize;
        for _ in 1..55 {
            ii += 21;
            if ii >= 55 {
                ii -= 55;
            }
            a[ii] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(MBIG);
            }
            mj = a[ii];
        }
        for _ in 1..5 {
            for k in 1..56 {
                let mut n = k + 30;
                if n >= 55 {
                    n -= 55;
                }
                a[k] = a[k].wrapping_sub(a[1 + n]);
                if a[k] < 0 {
                    a[k] = a[k].wrapping_add(MBIG);
                }
            }
        }
        Self { inext: 0, inextp: 21, seed_array: a }
    }

    /// port: System.Random.InternalSample
    fn internal_sample(&mut self) -> i32 {
        let mut inext = self.inext + 1;
        if inext >= 56 {
            inext = 1;
        }
        let mut inextp = self.inextp + 1;
        if inextp >= 56 {
            inextp = 1;
        }
        let mut num = self.seed_array[inext].wrapping_sub(self.seed_array[inextp]);
        if num == MBIG {
            num -= 1;
        }
        if num < 0 {
            num = num.wrapping_add(MBIG);
        }
        self.seed_array[inext] = num;
        self.inext = inext;
        self.inextp = inextp;
        num
    }

    /// port: System.Random.Sample
    fn sample(&mut self) -> f64 {
        f64::from(self.internal_sample()) * (1.0 / f64::from(MBIG))
    }

    /// port: System.Random.GetSampleForLargeRange
    fn sample_for_large_range(&mut self) -> f64 {
        let mut num = self.internal_sample();
        if self.internal_sample() % 2 == 0 {
            num = -num;
        }
        (f64::from(num) + 2_147_483_646.0) / 4_294_967_293.0
    }

    /// port: System.Random.Next()
    #[allow(clippy::should_implement_trait)] // .NET's name; an Iterator would never end
    pub fn next(&mut self) -> i32 {
        self.internal_sample()
    }

    /// port: System.Random.Next(int,int) — panics where vanilla throws (min > max).
    pub fn next_range(&mut self, min: i32, max: i32) -> i32 {
        assert!(min <= max, "System.Random.Next: minValue {min} > maxValue {max}");
        let range = i64::from(max) - i64::from(min);
        if range <= i64::from(MBIG) {
            return (self.sample() * range as f64) as i32 + min; // as-ok: in range, sample < 1
        }
        ((self.sample_for_large_range() * range as f64) as i64 + i64::from(min)) as i32 // as-ok: in range, sample < 1
    }

    /// port: System.Random.Next(int) — panics where vanilla throws (max < 0).
    pub fn next_max(&mut self, max: i32) -> i32 {
        assert!(max >= 0, "System.Random.Next: maxValue {max} < 0");
        (self.sample() * f64::from(max)) as i32 // as-ok: in range, sample < 1
    }

    /// port: System.Random.NextDouble
    pub fn next_double(&mut self) -> f64 {
        self.sample()
    }

    /// port: System.Random.NextBytes(System.Byte[])
    pub fn next_bytes(&mut self, buf: &mut [u8]) {
        for b in buf {
            *b = self.internal_sample() as u8;
        }
    }
}
