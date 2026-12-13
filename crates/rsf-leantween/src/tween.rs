//! LeanTween's statics: the descr pool, ids, and the calls that start a tween. A tween is named by its pool
//! slot here; `tweens[slot].unique_id()` is the id the original hands out.

use std::sync::Arc;

use crate::descr::{Color, Curve, LtDescr, TweenAction, Vec3};

/// (time, value) of `LeanTween.punch`'s keys; tangents are 0.
const PUNCH: [[f32; 2]; 9] = [
    [0.0, 0.0], [0.112586, 0.9976035], [0.3120486, -0.1720615], [0.4316337, 0.07030682], [0.5524869, -0.03141804],
    [0.6549395, 0.003909959], [0.770987, -0.009817753], [0.8838775, 0.001939224], [1.0, 0.0],
];
const SHAKE: [[f32; 2]; 4] = [[0.0, 0.0], [0.25, 1.0], [0.75, -1.0], [1.0, 0.0]];

fn curve(keys: &[[f32; 2]]) -> Curve {
    keys.iter().map(|k| [k[0], k[1], 0.0, 0.0]).collect::<Vec<_>>().into()
}

pub struct LeanTween<C> {
    /// Empty until `init`.
    pub tweens: Vec<LtDescr<C>>,
    pub tween_max_search: i32,
    pub max_tweens: usize,
    pub frame_rendered: i32,
    pub dt_estimated: f32,
    pub dt_manual: f32,
    pub dt_actual: f32,
    pub global_counter: u32,
    pub start_search: i32,
    /// `LTDescr.val`, `.dt`, `.newVect`: statics every tween shares.
    pub val: f32,
    pub dt: f32,
    pub new_vect: Vec3,
    pub punch: Curve,
    pub shake: Curve,
}

impl<C> Default for LeanTween<C> {
    fn default() -> Self {
        Self {
            tweens: Vec::new(),
            tween_max_search: -1,
            max_tweens: 4096,
            frame_rendered: -1,
            dt_estimated: -1.0,
            dt_manual: 0.0,
            dt_actual: 0.0,
            global_counter: 0,
            start_search: 0,
            val: 0.0,
            dt: 0.0,
            new_vect: [0.0; 3],
            punch: curve(&PUNCH),
            shake: curve(&SHAKE),
        }
    }
}

