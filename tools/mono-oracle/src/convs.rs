//! `convs`: x64 Mono's float→int `conv.*` opcodes, measured. Each op is a two-instruction
//! DynamicMethod (`ldarg.0; conv.X; ret`) JIT-compiled by the embedded Mono, then run over edge and
//! random inputs and compared with rsf-unity's `cast` helpers.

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

struct Conv {
    dm: P,
    invoke: P,
    arg: Class,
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

    fn emit_conv(&self, op: &str, ret: &str, double: bool) -> Result<Conv, String> {
        let k = |n: &str| self.find_class(n).ok_or_else(|| format!("no {n}"));
        let (dmk, ilk, opk, typek) = (k("System.Reflection.Emit.DynamicMethod")?, k("System.Reflection.Emit.ILGenerator")?, k("System.Reflection.Emit.OpCodes")?, k("System.Type")?);
        let arg = k(if double { "System.Double" } else { "System.Single" })?;
        let params = self.new_array(typek, 1);
        self.store_ref(params, self.array_slot(params, 0), self.type_object(arg));
        let dm = self.new_object(dmk)?.ptr();
        let ctor = self.method_named(dmk, ".ctor", 3).ok_or("DynamicMethod(string, Type, Type[])")?;
        self.invoke(ctor, dm, &mut [self.new_string("c"), self.type_object(k(ret)?), params])?;
        let il = self.invoke(self.method_named(dmk, "GetILGenerator", 0).ok_or("GetILGenerator")?, dm, &mut [])?;
        let emit = self
            .methods_named(ilk, "Emit")
            .into_iter()
            .find(|&m| self.param_types(m).len() == 1 && self.class_name(self.class_of_type(self.param_types(m)[0])) == "OpCode")
            .ok_or("ILGenerator.Emit(OpCode)")?;
        for name in ["Ldarg_0", op, "Ret"] {
            let f = self.field(opk, name).ok_or_else(|| format!("OpCodes.{name}"))?;
            let mut buf = vec![0u8; self.type_size(f.ty).max(8)];
            self.static_value(&f, &mut buf, false)?;
            self.invoke(emit, il, &mut [buf.as_mut_ptr().cast()])?;
        }
        Ok(Conv { dm, invoke: self.method_named(dmk, "Invoke", 2).ok_or("Invoke(object, object[])")?, arg })
    }

    /// The op's result bits, zero-extended.
    fn run_conv(&self, c: &Conv, x: f64, double: bool, bytes: usize) -> Result<u64, String> {
        let args = self.new_array(self.find_class("System.Object").ok_or("Object")?, 1);
        let mut buf = if double { x.to_bits() } else { u64::from((x as f32).to_bits()) };
        let b = self.boxed(c.arg, (&raw mut buf).cast());
        self.store_ref(args, self.array_slot(args, 0), b);
        let r = self.invoke(c.invoke, c.dm, &mut [std::ptr::null_mut(), args])?;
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

/// `convs [N]`: every op × {float, double} over the edges plus N random inputs; mismatches listed.
pub fn run(m: &Mono, n: u64, verbose: bool) -> Result<bool, String> {
    let mut ok = true;
    let mut r = Rng::new(0xc0de);
    for &(op, ret, bytes, _) in OPS {
        for double in [false, true] {
            let c = m.emit_conv(op, ret, double)?;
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
