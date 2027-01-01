// Joints between bodies as Unity's PhysX holds them. Unity 26139947 builds a HingeJoint as a stock PxD6Joint
// (research/vehicles/wheelcollider.md § Ram), so a joint is created stock and then given Unity's live D6JointData.
#include "shim.h"
#include <cstring>
#define private public
#define protected public
#include "ExtD6Joint.h"
#undef private
#undef protected

extern "C" {

static PxRigidActor* joint_body(RsfWorld* w, uint32_t id) {
    return id < w->bodies.size() ? w->bodies[id] : nullptr;
}

// A D6 joint from body `a` to body `b` (u32::MAX: the world) whose D6JointData is `data` (n words, raw: frames,
// inverse mass scales, motions, limits, drives) and whose PxConstraintFlags are `flags`. Null if a body is missing.
// `local`: the two actor-space joint frames (PxTransform memory order, q xyzw p xyz); prepareData derives the
// data's c2b from them and each body's body2Actor, so they must be Unity's too.
PxD6Joint* rsfpx_d6_joint(RsfWorld* w, uint32_t a, uint32_t b, const float* local, const uint32_t* data, uint32_t n, uint32_t flags,
                          float break_force, float break_torque) {
    PxRigidActor* a0 = joint_body(w, a);
    PxRigidActor* a1 = b == UINT32_MAX ? nullptr : joint_body(w, b);
    if (!a0 || (b != UINT32_MAX && !a1) || n * 4 > sizeof(Ext::D6JointData)) return nullptr;
    PxTransform f0, f1;
    std::memcpy(&f0, local, 28);
    std::memcpy(&f1, local + 7, 28);
    PxD6Joint* j = PxD6JointCreate(*w->physics, a0, f0, a1, f1);
    if (!j) return nullptr;
    auto* ext = static_cast<Ext::D6Joint*>(j);
    // stock normalizes the frames; Unity's live joint holds them as given (tap ramland-6, `jobj`)
    ext->mLocalPose[0] = f0;
    ext->mLocalPose[1] = f1;
    ext->mData->c2b[0] = ext->getCom(a0).transformInv(f0);
    ext->mData->c2b[1] = ext->getCom(a1).transformInv(f1);
    // data without the derived frames (hinge.rs) keeps the ones made from `local`
    const PxTransform c2b[2] = {ext->mData->c2b[0], ext->mData->c2b[1]};
    std::memcpy(ext->mData, data, n * 4);
    if (ext->mData->c2b[0].q.magnitudeSquared() == 0.0f) std::memcpy(ext->mData->c2b, c2b, sizeof(c2b));
    // Unity's live data holds stale words where the derived locked/limited/driving masks sit: stock recomputes them
    ext->mRecomputeMotion = true;
    j->setConstraintFlags(PxConstraintFlags(static_cast<PxU16>(flags)));
    j->setBreakForce(break_force, break_torque);
    ext->markDirty();
    return j;
}

// Raw words of the joint object (which 0), its PxConstraint (1) or its data (2), up to n: compare with Unity's
// RamJointTap `jobj` / `jcon` / `joint` lines.
uint32_t rsfpx_joint_raw(PxJoint* j, uint32_t which, uint32_t* out, uint32_t n) {
    auto* ext = static_cast<Ext::D6Joint*>(static_cast<PxD6Joint*>(j));
    const void* at = which == 0 ? static_cast<const void*>(ext) : which == 1 ? static_cast<const void*>(ext->mPxConstraint) : ext->mData;
    std::memcpy(out, at, n * 4);
    return n;
}

void rsfpx_joint_break_force(PxJoint* j, float force) {
    PxReal f, t;
    j->getBreakForce(f, t);
    j->setBreakForce(force, t);
}

void rsfpx_joint_break(PxJoint* j, float force, float torque) {
    j->setBreakForce(force, torque);
}

// A D6 joint's twist drive, an acceleration (`limit` 0: none of it).
void rsfpx_d6_twist_drive(PxJoint* j, float stiffness, float damping, float limit, uint32_t acceleration) {
    static_cast<PxD6Joint*>(j)->setDrive(PxD6Drive::eTWIST, PxD6JointDrive(stiffness, damping, limit, acceleration != 0));
}

// Whether the last step's force broke it (eBROKEN).
uint32_t rsfpx_joint_broken(PxJoint* j) {
    return j->getConstraintFlags().isSet(PxConstraintFlag::eBROKEN) ? 1 : 0;
}

void rsfpx_joint_free(PxJoint* j) {
    if (j) j->release();
}

}  // extern "C"
