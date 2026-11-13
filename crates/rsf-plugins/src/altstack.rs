//! Rust's std gives every thread an 8 KiB `sigaltstack` (stack-overflow detection). CoreCLR's
//! SIGSEGV handler, which turns managed null dereferences into NullReferenceException, runs on
//! that stack and overflows it: the process dies at the first managed NRE. So every thread that
//! calls into the runtime gets a large alternate stack first. Rust's thread exit only disables
//! the current alt stack and unmaps its own, so swapping is safe; ours is leaked (one per thread).

#[cfg(unix)]
pub fn ensure_large() -> Result<(), String> {
    use std::cell::Cell;
    const SIZE: usize = 1 << 20;
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.get() {
        return Ok(());
    }
    let page = 4096;
    // SAFETY: a fresh anonymous mapping; the low page becomes a guard.
    let base = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            SIZE + page,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE,
            -1,
            0,
        )
    };
    if base == libc::MAP_FAILED {
        return Err(format!("alt stack mmap: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: `base` is our mapping; the stack starts above the guard page.
    let ss = unsafe {
        libc::mprotect(base, page, libc::PROT_NONE);
        libc::stack_t { ss_sp: base.cast::<u8>().add(page).cast(), ss_flags: 0, ss_size: SIZE }
    };
    // SAFETY: `ss` describes a live mapping that is never unmapped.
    if unsafe { libc::sigaltstack(&ss, std::ptr::null_mut()) } != 0 {
        return Err(format!("sigaltstack: {}", std::io::Error::last_os_error()));
    }
    DONE.set(true);
    Ok(())
}

#[cfg(not(unix))]
pub fn ensure_large() -> Result<(), String> {
    Ok(())
}
