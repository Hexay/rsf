//! LeanTween.cancel: by id, by object, all. `callOnComplete` fires `onComplete` alone, never `onCompleteObject`.

use crate::update::{Arg, Host};

fn complete_and_remove<H: Host>(host: &mut H, i: usize, call_on_complete: bool) {
    let on_complete = host.lean_tween().tweens[i].optional.on_complete.clone();
    if call_on_complete && let Some(on_complete) = on_complete {
        host.call(on_complete, Arg::None);
    }
    host.lean_tween().remove_tween(i);
}

/// port: LeanTween.cancel(int)
/// port: LeanTween.cancel(int,bool) — gotcha: the slot's `toggle` is not read, so with `callOnComplete` a
/// finished tween's callback fires again until the slot is reused. TODO: an id naming a sequence (LTSeq).
pub fn cancel<H: Host>(host: &mut H, unique_id: i32, call_on_complete: bool) {
    if unique_id < 0 {
        return;
    }
    let lt = host.lean_tween();
    lt.init();
    if let Some(num) = lt.slot(unique_id) {
        complete_and_remove(host, num, call_on_complete);
    }
}

/// port: LeanTween.cancel(GameObject)
/// port: LeanTween.cancel(GameObject,bool)
/// port: LeanTween.cancel(RectTransform)
pub fn cancel_object<H: Host>(host: &mut H, trans: usize, call_on_complete: bool) {
    host.lean_tween().init();
    let mut i = 0;
    while i < host.lean_tween().searched() {
        let descr = &host.lean_tween().tweens[i];
        if descr.toggle && descr.trans == Some(trans) {
            complete_and_remove(host, i, call_on_complete);
        }
        i += 1;
    }
}

/// port: LeanTween.cancelAll()
/// port: LeanTween.cancelAll(bool)
pub fn cancel_all<H: Host>(host: &mut H, call_complete: bool) {
    host.lean_tween().init();
    let mut i = 0;
    while i < host.lean_tween().searched() {
        if host.lean_tween().tweens[i].trans.is_some_and(|trans| host.exists(trans)) {
            complete_and_remove(host, i, call_complete);
        }
        i += 1;
    }
}
