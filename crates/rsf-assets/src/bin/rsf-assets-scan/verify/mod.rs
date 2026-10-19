//! `--verify-typed`: every object of each typed class through both the typed decoder and the
//! generic `Value` reader, diffed field by field, then each path timed on its own.

mod diff;
mod mirror;
mod mirror_assets;
mod vertices;

use mirror::Mirror;
use rsf_assets::serialized::{
    CLASS_CUBEMAP, CLASS_GAMEOBJECT, CLASS_MATERIAL, CLASS_MESH, CLASS_MESHFILTER,
    CLASS_MESHRENDERER, CLASS_TEXTURE2D, CLASS_TEXTURE2DARRAY, CLASS_TRANSFORM, Object,
    SerializedFile,
};
use rsf_assets::{Bundle, Section, Value, typed};
use std::error::Error;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use vertices::VertexStats;

type ValueFn = for<'a> fn(&'a [u8], &SerializedFile, &Object) -> Result<Value<'a>, typed::Error>;
type DecodeFn = fn(&[u8], &SerializedFile, &Object) -> Result<(), typed::Error>;

struct Class {
    id: i32,
    name: &'static str,
    /// Typed decode, mirrored into a `Value` for diffing.
    value: ValueFn,
    /// Typed decode only, for timing.
    decode: DecodeFn,
}

macro_rules! class {
    ($id:expr, $name:literal, $t:ty) => {{
        fn value<'a>(
            d: &'a [u8],
            sf: &SerializedFile,
            o: &Object,
        ) -> Result<Value<'a>, typed::Error> {
            typed::read::<$t>(d, sf, o).map(|t| t.mirror())
        }
        fn decode(d: &[u8], sf: &SerializedFile, o: &Object) -> Result<(), typed::Error> {
            typed::read::<$t>(d, sf, o).map(|t| {
                std::hint::black_box(&t);
            })
        }
        Class {
            id: $id,
            name: $name,
            value,
            decode,
        }
    }};
}

