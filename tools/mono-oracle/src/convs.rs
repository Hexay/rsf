//! `convs`: x64 Mono's float→int `conv.*` opcodes, measured. Each op is a two-instruction
//! DynamicMethod (`ldarg.0; conv.X; ret`) JIT-compiled by the embedded Mono, then run over edge and
//! random inputs and compared with rsf-unity's `cast` helpers. Also `nanmove`: whether a float
//! moved through the eval stack inside JIT code (`ldind.r4; stind.r4`, no invoke wrapper on the
//! value) keeps a signalling NaN.

use crate::inputs::{Rng, f32_any};
use crate::mono::{Class, Mono, P};

/// (opcode field, result type, result bytes, signed)
const OPS: &[(&str, &str, usize, bool)] = &[
    ("Conv_I1", "System.SByte", 1, true),
    ("Conv_I2", "System.Int16", 2, true),
    ("Conv_I4", "System.Int32", 4, true),
    ("Conv_I8", "System.Int64", 8, true),
    ("Conv_U1", "System.Byte", 1, false),
    ("Conv_U2", "System.UInt16", 2, false),
    ("Conv_U4", "System.UInt32", 4, false),
    ("Conv_U8", "System.UInt64", 8, false),
];

struct Emitted {
    dm: P,
    invoke: P,
}

impl Mono {
    fn type_object(&self, k: Class) -> P {
        // SAFETY: domain and class are live.
        let o = unsafe { (self.api.mono_type_get_object)(self.domain, self.class_type(k)) };
        self.pin(o);
        o
    }

    fn boxed(&self, k: Class, data: *mut u8) -> P {
        // SAFETY: data holds a value of k.
        let o = unsafe { (self.api.mono_value_box)(self.domain, k.0, data.cast()) };
        self.pin(o);
        o
    }

    fn corlib(&self, n: &str) -> Result<Class, String> {
        self.find_class(n).ok_or_else(|| format!("no {n}"))
    }

    /// A DynamicMethod `ret(params…)` whose body is `ops` (OpCodes field names, no operands).
    fn emit(&self, ret: &str, params: &[&str], ops: &[&str]) -> Result<Emitted, String> {
        let (dmk, ilk, opk, typek) = (self.corlib("System.Reflection.Emit.DynamicMethod")?, self.corlib("System.Reflection.Emit.ILGenerator")?, self.corlib("System.Reflection.Emit.OpCodes")?, self.corlib("System.Type")?);
        let ps = self.new_array(typek, params.len());
        for (i, p) in params.iter().enumerate() {
            self.store_ref(ps, self.array_slot(ps, i), self.type_object(self.corlib(p)?));
        }
        let dm = self.new_object(dmk)?.ptr();
        let ctor = self.method_named(dmk, ".ctor", 3).ok_or("DynamicMethod(string, Type, Type[])")?;
        self.invoke(ctor, dm, &mut [self.new_string("c"), self.type_object(self.corlib(ret)?), ps])?;
        let il = self.invoke(self.method_named(dmk, "GetILGenerator", 0).ok_or("GetILGenerator")?, dm, &mut [])?;
        let emit = self
            .methods_named(ilk, "Emit")
            .into_iter()
            .find(|&m| self.param_types(m).len() == 1 && self.class_name(self.class_of_type(self.param_types(m)[0])) == "OpCode")
            .ok_or("ILGenerator.Emit(OpCode)")?;
        for name in ops {
            let f = self.field(opk, name).ok_or_else(|| format!("OpCodes.{name}"))?;
            let mut buf = vec![0u8; self.type_size(f.ty).max(8)];
            self.static_value(&f, &mut buf, false)?;
            self.invoke(emit, il, &mut [buf.as_mut_ptr().cast()])?;
        }
        Ok(Emitted { dm, invoke: self.method_named(dmk, "Invoke", 2).ok_or("Invoke(object, object[])")? })
    }

    /// Invokes `e` with each arg boxed from its raw 8 bytes as class `k`.
    fn call_emitted(&self, e: &Emitted, args: &[(Class, u64)]) -> Result<P, String> {
        let arr = self.new_array(self.corlib("System.Object")?, args.len());
        for (i, &(k, bits)) in args.iter().enumerate() {
            let mut buf = bits;
            let b = self.boxed(k, (&raw mut buf).cast());
            self.store_ref(arr, self.array_slot(arr, i), b);
        }
        self.invoke(e.invoke, e.dm, &mut [std::ptr::null_mut(), arr])
    }

