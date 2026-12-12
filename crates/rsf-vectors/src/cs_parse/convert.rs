//! mscorlib's `Number.NumberToDouble` (18 digits, its own rounding), `NumberBufferToDecimal` and
//! `DecCalc.VarR8FromDec`, bit for bit.

use super::Buffer;

/// A C# `decimal`: 96-bit magnitude (`hi:lo`), scale 0–28, sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub lo: u64,
    pub hi: u32,
    pub scale: u8,
    pub neg: bool,
}

impl Decimal {
    /// port: DecCalc.VarR8FromDec (`(float)decimal` is this, then the double's cast).
    pub fn to_f64(self) -> f64 {
        let d = (self.lo as f64 + f64::from(self.hi) * 1.844_674_407_370_955_2e19) / POW10_F64[usize::from(self.scale)];
        if self.neg { -d } else { d }
    }

    /// The integer part, toward zero (`(int)decimal` before its range check).
    pub fn trunc(self) -> i128 {
        let m = (i128::from(self.hi) << 64 | i128::from(self.lo)) / 10i128.pow(u32::from(self.scale));
        if self.neg { -m } else { m }
    }
}

const POW10_F64: [f64; 29] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25,
    1e26, 1e27, 1e28,
];

const VAL64_POW10: [u64; 30] = [
    11529215046068469760, 14411518807585587200, 18014398509481984000, 11258999068426240000, 14073748835532800000, 17592186044416000000,
    10995116277760000000, 13743895347200000000, 17179869184000000000, 10737418240000000000, 13421772800000000000, 16777216000000000000,
    10485760000000000000, 13107200000000000000, 16384000000000000000, 14757395258967641293, 11805916207174113035, 9444732965739290428,
    15111572745182864686, 12089258196146291749, 9671406556917033399, 15474250491067253438, 12379400392853802751, 9903520314283042201,
    15845632502852867522, 12676506002282294018, 10141204801825835215, 16225927682921336344, 12980742146337069075, 10384593717069655260,
];

const EXP64_POW10: [i32; 15] = [4, 7, 10, 14, 17, 20, 24, 27, 30, 34, 37, 40, 44, 47, 50];

const VAL64_POW10_BY16: [u64; 42] = [
    10240000000000000000, 11368683772161602974, 12621774483536188886, 14012984643248170708, 15557538194652854266, 17272337110188889248,
    9588073174409622172, 10644899600020376798, 11818212630765741798, 13120851772591970216, 14567071740625403792, 16172698447808779622,
    17955302187076837696, 9967194951097567532, 11065809325636130658, 12285516299433008778, 13639663065038175358, 15143067982934716296,
    16812182738118149112, 9332636185032188787, 10361307573072618722, 16615349947311448416, 14965776766268445891, 13479973333575319909,
    12141680576410806707, 10936253623915059637, 9850501549098619819, 17745086042373215136, 15983352577617880260, 14396524142538228461,
    12967236152753103031, 11679847981112819795, 10520271803096747049, 9475818434452569218, 17070116948172427008, 15375394465392026135,
    13848924157002783096, 12474001934591998882, 11235582092889474480, 10120112665365530972, 18230774251475056952, 16420821625123739930,
];

const EXP64_POW10_BY16: [i32; 21] = [54, 107, 160, 213, 266, 319, 373, 426, 479, 532, 585, 638, 691, 745, 798, 851, 904, 957, 1010, 1064, 1117];

fn digits_to_int(n: &Buffer, at: usize, count: usize) -> u32 {
    (at..at + count).fold(0u32, |v, i| v.wrapping_mul(10).wrapping_add(u32::from(n.d(i)).wrapping_sub(48)))
}

fn mul64_lossy(a: u64, b: u64, pexp: &mut i32) -> u64 {
    let m = |x: u64, y: u64| (x & 0xFFFF_FFFF) * (y & 0xFFFF_FFFF);
    let mut v = m(a >> 32, b >> 32).wrapping_add(m(a >> 32, b) >> 32).wrapping_add(m(a, b >> 32) >> 32);
    if v & 0x8000_0000_0000_0000 == 0 {
        v <<= 1;
        *pexp -= 1;
    }
    v
}

