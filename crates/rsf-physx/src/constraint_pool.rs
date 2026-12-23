//! PhysX's constraint ID pool (Sc::ObjectIDTracker over Cm::IDPool) driven by Unity's vehicle events
//! (research/vehicles/wheelcollider.md § Constraint ids): the ids a scene with every vanilla vehicle hands out.

/// The last freed ID comes back first; IDs freed since the last step only then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConstraintPool {
    next: u32,
    free: Vec<u32>,
    pending: Vec<u32>,
}

impl ConstraintPool {
    pub fn draw(&mut self) -> u32 {
        self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }

    pub fn release(&mut self, ids: &[u32]) {
        self.pending.extend_from_slice(ids);
    }

    /// The end of a simulate: `processPendingReleases`, where the highest ID shrinks the range instead.
    pub fn step_done(&mut self) {
        for id in std::mem::take(&mut self.pending) {
            if id + 1 == self.next {
                self.next = id;
            } else {
                self.free.push(id);
            }
        }
    }

    /// `wheels` WheelColliders of one Rigidbody enabled in turn (0x17370d0): when no slot is left the vehicle is made
    /// anew with two more, before the old one is freed. One constraint per four slots.
    pub fn build(&mut self, wheels: usize) -> Vec<u32> {
        let mut held = Vec::new();
        for slots in (2..=wheels.next_multiple_of(2)).step_by(2) {
            let new = (0..slots.div_ceil(4)).map(|_| self.draw()).collect();
            self.release(&std::mem::replace(&mut held, new));
        }
        held
    }

    /// The actor leaves the scene and joins again: its constraints are made anew.
    pub fn reinsert(&mut self, held: &mut [u32]) {
        self.release(held);
        held.iter_mut().for_each(|id| *id = self.draw());
    }
}

/// An actor that reaches this many shapes outside an aggregate moves into one of its own (0x15b0e60), which takes it
/// out of the scene and back in.
pub const AGGREGATE_SHAPES: usize = 129;

#[cfg(test)]
mod tests {
    use super::*;

    /// The boot of det-ai-short in vanilla (tap cids.txt): each entity's ids as it loads.
    fn boot() -> (ConstraintPool, Vec<Vec<u32>>) {
        let mut p = ConstraintPool::default();
        let mut got = Vec::new();
        let bike = |p: &mut ConstraintPool| p.build(2);
        // three wheels on the bike's body, then the sidecar body's own wheel, then the hinge joint
        let sidecar = |p: &mut ConstraintPool| [p.build(3), p.build(1), vec![p.draw()]].concat();
        got.push(bike(&mut p));
        got.push(sidecar(&mut p));
        got.push(bike(&mut p));
        got.push(sidecar(&mut p));
        got.push(bike(&mut p));
        got.push(p.build(3));
        got.push(bike(&mut p));
        got.push(bike(&mut p));
        got.extend((0..8).map(|_| p.build(1)));
        got.extend((0..12).map(|_| p.build(4)));
        (p, got)
    }

    #[test]
    fn a_vehicle_grows_by_two_wheels_and_frees_the_smaller_one() {
        let (_, got) = boot();
        let mut want: Vec<Vec<u32>> = vec![vec![0], vec![2, 3, 4], vec![5], vec![7, 8, 9], vec![10], vec![12], vec![13], vec![14]];
        want.extend((15..23).map(|id| vec![id]));
        want.extend((24..48).step_by(2).map(|id| vec![id]));
        assert_eq!(got, want);
    }

    #[test]
    fn a_reinserted_actor_draws_anew_and_ids_come_back_last_in_first_out_after_the_step() {
        let (mut p, mut got) = boot();
        let cars = got.split_off(16);
        let (mut a, mut b) = (cars[7].clone(), cars[10].clone());
        assert_eq!((a[0], b[0]), (38, 44));
        p.reinsert(&mut a);
        p.reinsert(&mut b);
        assert_eq!((a[0], b[0]), (47, 48), "nothing freed comes back before the step");
        p.step_done();
        let mut top = p.free.clone();
        top.reverse();
        assert_eq!(top, [44, 38, 45, 43, 41, 39, 37, 35, 33, 31, 29, 27, 25, 23, 11, 6, 1]);
        // the crane: eight wheels, then one joint
        assert_eq!(p.build(8), [41, 39]);
        assert_eq!(p.draw(), 37);
        p.step_done();
        top = p.free.clone();
        top.reverse();
        assert_eq!(top, [43, 45, 38, 44, 35, 33, 31, 29, 27, 25, 23, 11, 6, 1]);
    }

    #[test]
    fn the_highest_id_shrinks_the_range() {
        let mut p = ConstraintPool::default();
        let ids = p.build(2);
        p.release(&ids);
        p.step_done();
        assert_eq!(p, ConstraintPool::default());
        // a ram: six wheels grow twice, its second block joins with the last two
        assert_eq!(p.build(6), [2, 3]);
    }
}
