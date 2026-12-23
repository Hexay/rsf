// Scene queries as Unity's Physics.SphereCast / Raycast issue them: one closest blocking hit.
#include "shim.h"

extern "C" {

struct RsfQueryHit {
    float distance;
    float point[3];
    float normal[3];
    uint32_t face;
    uint32_t flags;  // PxHitFlags of the hit
};

static void store(const PxLocationHit& h, RsfQueryHit* out) {
    out->distance = h.distance;
    out->point[0] = h.position.x; out->point[1] = h.position.y; out->point[2] = h.position.z;
    out->normal[0] = h.normal.x; out->normal[1] = h.normal.y; out->normal[2] = h.normal.z;
    out->face = h.faceIndex;
    out->flags = PxU32(h.flags);
}

int rsfpx_sweep_sphere(RsfWorld* w, const float* origin, float radius, const float* dir, float max, RsfQueryHit* out) {
    PxSweepBuffer buf;
    const PxTransform pose(PxVec3(origin[0], origin[1], origin[2]), PxQuat(PxIdentity));
    if (!w->scene->sweep(PxSphereGeometry(radius), pose, PxVec3(dir[0], dir[1], dir[2]), max, buf, PxHitFlag::eDEFAULT) || !buf.hasBlock)
        return 0;
    store(buf.block, out);
    return 1;
}

int rsfpx_raycast(RsfWorld* w, const float* origin, const float* dir, float max, RsfQueryHit* out) {
    PxRaycastBuffer buf;
    if (!w->scene->raycast(PxVec3(origin[0], origin[1], origin[2]), PxVec3(dir[0], dir[1], dir[2]), max, buf, PxHitFlag::eDEFAULT) || !buf.hasBlock)
        return 0;
    store(buf.block, out);
    return 1;
}

int rsfpx_check_sphere(RsfWorld* w, const float* center, float radius) {
    PxOverlapBuffer buf;
    const PxTransform pose(PxVec3(center[0], center[1], center[2]), PxQuat(PxIdentity));
    return w->scene->overlap(PxSphereGeometry(radius), pose, buf, PxQueryFilterData(PxQueryFlag::eSTATIC | PxQueryFlag::eDYNAMIC | PxQueryFlag::eANY_HIT));
}

}  // extern "C"