fn classes() -> Vec<Class> {
    vec![
        class!(CLASS_GAMEOBJECT, "GameObject", typed::GameObject<'_>),
        class!(CLASS_TRANSFORM, "Transform", typed::Transform),
        class!(CLASS_MESHFILTER, "MeshFilter", typed::MeshFilter),
        class!(CLASS_MESHRENDERER, "MeshRenderer", typed::MeshRenderer),
        class!(CLASS_MESH, "Mesh", typed::Mesh<'_>),
        class!(CLASS_TEXTURE2D, "Texture2D", typed::Texture2D<'_>),
        class!(CLASS_CUBEMAP, "Cubemap", typed::Cubemap<'_>),
        class!(
            CLASS_TEXTURE2DARRAY,
            "Texture2DArray",
            typed::Texture2DArray<'_>
        ),
        class!(CLASS_MATERIAL, "Material", typed::Material<'_>),
    ]
}

trait Merge: Default + Send {
    fn merge(&mut self, other: Self);
}

impl Merge for u64 {
    fn merge(&mut self, other: Self) {
        *self += other;
    }
}

impl Merge for VertexStats {
    fn merge(&mut self, other: Self) {
        VertexStats::merge(self, other);
    }
}

#[derive(Default)]
struct Tally {
    objects: u64,
    matched: u64,
    mismatched: u64,
    hash_mismatch: u64,
    typed_errors: u64,
    generic_errors: u64,
    first_problem: Option<String>,
}

impl Merge for Tally {
    fn merge(&mut self, o: Self) {
        self.objects += o.objects;
        self.matched += o.matched;
        self.mismatched += o.mismatched;
        self.hash_mismatch += o.hash_mismatch;
        self.typed_errors += o.typed_errors;
        self.generic_errors += o.generic_errors;
        if self.first_problem.is_none() {
            self.first_problem = o.first_problem;
        }
    }
}

impl Tally {
    fn problem(&mut self, at: impl FnOnce() -> String, what: String) {
        self.first_problem
            .get_or_insert_with(|| format!("{}: {what}", at()));
    }

    fn problems(&self) -> u64 {
        self.mismatched + self.hash_mismatch + self.typed_errors
    }
}

/// Runs `f` over `items` (section, object) on every core.
fn par<R: Merge>(items: &[(usize, usize)], f: impl Fn(usize, usize, &mut R) + Sync) -> R {
    const CHUNK: usize = 256;
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let worker = || {
        let mut local = R::default();
        loop {
            let at = next.fetch_add(CHUNK, Ordering::Relaxed);
            let Some(chunk) = items.get(at..(at + CHUNK).min(items.len())) else {
                break;
            };
            if chunk.is_empty() {
                break;
            }
            chunk.iter().for_each(|&(s, o)| f(s, o, &mut local));
        }
        local
    };
    let mut out = R::default();
    std::thread::scope(|sc| {
        let handles: Vec<_> = (0..threads).map(|_| sc.spawn(worker)).collect();
        for h in handles {
            if let Ok(local) = h.join() {
                out.merge(local);
            }
        }
    });
    out
}

fn compare(class: &Class, s: &Section<'_>, o: &Object, t: &mut Tally) {
    t.objects += 1;
    let at = || format!("{} path {}", s.name, o.path_id);
    let generic = match s.read(o) {
        Ok(v) => v,
        Err(e) => {
            t.generic_errors += 1;
            return t.problem(at, format!("generic: {e}"));
        }
    };
    match (class.value)(&s.data, &s.sf, o) {
        Ok(mirror) => {
            let mut diffs = Vec::new();
            diff::diff(class.name, &mirror, &generic, &mut diffs);
            if diffs.is_empty() {
                t.matched += 1;
            } else {
                t.mismatched += 1;
                t.problem(at, diffs.join("; "));
            }
        }
        Err(e @ typed::Error::HashMismatch { .. }) => {
            t.hash_mismatch += 1;
            t.problem(at, e.to_string());
        }
        Err(e) => {
            t.typed_errors += 1;
            t.problem(at, e.to_string());
        }
    }
}

fn millis(f: impl FnOnce() -> u64) -> (f64, u64) {
    let start = Instant::now();
    let n = f();
    (start.elapsed().as_secs_f64() * 1000.0, n)
}

pub fn run(bundles: &[&Bundle], sections: &[(usize, Section<'_>)]) -> Result<(), Box<dyn Error>> {
    println!(
        "{:<15} {:>9} {:>9} {:>8} {:>8} {:>8} {:>8} {:>10} {:>10} {:>7}",
        "class",
        "objects",
        "matched",
        "mismatch",
        "hash",
        "typ.err",
        "gen.err",
        "typed ms",
        "generic ms",
        "speedup"
    );
    let mut problems = 0;
    let mut notes = Vec::new();
    let mut verts = VertexStats::default();
    for class in classes() {
        let items: Vec<(usize, usize)> = sections
            .iter()
            .enumerate()
            .flat_map(|(si, (_, s))| {
                let id = class.id;
                s.sf.objects
                    .iter()
                    .enumerate()
                    .filter(move |(_, o)| o.class_id == id)
                    .map(move |(oi, _)| (si, oi))
            })
            .collect();
        let at = |si: usize, oi: usize| (&sections[si].1, &sections[si].1.sf.objects[oi]);
        // The comparison pass also warms the page cache for both timed passes.
        let t: Tally = par(&items, |si, oi, t| {
            let (s, o) = at(si, oi);
            compare(&class, s, o, t);
        });
        if class.id == CLASS_MESH {
            verts = par(&items, |si, oi, v: &mut VertexStats| {
                let (s, o) = at(si, oi);
                v.check(bundles[sections[si].0], s, o);
            });
        }
        let (typed_ms, _) = millis(|| {
            par(&items, |si, oi, n: &mut u64| {
                let (s, o) = at(si, oi);
                *n += (class.decode)(&s.data, &s.sf, o).is_ok() as u64;
            })
        });
        let (generic_ms, _) = millis(|| {
            par(&items, |si, oi, n: &mut u64| {
                let (s, o) = at(si, oi);
                *n += s.read(o).is_ok() as u64;
            })
        });
        println!(
            "{:<15} {:>9} {:>9} {:>8} {:>8} {:>8} {:>8} {:>10.1} {:>10.1} {:>6.1}x",
            class.name,
            t.objects,
            t.matched,
            t.mismatched,
            t.hash_mismatch,
            t.typed_errors,
            t.generic_errors,
            typed_ms,
            generic_ms,
            generic_ms / typed_ms.max(1e-6)
        );
        problems += t.problems();
        if let Some(p) = &t.first_problem {
            notes.push(format!("{}: {p}", class.name));
        }
    }
    notes.iter().for_each(|n| println!("  first problem, {n}"));
    print_vertices(&verts);
    problems += verts.mismatches;
    if problems > 0 {
        return Err(format!("verify-typed: {problems} problems").into());
    }
    println!("verify-typed: every object matched");
    Ok(())
}

fn print_vertices(v: &VertexStats) {
    println!(
        "\nmesh vertices vs mesh::parse: {} meshes ({} streamed from .resS, {} compressed and \
         skipped), {} mismatches",
        v.meshes, v.streamed, v.compressed, v.mismatches
    );
    if let Some(m) = &v.first_mismatch {
        println!("  first: {m}");
    }
    println!("attribute formats (meshes): ");
    for ((attr, format, dims), n) in &v.formats {
        println!(
            "  {:<13} {:<8} x{dims}  {n}",
            vertices::attribute_name(*attr),
            vertices::format_name(*format)
        );
    }
}
