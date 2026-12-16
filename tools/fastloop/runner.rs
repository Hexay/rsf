// The overlay's `fn main` (included at its crate root): redirects each changed fn, then runs the
// server vectors as tests/vectors.rs does. Set by tools/fn-check.sh:
// FASTLOOP_ROOT=<dir holding data/>  FASTLOOP_VECTORS=<dir or .jsonl>:…  RSF_VECTORS=<fn substring,…>  RSF_VECTORS_EMIT=1
// FASTLOOP_OBS=<file> (every raw observation)  RSF_VECTORS_OUTCOMES, RSF_VECTORS_STATUS (rsf-vectors' run.rs)

include!(concat!(env!("FASTLOOP_TOOL"), "/unlink.rs"));
mod __runner {
    use std::collections::{HashMap, HashSet};
    use std::io::Write as _;

    use rsf_server::vector::{Invoker, ServerPort, names_method};
    use rsf_vectors::Vector;
    use rsf_vectors::check::{Observed, Port, load_dir, run_all};
    use rsf_vectors::proto::Schema;

    unsafe extern "C" {
        fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
    }

    /// `jmp rel32` at `old`: every fn of the artifact is `#[inline(never)]`.
    fn redirect(old: usize, new: usize, what: &str) {
        assert!(old != new, "{what}: the overlay resolved to itself");
        // a `ret` in the first 4 bytes: a fn shorter than the jump, fine only when padding (int3 or a nop) follows it
        let head = unsafe { std::slice::from_raw_parts(old as *const u8, 5) };
        if let Some(ret) = head[..4].iter().position(|b| *b == 0xC3) {
            assert!(matches!(head[ret + 1], 0xCC | 0x90 | 0x0F | 0x66 | 0x2E), "{what}: too short to redirect");
        }
        let rel = i32::try_from(new as i64 - (old as i64 + 5)).expect("within 2 GB");
        let page = old & !4095;
        unsafe {
            assert_eq!(mprotect(page as *mut u8, 8192, 7), 0, "mprotect {what}");
            *(old as *mut u8) = 0xE9;
            std::ptr::write_unaligned((old + 1) as *mut i32, rel);
        }
    }

    fn redirect_all() -> usize {
        let mut patches = Vec::new();
        crate::__patches(&mut patches);
        let mut seen = HashMap::new();
        for &(old, new, what) in &patches {
            if let Some(other) = seen.insert(old, what) {
                panic!("{what} and {other} share one body (merged): can't redirect one of them");
            }
            redirect(old, new, what);
        }
        patches.len()
    }

    struct Logged<'a, P: Port> {
        port: &'a P,
        out: std::cell::RefCell<Option<std::io::BufWriter<std::fs::File>>>,
    }

    // Forward every Port method: a defaulted one left out silently changes outcomes (read_by_vanilla: failu -> fail).
    impl<P: Port> Port for Logged<'_, P> {
        fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
            let r = self.port.run(v, probed);
            if let Some(w) = self.out.borrow_mut().as_mut() {
                writeln!(w, "{} {} {r:?}", v.f, v.src).unwrap();
            }
            r
        }
        fn ignored(&self, ty: &str, field: &str) -> bool {
            self.port.ignored(ty, field)
        }
        fn schema(&self) -> Option<&Schema> {
            self.port.schema()
        }
        fn read_by_vanilla(&self, f: &str, unmodelled: &str) -> Option<bool> {
            self.port.read_by_vanilla(f, unmodelled)
        }
    }

    fn vectors() -> Vec<Vector> {
        let filter = std::env::var("RSF_VECTORS").unwrap_or_default();
        let paths = std::env::var_os("FASTLOOP_VECTORS").expect("FASTLOOP_VECTORS");
        let load = |p: std::path::PathBuf| if p.is_dir() { load_dir(&p) } else { rsf_vectors::format::load(&p) };
        let mut all: Vec<Vector> = std::env::split_paths(&paths).flat_map(|p| load(p).unwrap()).collect();
        all.retain(|v| filter.split(',').any(|f| v.f.contains(f)));
        all
    }

    /// A recompiled port registers again under its overlay path: one invoker per site, ranked as the normal build does.
    fn one_per_site(port: &mut ServerPort) {
        let site = |i: &Invoker| i.site.split_once("::").map_or("", |(_, s)| s);
        let ours = |i: &Invoker| i.site.starts_with("rsf_overlay::");
        for invs in port.invokers.values_mut() {
            let new: Vec<_> = invs.iter().copied().filter(|i| ours(i)).collect();
            invs.retain(|i| ours(i) || !new.iter().any(|n| site(n) == site(i)));
            invs.sort_by_key(|i| (!names_method(i), site(i)));
        }
    }

    /// `ServerPort::with_emitted`, from the overlay's `emit::` when it has its own.
    fn emitted(port: &mut ServerPort) {
        for &tag in crate::emit::harness::tags() {
            let Some(call) = crate::emit::harness::get(tag) else { continue };
            port.invokers.insert(tag, vec![Box::leak(Box::new(Invoker { tag, site: "emit", params: None, by_value: false, call }))]);
        }
    }

    pub fn main() {
        crate::__unlink::all(crate::__DROPS);
        let redirected = redirect_all();
        let all = vectors();
        let mut port = ServerPort::new(std::path::Path::new(&std::env::var_os("FASTLOOP_ROOT").expect("FASTLOOP_ROOT")));
        assert!(port.bench_error().is_none(), "{:?}", port.bench_error());
        one_per_site(&mut port);
        if std::env::var_os("RSF_VECTORS_EMIT").is_some() {
            emitted(&mut port);
        }
        let out = std::env::var_os("FASTLOOP_OBS").map(|p| std::io::BufWriter::new(std::fs::File::create(p).unwrap()));
        let rep = run_all(&all, &Logged { port: &port, out: std::cell::RefCell::new(out) });
        rep.outcomes_to_env();
        rep.status_to_env("RSF_VECTORS_STATUS", None);
        println!("ran {} vectors, {redirected} fns redirected", all.len());
    }
}
fn main() {
    __runner::main();
}
