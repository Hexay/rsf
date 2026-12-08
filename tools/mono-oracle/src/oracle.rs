//! A [`Case`] bound to vanilla's method in the embedded Mono: input words in, output words out.

use crate::cases::Case;
use crate::mono::{Class, Method, Mono, Obj};

pub struct Bound<'a> {
    pub case: &'a Case,
    mono: &'a Mono,
    class: Class,
    method: Method,
    obj: Option<Obj>,
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

impl<'a> Bound<'a> {
    pub fn new(mono: &'a Mono, case: &'a Case) -> Result<Bound<'a>, String> {
        let class = mono.class(case.assembly, case.class)?;
        let method = mono.method(class, case.method)?;
        let obj = if case.fields.is_empty() { None } else { Some(mono.new_object(class)?) };
        let sizes: Vec<usize> = method.params.iter().map(|p| p.0).collect();
        let want: Vec<usize> = case.args.iter().map(|w| w * 4).collect();
        if sizes != want || method.ret.div_ceil(4) != case.out {
            return Err(format!("{}: signature {:?} -> {} bytes, case says {want:?} -> {} words", case.name, sizes, method.ret, case.out));
        }
        Ok(Bound { case, mono, class, method, obj })
    }

    pub fn method(&self) -> &Method {
        &self.method
    }

    pub fn eval(&self, input: &[u32]) -> Result<Vec<u32>, String> {
        let c = self.case;
        let need = c.fields.iter().map(|f| f.1).sum::<usize>() + c.this_struct + c.args.iter().sum::<usize>();
        if input.len() != need {
            return Err(format!("{}: {} input words, needs {need}", c.name, input.len()));
        }
        let mut rest = input;
        let mut take = |k: usize| {
            let (a, b) = rest.split_at(k.min(rest.len()));
            rest = b;
            bytes(a)
        };
        if let Some(obj) = self.obj {
            for &(name, k) in self.case.fields {
                self.mono.set_field(self.class, obj, name, &mut take(k))?;
            }
        }
        let mut this_struct = take(self.case.this_struct);
        let this = match self.obj {
            Some(o) => o.ptr(),
            None if self.case.this_struct > 0 => this_struct.as_mut_ptr().cast(),
            None => std::ptr::null_mut(),
        };
        let mut args: Vec<Vec<u8>> = self.case.args.iter().map(|&k| take(k)).collect();
        let mut slots: Vec<&mut [u8]> = args.iter_mut().map(|a| a.as_mut_slice()).collect();
        let mut ret = vec![0u8; self.method.ret];
        self.mono.call(&self.method, this, &mut slots, &mut ret)?;
        ret.resize(self.case.out * 4, 0);
        Ok(ret.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
    }
}
