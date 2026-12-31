// Moving actors already in the scene, as Unity does on a transform sync, and sleep control.
#include "shim.h"
#include "NpRigidDynamic.h"
#include "ScBodySim.h"

extern "C" {

static PxTransform pose7(const float* f) {
    return PxTransform(PxVec3(f[0], f[1], f[2]), PxQuat(f[3], f[4], f[5], f[6]));
}

static PxRigidDynamic* body(RsfWorld* w, uint32_t id) {
    return id < w->bodies.size() ? w->bodies[id] : nullptr;
}

// A static's setGlobalPose wakes nothing (NpRigidStatic::setGlobalPose); remove + add would.
void rsfpx_set_static_pose(RsfWorld* w, uint32_t id, const float* pose) {
    if (id < w->statics.size() && w->statics[id]) w->statics[id]->setGlobalPose(pose7(pose));
}

void rsfpx_set_body_pose(RsfWorld* w, uint32_t id, const float* pose, uint32_t wake) {
    if (PxRigidDynamic* a = body(w, id)) a->setGlobalPose(pose7(pose), wake != 0);
}

void rsfpx_kinematic_target(RsfWorld* w, uint32_t id, const float* pose) {
    if (PxRigidDynamic* a = body(w, id)) a->setKinematicTarget(pose7(pose));
}

void rsfpx_set_shape_pose(RsfWorld* w, uint32_t id, uint32_t index, const float* pose) {
    PxRigidDynamic* a = body(w, id);
    PxShape* s = nullptr;
    if (a && a->getShapes(&s, 1, index) == 1) s->setLocalPose(pose7(pose));
}

void rsfpx_add_velocity_change(RsfWorld* w, uint32_t id, const float* dv) {
    if (PxRigidDynamic* a = body(w, id)) a->addForce(PxVec3(dv[0], dv[1], dv[2]), PxForceMode::eVELOCITY_CHANGE);
}

void rsfpx_set_velocity(RsfWorld* w, uint32_t id, const float* v, const float* av) {
    if (PxRigidDynamic* a = body(w, id)) {
        a->setLinearVelocity(PxVec3(v[0], v[1], v[2]), false);
        a->setAngularVelocity(PxVec3(av[0], av[1], av[2]), false);
    }
}

void rsfpx_add_force_torque(RsfWorld* w, uint32_t id, const float* f, const float* t, uint32_t mode) {
    PxRigidDynamic* a = body(w, id);
    // Gotcha: PhysX's release build doesn't check it; Unity's Rigidbody.AddForce ignores a kinematic body.
    if (a && !(a->getRigidBodyFlags() & PxRigidBodyFlag::eKINEMATIC)) {
        a->addForce(PxVec3(f[0], f[1], f[2]), PxForceMode::Enum(mode));
        a->addTorque(PxVec3(t[0], t[1], t[2]), PxForceMode::Enum(mode));
    }
}

void rsfpx_set_damping(RsfWorld* w, uint32_t id, float linear, float angular) {
    if (PxRigidDynamic* a = body(w, id)) {
        a->setLinearDamping(linear);
        a->setAngularDamping(angular);
    }
}

void rsfpx_sleep(RsfWorld* w, uint32_t id) {
    if (PxRigidDynamic* a = body(w, id)) a->putToSleep();
}

void rsfpx_wake(RsfWorld* w, uint32_t id) {
    if (PxRigidDynamic* a = body(w, id)) a->wakeUp();
}

static Sc::BodySim* sim_of(RsfWorld* w, uint32_t id) {
    PxRigidDynamic* a = body(w, id);
    return a ? static_cast<NpRigidDynamic*>(a)->getScbBodyFast().getScBody().getSim() : nullptr;
}

// How far a kinematic body without a target is on its way to sleep (BodySim::deactivateKinematic).
uint32_t rsfpx_kinematic_settling(RsfWorld* w, uint32_t id) {
    const Sc::BodySim* s = sim_of(w, id);
    return s ? s->readInternalFlag(Sc::BodySim::BF_KINEMATIC_MOVE_FLAGS) : 0;
}

void rsfpx_set_kinematic_settling(RsfWorld* w, uint32_t id, uint32_t flags) {
    if (Sc::BodySim* s = sim_of(w, id)) {
        s->clearInternalFlag(Sc::BodySim::BF_KINEMATIC_MOVE_FLAGS);
        s->raiseInternalFlag(Sc::BodySim::InternalFlags(flags & Sc::BodySim::BF_KINEMATIC_MOVE_FLAGS));
    }
}

}  // extern "C"
