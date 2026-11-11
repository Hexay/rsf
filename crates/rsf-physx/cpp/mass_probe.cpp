// Mass-property probe for the spike (research/physx-spike.md § Mass properties).
#include "shim.h"
// The header defines functions non-inline: our copy lives in its own namespace so it doesn't clash
// with ExtRigidBodyExt.o's.
#define Ext RsfExt
#include "ExtInertiaTensor.h"
#undef Ext

extern "C" {

// Diagonal inertia of body `id`'s box shapes for `mass` under five orderings of PhysX's own
// InertiaTensorComputer steps; out = 5 × xyz. Ordering 0 is setMassAndUpdateInertia's.
void rsfpx_inertia_candidates(RsfWorld* w, uint32_t id, float mass, float* out) {
    PxRigidDynamic* a = w->bodies[id];
    PxShape* shapes[16];
    PxU32 n = a->getShapes(shapes, 16);
    for (int k = 0; k < 5; k++) {
        RsfExt::InertiaTensorComputer sum(true);
        for (PxU32 i = 0; i < n; i++) {
            PxBoxGeometry g;
            if (!shapes[i]->getBoxGeometry(g)) continue;
            RsfExt::InertiaTensorComputer it(false);
            it.setBox(g.halfExtents);
            if (k == 3) it.scaleDensity(mass / it.getMass());
            it.transform(shapes[i]->getLocalPose());
            sum.add(it);
        }
        float m0 = sum.getMass();
        if (k == 0) sum.scaleDensity(mass / m0);
        sum.center();
        if (k == 4) sum.scaleDensity(mass / m0);
        PxQuat q;
        PxVec3 d = PxDiagonalize(sum.getInertia(), q);
        if (k == 1) d = d * (mass / m0);
        if (k == 2) d = PxVec3(d.x * mass / m0, d.y * mass / m0, d.z * mass / m0);
        out[k * 3] = d.x; out[k * 3 + 1] = d.y; out[k * 3 + 2] = d.z;
    }
}

}  // extern "C"
