//! Words ↔ Unity values for port closures: `In` reads arguments in order, `Out` flattens results.

use rsf_physics::{Quat, Vec3, quat, v3};
use rsf_unity::unity::Vec2;
use rsf_unity::unity::structs::vec2;

pub struct In<'a>(pub &'a [u32]);

impl In<'_> {
    fn word(&mut self) -> u32 {
        let (w, rest) = self.0.split_first().map_or((0, &[][..]), |(w, r)| (*w, r));
        self.0 = rest;
        w
    }

    pub fn f(&mut self) -> f32 {
        f32::from_bits(self.word())
    }

    pub fn i(&mut self) -> i32 {
        self.word() as i32
    }

    pub fn v(&mut self) -> Vec3 {
        v3(self.f(), self.f(), self.f())
    }

    pub fn q(&mut self) -> Quat {
        quat(self.f(), self.f(), self.f(), self.f())
    }

    pub fn w(&mut self) -> Vec2 {
        vec2(self.f(), self.f())
    }
}

pub trait Out {
    fn out(self) -> Vec<u32>;
}

impl Out for f32 {
    fn out(self) -> Vec<u32> {
        vec![self.to_bits()]
    }
}

impl Out for i32 {
    fn out(self) -> Vec<u32> {
        vec![self as u32]
    }
}

impl Out for bool {
    fn out(self) -> Vec<u32> {
        vec![u32::from(self)]
    }
}

impl Out for Vec3 {
    fn out(self) -> Vec<u32> {
        [self.x, self.y, self.z].map(f32::to_bits).to_vec()
    }
}

impl Out for Quat {
    fn out(self) -> Vec<u32> {
        [self.x, self.y, self.z, self.w].map(f32::to_bits).to_vec()
    }
}

impl Out for Vec2 {
    fn out(self) -> Vec<u32> {
        [self.x, self.y].map(f32::to_bits).to_vec()
    }
}

impl<A: Out, B: Out> Out for (A, B) {
    fn out(self) -> Vec<u32> {
        [self.0.out(), self.1.out()].concat()
    }
}
