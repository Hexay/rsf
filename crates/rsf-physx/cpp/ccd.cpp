// Rigidbody.collisionDetectionMode on a body in the scene (`rsf_physx::body_flag`).
#include "shim.h"

extern "C" {

uint32_t rsfpx_body_flags(RsfWorld* w, uint32_t id) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    return a ? uint32_t(PxU32(a->getRigidBodyFlags())) : 0;
}

static const PxU32 STATICS_ONLY = 1u << 16;  // body_flag::CCD_STATICS_ONLY
static const PxU32 MODE_CONTINUOUS = 2, MODE_DYNAMIC = 4;  // filter word2 bits

void rsfpx_set_ccd_mode(PxRigidDynamic* a, uint32_t flags) {
    if (!(flags & RSFPX_CCD)) return;
    PxShape* s = nullptr;
    for (PxU32 i = 0, n = a->getNbShapes(); i < n; i++) {
        if (a->getShapes(&s, 1, i) != 1) continue;
        PxFilterData f = s->getSimulationFilterData();
        f.word2 |= flags & STATICS_ONLY ? MODE_CONTINUOUS : MODE_DYNAMIC;
        s->setSimulationFilterData(f);
    }
}

// port: Unity's filter shader (0x15b68a0), its 0xc01 branch: a Continuous body is swept against statics only, unless the
// other one is ContinuousDynamic or ContinuousSpeculative. TODO(exact): two Discrete shapes keep the flag here (no body to sweep).
bool rsfpx_swept(PxFilterObjectAttributes a0, uint32_t mode0, PxFilterObjectAttributes a1, uint32_t mode1) {
    if ((mode0 | mode1) & MODE_DYNAMIC || !((mode0 | mode1) & MODE_CONTINUOUS)) return true;
    const auto is_static = [](PxFilterObjectAttributes a) { return PxGetFilterObjectType(a) == PxFilterObjectType::eRIGID_STATIC; };
    return (mode0 & MODE_CONTINUOUS && is_static(a1)) || (mode1 & MODE_CONTINUOUS && is_static(a0));
}

// port: BaseVehicle.SetToKinematic, SetToNonKinematic: Discrete while kinematic (PhysX drops eENABLE_CCD there for good).
void rsfpx_set_kinematic(RsfWorld* w, uint32_t id, uint32_t on) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (!a) return;
    const PxRigidBodyFlags mode = PxRigidBodyFlags(PxU16(w->ccd[id]));
    if (on) a->setRigidBodyFlags(a->getRigidBodyFlags() & ~mode);
    a->setRigidBodyFlag(PxRigidBodyFlag::eKINEMATIC, on != 0);
    if (!on) a->setRigidBodyFlags(a->getRigidBodyFlags() | mode);
}

}  // extern "C"