    /// The op's result bits, zero-extended.
    fn run_conv(&self, c: &Emitted, x: f64, double: bool, bytes: usize) -> Result<u64, String> {
        let (k, bits) = if double { ("System.Double", x.to_bits()) } else { ("System.Single", u64::from((x as f32).to_bits())) };
        let r = self.call_emitted(c, &[(self.corlib(k)?, bits)])?;
        let mut out = 0u64;
        // SAFETY: r boxes a `bytes`-wide integer.
        unsafe { std::ptr::copy_nonoverlapping(self.unbox(r), (&raw mut out).cast::<u8>(), bytes) };
        Ok(out)
    }
}

fn edges() -> Vec<f64> {
    let mut v = vec![f64::NAN, -f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, 0.5, -0.5, 0.99, -0.99, 1.5, -1.5];
    for p in [7, 8, 15, 16, 31, 32, 63, 64] {
        let t = 2f64.powi(p);
        v.extend([t, -t, t - 1.0, -t - 1.0, t + 1.0, t * 1.5, -t * 1.5, t - 0.5]);
    }
    v.extend([255.5, 256.0, -129.0, 65535.75, 1e10, -1e10, 1e20, -1e20, 3.4e38, -3.4e38]);
    v
}

/// The model under test: rsf-unity's Mono cast for this op, as zero-extended bits.
fn model(op: &str, x: f64, double: bool) -> u64 {
    use rsf_unity::cast;
    macro_rules! go {
        ($f32:path, $f64:path, $t:ty) => {
            (if double { $f64(x) } else { $f32(x as f32) }) as $t as u64
        };
    }
    match op {
        "Conv_I1" => go!(cast::f32_i8, cast::f64_i8, u8),
        "Conv_I2" => go!(cast::f32_i16, cast::f64_i16, u16),
        "Conv_I4" => go!(cast::f32_i32, cast::f64_i32, u32),
        "Conv_I8" => go!(cast::f32_i64, cast::f64_i64, u64),
        "Conv_U1" => go!(cast::f32_u8, cast::f64_u8, u8),
        "Conv_U2" => go!(cast::f32_u16, cast::f64_u16, u16),
        "Conv_U4" => go!(cast::f32_u32, cast::f64_u32, u32),
        _ => go!(cast::f32_u64, cast::f64_u64, u64),
    }
}

/// `*dst = *src` through `ldind.X; stind.X` in JIT code, for each sNaN pattern; prints the bits out.
fn nanmove(m: &Mono) -> Result<bool, String> {
    let ip = m.corlib("System.IntPtr")?;
    let mut ok = true;
    for (ld, st) in [("Ldind_I4", "Stind_I4"), ("Ldind_R4", "Stind_R4")] {
        let e = m.emit("System.Void", &["System.IntPtr", "System.IntPtr"], &["Ldarg_1", "Ldarg_0", ld, st, "Ret"])?;
        for x in [0x7f80_0001u32, 0xff80_0002, 0x7fa0_0000, 0x7fc0_0001] {
            let (mut src, mut dst) = (x, 0u32);
            m.call_emitted(&e, &[(ip, (&raw mut src) as u64), (ip, (&raw mut dst) as u64)])?;
            let want = if ld == "Ldind_R4" { rsf_unity::wide::Wide::load(f32::from_bits(x)).store().to_bits() } else { x };
            ok &= dst == want;
            println!("{} nanmove {ld}/{st} 0x{x:08x} -> 0x{dst:08x} (Wide model 0x{want:08x})", if dst == want { "ok  " } else { "DIFF" });
        }
    }
    Ok(ok)
}

/// `convs [N]`: every op × {float, double} over the edges plus N random inputs; mismatches listed.
pub fn run(m: &Mono, n: u64, verbose: bool) -> Result<bool, String> {
    let mut ok = nanmove(m)?;
    let mut r = Rng::new(0xc0de);
    for &(op, ret, bytes, _) in OPS {
        for double in [false, true] {
            let arg = if double { "System.Double" } else { "System.Single" };
            let c = m.emit(ret, &[arg], &["Ldarg_0", op, "Ret"])?;
            let mut xs = edges();
            xs.extend((0..n).map(|_| f64::from(f32::from_bits(f32_any(&mut r)))));
            let (mut bad, mut first) = (0, None);
            for &x in &xs {
                let want = m.run_conv(&c, x, double, bytes)?;
                let got = model(op, x, double);
                if verbose {
                    println!("{op} {} {x:e} -> 0x{want:x}", if double { "r8" } else { "r4" });
                }
                if want != got {
                    bad += 1;
                    first.get_or_insert(format!("{x:e}: vanilla 0x{want:x} ours 0x{got:x}"));
                }
            }
            ok &= bad == 0;
            println!("{} {op} from {}: {} inputs, {bad} differ{}", if bad == 0 { "ok  " } else { "DIFF" }, if double { "r8" } else { "r4" }, xs.len(), first.map_or(String::new(), |f| format!("; first {f}")));
        }
    }
    Ok(ok)
}
