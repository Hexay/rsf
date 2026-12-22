// A static actor's state as PhysX holds it, for oracles that must check their inputs survived
// creation (createRigidStatic re-normalises the pose).
#include "shim.h"

using namespace physx;

extern "C" {

// A static's first shape: global pose (p, q), the cooked mesh's local bounds (min, max) when a
// triangle mesh, and Gu::computeBounds in world space at inflation 1 (min, max), the mesh's scale. 0 if none.
int rsfpx_static_info(RsfWorld* w, uint32_t id, float* out) {
    if (id >= w->statics.size() || !w->statics[id]) return 0;
    PxShape* s;
    if (w->statics[id]->getShapes(&s, 1) != 1) return 0;
    const PxTransform p = PxShapeExt::getGlobalPose(*s, *w->statics[id]);
    const float pose[7] = {p.p.x, p.p.y, p.p.z, p.q.x, p.q.y, p.q.z, p.q.w};
    PxBounds3 local = PxBounds3::empty();
    PxTriangleMeshGeometry g;
    if (s->getTriangleMeshGeometry(g)) local = g.triangleMesh->getLocalBounds();
    const PxBounds3 world = PxShapeExt::getWorldBounds(*s, *w->statics[id], 1.0f);
    const float* parts[4] = {&local.minimum.x, &local.maximum.x, &world.minimum.x, &world.maximum.x};
    if (local.isEmpty()) g.scale.scale = PxVec3(0.0f);
    for (int i = 0; i < 3; i++) out[19 + i] = g.scale.scale[i];
    for (int i = 0; i < 7; i++) out[i] = pose[i];
    for (int k = 0; k < 4; k++)
        for (int i = 0; i < 3; i++) out[7 + k * 3 + i] = parts[k][i];
    return 1;
}

}  // extern "C"
