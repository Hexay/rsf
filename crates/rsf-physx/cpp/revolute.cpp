// A PxRevoluteJoint as Unity 26139947 makes one of a HingeJoint without `useSpring` (docs: src/hinge.rs).
#include "shim.h"
#include <cstring>
#define private public
#define protected public
#include "ExtRevoluteJoint.h"
#undef private
#undef protected

extern "C" {

// From body `a` to body `b` (both present). `local`: the actor-space joint frames (q xyzw p xyz, twice), held as given.
// `v`: inverse mass scales of a and b, the limit's restitution, bounceThreshold, contactDistance, upper and lower.
PxJoint* rsfpx_revolute_joint(RsfWorld* w, uint32_t a, uint32_t b, const float* local, const float* v, uint32_t flags, float break_force,
                              float break_torque) {
    if (a >= w->bodies.size() || b >= w->bodies.size() || !w->bodies[a] || !w->bodies[b]) return nullptr;
    PxTransform f0, f1;
    std::memcpy(&f0, local, 28);
    std::memcpy(&f1, local + 7, 28);
    PxRevoluteJoint* j = PxRevoluteJointCreate(*w->physics, w->bodies[a], f0, w->bodies[b], f1);
    if (!j) return nullptr;
    auto* ext = static_cast<Ext::RevoluteJoint*>(j);
    ext->mLocalPose[0] = f0;
    ext->mLocalPose[1] = f1;
    ext->mData->c2b[0] = ext->getCom(w->bodies[a]).transformInv(f0);
    ext->mData->c2b[1] = ext->getCom(w->bodies[b]).transformInv(f1);
    auto* d = static_cast<Ext::RevoluteJointData*>(ext->mData);
    d->invMassScale.linear0 = d->invMassScale.angular0 = v[0];
    d->invMassScale.linear1 = d->invMassScale.angular1 = v[1];
    d->driveVelocity = 0.0f;
    d->driveForceLimit = 0.0f;
    d->driveGearRatio = 1.0f;
    d->limit.restitution = v[2];
    d->limit.bounceThreshold = v[3];
    d->limit.stiffness = d->limit.damping = 0.0f;
    d->limit.contactDistance = v[4];
    d->limit.upper = v[5];
    d->limit.lower = v[6];
    d->projectionLinearTolerance = 1e10f;
    d->projectionAngularTolerance = PxPi;
    // the live joint has the drive on, with no force
    d->jointFlags = PxRevoluteJointFlags(PxRevoluteJointFlag::eLIMIT_ENABLED | PxRevoluteJointFlag::eDRIVE_ENABLED);
    j->setConstraintFlags(PxConstraintFlags(static_cast<PxU16>(flags)));
    j->setBreakForce(break_force, break_torque);
    ext->markDirty();
    return j;
}

}  // extern "C"