/// port: System.Number.NumberToDouble
pub fn number_to_double(n: &Buffer) -> f64 {
    let len = (0..).take_while(|&i| n.d(i) != 0).count();
    let mut p = 0;
    let mut left = len;
    while n.d(p) == b'0' {
        p += 1;
        left -= 1;
    }
    if left == 0 {
        return 0.0;
    }
    let mut take = left.min(9);
    left -= take;
    let mut v = u64::from(digits_to_int(n, p, take));
    if left > 0 {
        take = left.min(9);
        left -= take;
        let b = (VAL64_POW10[take - 1] >> (64 - EXP64_POW10[take - 1])) as u32;
        v = (v & 0xFFFF_FFFF) * u64::from(b) + u64::from(digits_to_int(n, p + 9, take));
    }
    let scale = n.scale - (len - left) as i32;
    let abs = scale.abs();
    if abs >= 352 {
        let bits = if scale > 0 { 0x7FF0_0000_0000_0000u64 } else { 0 } | if n.sign { 1 << 63 } else { 0 };
        return f64::from_bits(bits);
    }
    let mut pexp = 64;
    for (mask, shift) in [(0xFFFF_FFFF_0000_0000u64, 32), (0xFFFF_0000_0000_0000, 16), (0xFF00_0000_0000_0000, 8), (0xF000_0000_0000_0000, 4), (0xC000_0000_0000_0000, 2), (0x8000_0000_0000_0000, 1)] {
        if v & mask == 0 {
            v <<= shift;
            pexp -= shift;
        }
    }
    let low = (abs & 0xF) as usize;
    if low != 0 {
        let e = EXP64_POW10[low - 1];
        pexp += if scale < 0 { -e + 1 } else { e };
        v = mul64_lossy(v, VAL64_POW10[low + if scale < 0 { 15 } else { 0 } - 1], &mut pexp);
    }
    let high = (abs >> 4) as usize;
    if high != 0 {
        let e = EXP64_POW10_BY16[high - 1];
        pexp += if scale < 0 { -e + 1 } else { e };
        v = mul64_lossy(v, VAL64_POW10_BY16[high + if scale < 0 { 21 } else { 0 } - 1], &mut pexp);
    }
    if v & 0x400 != 0 {
        let mut r = v.wrapping_add(1023).wrapping_add((v >> 11) & 1);
        if r < v {
            r = (r >> 1) | 0x8000_0000_0000_0000;
            pexp += 1;
        }
        v = r;
    }
    pexp += 1022;
    let mut bits = if pexp <= 0 {
        if pexp == -52 && v >= 0x8000_0000_0000_0058 {
            1
        } else if pexp > -52 {
            v >> (-pexp + 12)
        } else {
            0
        }
    } else if pexp < 2047 {
        ((pexp as u64) << 52).wrapping_add((v >> 11) & 0x000F_FFFF_FFFF_FFFF)
    } else {
        0x7FF0_0000_0000_0000
    };
    if n.sign {
        bits |= 1 << 63;
    }
    f64::from_bits(bits)
}

/// port: System.Number.NumberBufferToDecimal — `None` past decimal's range.
pub fn number_buffer_to_decimal(n: &Buffer) -> Option<Decimal> {
    let mut p = 0;
    let mut e = n.scale;
    let mut c = u32::from(n.d(p));
    if c == 0 {
        return Some(Decimal { lo: 0, hi: 0, scale: (-e).clamp(0, 28) as u8, neg: n.sign });
    }
    if e > 29 {
        return None;
    }
    const TENTH: u64 = 1_844_674_407_370_955_161;
    let mut lo = 0u64;
    while e > -28 {
        e -= 1;
        lo = lo * 10 + u64::from(c - 48);
        p += 1;
        c = u32::from(n.d(p));
        if lo >= TENTH {
            break;
        }
        if c != 0 {
            continue;
        }
        while e > 0 {
            e -= 1;
            lo *= 10;
            if lo >= TENTH {
                break;
            }
        }
        break;
    }
    let mut hi = 0u32;
    while (e > 0 || (c != 0 && e > -28)) && (hi < 429_496_729 || (hi == 429_496_729 && (lo < 11_068_046_444_225_730_969 || (lo == 11_068_046_444_225_730_969 && c <= 53)))) {
        let a = (lo & 0xFFFF_FFFF) * 10;
        let b = (lo >> 32) * 10 + (a >> 32);
        lo = (a & 0xFFFF_FFFF).wrapping_add(b << 32);
        hi = ((b >> 32) as u32).wrapping_add(hi.wrapping_mul(10));
        if c != 0 {
            let d = u64::from(c - 48);
            lo = lo.wrapping_add(d);
            if lo < d {
                hi = hi.wrapping_add(1);
            }
            p += 1;
            c = u32::from(n.d(p));
        }
        e -= 1;
    }
    'round: {
        if c < 53 {
            break 'round;
        }
        if c == 53 && lo & 1 == 0 {
            p += 1;
            c = u32::from(n.d(p));
            let mut left = 20;
            while c == 48 && left != 0 {
                p += 1;
                c = u32::from(n.d(p));
                left -= 1;
            }
            if c == 0 || left == 0 {
                break 'round;
            }
        }
        lo = lo.wrapping_add(1);
        if lo == 0 {
            hi = hi.wrapping_add(1);
            if hi == 0 {
                lo = 11_068_046_444_225_730_970;
                hi = 429_496_729;
                e += 1;
            }
        }
    }
    if e > 0 {
        return None;
    }
    if e <= -29 {
        return Some(Decimal { lo: 0, hi: 0, scale: 28, neg: n.sign });
    }
    Some(Decimal { lo, hi, scale: (-e) as u8, neg: n.sign })
}