impl<C> LeanTween<C> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `tweens != null`: from then on the `~LeanTween` object's `Update` runs [`crate::update`] every frame.
    pub fn initialized(&self) -> bool {
        !self.tweens.is_empty()
    }

    /// port: LeanTween.init()
    pub fn init(&mut self) {
        self.init_with(self.max_tweens);
    }

    /// port: LeanTween.init(int)
    /// port: LeanTween.init(int,int) — sequences are not ported.
    pub fn init_with(&mut self, max_simultaneous_tweens: usize) {
        if self.tweens.is_empty() {
            self.max_tweens = max_simultaneous_tweens;
            self.tweens.resize_with(max_simultaneous_tweens, LtDescr::default);
        }
    }

    /// The slots the original's `i <= tweenMaxSearch` loops visit; it indexes one past the pool when the last slot is in use.
    pub(crate) fn searched(&self) -> usize {
        usize::try_from(self.tween_max_search + 1).unwrap_or(0).min(self.tweens.len())
    }

    /// port: LeanTween.get_tweensRunning
    pub fn tweens_running(&self) -> usize {
        self.tweens[..self.searched()].iter().filter(|t| t.toggle).count()
    }

    /// port: LeanTween.removeTween(int)
    pub fn remove_tween(&mut self, i: usize) {
        if !self.tweens[i].toggle {
            return;
        }
        self.tweens[i].toggle = false;
        self.start_search = i as i32;
        if i as i32 + 1 >= self.tween_max_search {
            self.start_search = 0;
        }
    }

    /// `uniqueId & 0xFFFF` and `uniqueId >> 16`; gotcha: counter 32768 makes the id negative and the shift
    /// sign-extends, so that tween's id never matches its counter.
    fn split(unique_id: i32) -> (usize, i64) {
        ((unique_id & 0xFFFF) as usize, i64::from(unique_id >> 16))
    }

    /// The slot a `uniqueId` names when its counter still matches. The original indexes without a bound.
    pub(crate) fn slot(&self, unique_id: i32) -> Option<usize> {
        let (num, num2) = Self::split(unique_id);
        (num < self.tweens.len() && i64::from(self.tweens[num].counter) == num2).then_some(num)
    }

    /// port: LeanTween.descr
    /// port: LeanTween.description
    pub fn descr(&self, unique_id: i32) -> Option<usize> {
        if let Some(num) = self.slot(unique_id).filter(|&num| self.tweens[num].unique_id() == unique_id) {
            return Some(num);
        }
        let (_, num2) = Self::split(unique_id);
        (0..self.searched()).find(|&i| self.tweens[i].unique_id() == unique_id && i64::from(self.tweens[i].counter) == num2)
    }

    /// port: LeanTween.pause(int)
    pub fn pause(&mut self, unique_id: i32) {
        if let Some(num) = self.slot(unique_id) {
            self.tweens[num].pause();
        }
    }

    /// port: LeanTween.resume(int)
    pub fn resume(&mut self, unique_id: i32) {
        if let Some(num) = self.slot(unique_id) {
            self.tweens[num].resume();
        }
    }

    /// port: LeanTween.pauseAll
    pub fn pause_all(&mut self) {
        self.init();
        for i in 0..self.searched() {
            self.tweens[i].pause();
        }
    }

    /// port: LeanTween.resumeAll
    pub fn resume_all(&mut self) {
        self.init();
        for i in 0..self.searched() {
            self.tweens[i].resume();
        }
    }

    /// port: LeanTween.isTweening(int)
    pub fn is_tweening(&self, unique_id: i32) -> bool {
        let (num, _) = Self::split(unique_id);
        num < self.max_tweens && self.slot(unique_id).is_some_and(|num| self.tweens[num].toggle)
    }

    /// port: LeanTween.options() — `None`: the pool is full (the original logs, then its caller dereferences null).
    pub fn options(&mut self) -> Option<usize> {
        self.init();
        let max_tweens = self.max_tweens as i32;
        let mut j = 0;
        let mut i = self.start_search;
        loop {
            if j >= max_tweens {
                return None;
            }
            if i >= max_tweens {
                i = 0;
            }
            if !self.tweens[i as usize].toggle {
                if i + 1 > self.tween_max_search {
                    self.tween_max_search = i + 1;
                }
                self.start_search = i + 1;
                break;
            }
            j += 1;
            i += 1;
        }
        self.tweens[i as usize].reset();
        self.global_counter += 1;
        if self.global_counter > 32768 {
            self.global_counter = 0;
        }
        self.tweens[i as usize].set_id(i as u32, self.global_counter);
        Some(i as usize)
    }

    /// port: LeanTween.pushNewTween
    fn push_new_tween(&mut self, trans: usize, to: Vec3, time: f32, tween: usize) -> usize {
        let descr = &mut self.tweens[tween];
        descr.trans = Some(trans);
        descr.to = to;
        descr.time = time;
        tween
    }

    /// A tween whose start is `options().set<Action>()` pushed onto an object; `to` as each original packs it.
    /// port: LeanTween.alphaCanvas
    /// port: LeanTween.scale(GameObject,Vector3,float)
    /// port: LeanTween.scaleX
    /// port: LeanTween.scaleY
    /// port: LeanTween.scaleZ
    /// port: LeanTween.moveLocal(GameObject,Vector3,float)
    /// port: LeanTween.moveLocalX
    /// port: LeanTween.moveLocalY
    /// port: LeanTween.moveLocalZ
    /// port: LeanTween.move(RectTransform,Vector3,float)
    /// port: LeanTween.moveX(RectTransform,float,float)
    /// port: LeanTween.moveY(RectTransform,float,float)
    /// port: LeanTween.moveZ(RectTransform,float,float)
    /// port: LeanTween.scale(RectTransform,Vector3,float)
    /// port: LeanTween.size
    pub fn start(&mut self, trans: usize, action: TweenAction, to: Vec3, time: f32) -> Option<usize> {
        let tween = self.options()?;
        self.tweens[tween].action = action;
        Some(self.push_new_tween(trans, to, time, tween))
    }

    /// port: LeanTween.color(GameObject,Color,float) — a UI object has no SpriteRenderer.
    pub fn color(&mut self, trans: usize, to: Color, time: f32) -> Option<usize> {
        let tween = self.options()?;
        self.tweens[tween].action = TweenAction::Color;
        self.tweens[tween].set_point([to[0], to[1], to[2]]);
        Some(self.push_new_tween(trans, [1.0, to[3], 0.0], time, tween))
    }

    /// port: LeanTween.value(GameObject,float,float,float)
    pub fn value(&mut self, trans: usize, from: f32, to: f32, time: f32) -> Option<usize> {
        let tween = self.options()?;
        self.tweens[tween].action = TweenAction::Callback;
        self.tweens[tween].store_from([from, 0.0, 0.0]);
        Some(self.push_new_tween(trans, [to, 0.0, 0.0], time, tween))
    }

    /// port: LeanTween.value(GameObject,Vector3,Vector3,float)
    pub fn value3(&mut self, trans: usize, from: Vec3, to: Vec3, time: f32) -> Option<usize> {
        let tween = self.options()?;
        self.tweens[tween].action = TweenAction::Value3;
        self.tweens[tween].store_from(from);
        Some(self.push_new_tween(trans, to, time, tween))
    }

    /// port: LeanTween.value(GameObject,Color,Color,float)
    pub fn value_color(&mut self, trans: usize, from: Color, to: Color, time: f32) -> Option<usize> {
        let tween = self.options()?;
        let descr = &mut self.tweens[tween];
        descr.action = TweenAction::CallbackColor;
        descr.set_point([to[0], to[1], to[2]]).set_from_color(from).set_has_initialized(false);
        Some(self.push_new_tween(trans, [1.0, to[3], 0.0], time, tween))
    }

    /// port: LeanTween.delayedCall(GameObject,float,Action)
    pub fn delayed_call(&mut self, trans: usize, delay_time: f32, callback: C) -> Option<usize> {
        let tween = self.options()?;
        self.tweens[tween].action = TweenAction::Callback;
        self.tweens[tween].set_on_complete(callback);
        Some(self.push_new_tween(trans, [0.0; 3], delay_time, tween))
    }

    /// `descr.setEase(type)` with this pool's punch and shake curves.
    pub fn set_ease(&mut self, tween: usize, ease_type: i32) {
        let (punch, shake) = (Arc::clone(&self.punch), Arc::clone(&self.shake));
        self.tweens[tween].set_ease(ease_type, &punch, &shake);
    }
}
