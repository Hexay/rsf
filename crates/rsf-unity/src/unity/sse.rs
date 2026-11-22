//! SSE register semantics for code lifted from UnityPlayer.so (`generated/`): a register is four
//! lanes of raw bits; float ops are single IEEE f32 ops, exactly as the player executes them.

pub type X = [u32; 4];

fn f(b: u32) -> f32 {
    f32::from_bits(b)
}

fn lanes(a: X, b: X, op: impl Fn(f32, f32) -> f32) -> X {
    std::array::from_fn(|i| op(f(a[i]), f(b[i])).to_bits())
}

fn low(a: X, b: X, op: impl Fn(f32, f32) -> f32) -> X {
    [op(f(a[0]), f(b[0])).to_bits(), a[1], a[2], a[3]]
}

pub fn movss(d: X, s: X) -> X {
    [s[0], d[1], d[2], d[3]]
}

pub fn load1(s: X) -> X {
    [s[0], 0, 0, 0]
}

pub fn movsd(d: X, s: X) -> X {
    [s[0], s[1], d[2], d[3]]
}

pub fn load2(s: X) -> X {
    [s[0], s[1], 0, 0]
}

pub fn movlhps(d: X, s: X) -> X {
    [d[0], d[1], s[0], s[1]]
}

pub fn movhlps(d: X, s: X) -> X {
    [s[2], s[3], d[2], d[3]]
}

pub fn unpcklps(d: X, s: X) -> X {
    [d[0], s[0], d[1], s[1]]
}

pub fn unpckhps(d: X, s: X) -> X {
    [d[2], s[2], d[3], s[3]]
}

pub fn unpckhpd(d: X, s: X) -> X {
    [d[2], d[3], s[2], s[3]]
}

pub fn shufps(d: X, s: X, imm: u32) -> X {
    let k = |i: u32| ((imm >> (2 * i)) & 3) as usize;
    [d[k(0)], d[k(1)], s[k(2)], s[k(3)]]
}

pub fn pshufd(s: X, imm: u32) -> X {
    std::array::from_fn(|i| s[((imm >> (2 * i)) & 3) as usize])
}

pub fn mulps(d: X, s: X) -> X {
    lanes(d, s, |a, b| a * b)
}

pub fn addps(d: X, s: X) -> X {
    lanes(d, s, |a, b| a + b)
}

pub fn subps(d: X, s: X) -> X {
    lanes(d, s, |a, b| a - b)
}

pub fn divps(d: X, s: X) -> X {
    lanes(d, s, |a, b| a / b)
}

pub fn mulss(d: X, s: X) -> X {
    low(d, s, |a, b| a * b)
}

pub fn addss(d: X, s: X) -> X {
    low(d, s, |a, b| a + b)
}

pub fn subss(d: X, s: X) -> X {
    low(d, s, |a, b| a - b)
}

pub fn divss(d: X, s: X) -> X {
    low(d, s, |a, b| a / b)
}

// gotcha: SSE max/min return the second operand unless the first compares strictly (NaN → src)
pub fn maxps(d: X, s: X) -> X {
    lanes(d, s, |a, b| if a > b { a } else { b })
}

pub fn maxss(d: X, s: X) -> X {
    low(d, s, |a, b| if a > b { a } else { b })
}

pub fn minss(d: X, s: X) -> X {
    low(d, s, |a, b| if a < b { a } else { b })
}

pub fn sqrtps(_d: X, s: X) -> X {
    s.map(|v| f(v).sqrt().to_bits())
}

pub fn sqrtss(d: X, s: X) -> X {
    [f(s[0]).sqrt().to_bits(), d[1], d[2], d[3]]
}

pub fn andps(d: X, s: X) -> X {
    std::array::from_fn(|i| d[i] & s[i])
}

pub fn andnps(d: X, s: X) -> X {
    std::array::from_fn(|i| !d[i] & s[i])
}

pub fn orps(d: X, s: X) -> X {
    std::array::from_fn(|i| d[i] | s[i])
}

pub fn xorps(d: X, s: X) -> X {
    std::array::from_fn(|i| d[i] ^ s[i])
}

pub fn cmpltps(d: X, s: X) -> X {
    std::array::from_fn(|i| if f(d[i]) < f(s[i]) { !0 } else { 0 })
}

pub fn cmpltss(d: X, s: X) -> X {
    [if f(d[0]) < f(s[0]) { !0 } else { 0 }, d[1], d[2], d[3]]
}

pub fn pslld(d: X, n: u32) -> X {
    d.map(|v| v << n)
}

pub fn psrad(d: X, n: u32) -> X {
    d.map(|v| ((v as i32) >> n) as u32)
}

/// `ucomiss b, a; seta`: `a > b`, false when unordered.
pub fn gt(a: u32, b: u32) -> u32 {
    (f(a) > f(b)) as u32
}
