// Takes the base's replaced registrations out of inventory's lists before anything reads them
// (included in runner.rs). Its nodes have no name at run time: `<bin>.nodes` has each one's symbol (ov-build.sh).

mod __unlink {
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::{AtomicPtr, Ordering};

    use inventory::{Collect, Node};

    unsafe extern "C" {
        static __executable_start: u8;
    }

    /// `<hex address> <type> rsf_server[<hash>]::<module>::_::__INVENTORY` → module path → the nodes there.
    fn symbols() -> HashMap<String, Vec<usize>> {
        let start = &raw const __executable_start as usize;
        let mut exe = std::env::current_exe().unwrap().into_os_string();
        exe.push(".nodes");
        let mut out: HashMap<String, Vec<usize>> = HashMap::new();
        for l in std::fs::read_to_string(&exe).unwrap_or_else(|e| panic!("{exe:?}: {e}")).lines() {
            let mut w = l.splitn(3, ' ');
            let (Some(at), _, Some(name)) = (w.next(), w.next(), w.next()) else { continue };
            let Some(path) = name.strip_prefix("rsf_server").and_then(|n| n.split_once("]::")).and_then(|(_, p)| p.strip_suffix("::__INVENTORY")) else { continue };
            out.entry(path.to_owned()).or_default().push(start + usize::from_str_radix(at, 16).unwrap());
        }
        out
    }

    fn unlink<T: Collect>(gone: &HashSet<usize>) -> usize {
        // inventory's Registry is one AtomicPtr<Node>, private
        const { assert!(size_of::<inventory::Registry>() == size_of::<AtomicPtr<Node>>()) };
        let head = unsafe { &*std::ptr::from_ref(T::registry()).cast::<AtomicPtr<Node>>() };
        let mut n = 0;
        let mut prev: Option<&'static Node> = None;
        let mut at = unsafe { head.load(Ordering::Acquire).as_ref::<'static>() };
        while let Some(node) = at {
            let next = unsafe { *node.next.get() };
            if gone.contains(&(std::ptr::from_ref(node) as usize)) {
                n += 1;
                match prev {
                    Some(p) => unsafe { *p.next.get() = next },
                    None => head.store(next.map_or(std::ptr::null_mut(), |n| std::ptr::from_ref(n).cast_mut()), Ordering::Release),
                }
            } else {
                prev = Some(node);
            }
            at = next;
        }
        n
    }

    /// Unlinks every base registration under `drops` (`<module or port fn>::_`).
    pub fn all(drops: &[&str]) {
        if drops.is_empty() {
            return;
        }
        let syms = symbols();
        let gone: HashSet<usize> = drops.iter().filter_map(|d| syms.get(*d)).flatten().copied().collect();
        let n = unlink::<rsf_server::vector::Invoker>(&gone)
            + unlink::<rsf_server::probe::hit::HitRef>(&gone)
            + unlink::<rsf_server::probe::scope::Port>(&gone)
            + unlink::<rsf_server::watch::Field>(&gone)
            + unlink::<rsf_server::watch::Static>(&gone)
            + unlink::<rsf_server::entity::save_chain::SaveLink>(&gone);
        assert_eq!(n, gone.len(), "registrations of {drops:?} not all found: a list this doesn't know");
        println!("{n} registrations replaced");
    }
}
