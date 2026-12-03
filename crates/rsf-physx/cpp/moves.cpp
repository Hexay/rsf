// Moving actors already in the scene, as Unity does on a transform sync, and sleep control.
#include "shim.h"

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

void rsfpx_set_kinematic(RsfWorld* w, uint32_t id, uint32_t on) {
    if (PxRigidDynamic* a = body(w, id)) a->setRigidBodyFlag(PxRigidBodyFlag::eKINEMATIC, on != 0);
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
    if (PxRigidDynamic* a = body(w, id)) {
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

// Unity's mass / inertiaTensor / centerOfMass+inertiaTensorRotation setters, in that order.
void rsfpx_set_mass_frame(RsfWorld* w, uint32_t id, float mass, const float* inertia, const float* com_pose) {
    if (PxRigidDynamic* a = body(w, id)) {
        a->setMass(mass);
        a->setMassSpaceInertiaTensor(PxVec3(inertia[0], inertia[1], inertia[2]));
        a->setCMassLocalPose(pose7(com_pose));
    }
}

void rsfpx_sleep(RsfWorld* w, uint32_t id) {
    if (PxRigidDynamic* a = body(w, id)) a->putToSleep();
}

void rsfpx_wake(RsfWorld* w, uint32_t id) {
    if (PxRigidDynamic* a = body(w, id)) a->wakeUp();
}

}  // extern "C"
