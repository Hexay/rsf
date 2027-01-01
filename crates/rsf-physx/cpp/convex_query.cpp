// A sphere, capsule or box swept and overlapped against one cooked hull, by UnityPlayer.so's own functions (tables:
// docs/physics/NATIVE-ORACLE.md) or by PhysX 4.1.2 from source: the layouts are the same, so both take the same mesh.
#include "shim.h"
#include <dlfcn.h>
#include "GuBox.h"
#include "GuBoxConversion.h"
#include "GuCapsule.h"
#include "GuConvexMesh.h"
#include "GuOverlapTests.h"
#include "GuSweepTests.h"

// GuMTD.cpp
bool pointConvexDistance(PxVec3& normal, PxVec3& closest, PxReal& sq, const PxVec3& pt, const Gu::ConvexMesh* mesh, const PxMeshScale& scale, const PxTransform& pose);

namespace {

struct Calls {
    Gu::SweepCapsuleFunc sweep_capsule;
    Gu::SweepBoxFunc sweep_box;
    Gu::GeomOverlapFunc sphere, capsule, box;
};

Calls from_source() {
    const PxU32 convex = PxGeometryType::eCONVEXMESH;
    const auto* overlap = Gu::getOverlapFuncTable();
    const auto& sweep = Gu::getSweepFuncTable();
    return {sweep.capsuleMap[convex], sweep.boxMap[convex], overlap[PxGeometryType::eSPHERE][convex], overlap[PxGeometryType::eCAPSULE][convex],
            overlap[PxGeometryType::eBOX][convex]};
}

PxVec3 vec3(const float* p) { return PxVec3(p[0], p[1], p[2]); }

PxTransform pose_of(const float* p) { return PxTransform(vec3(p), PxQuat(p[3], p[4], p[5], p[6])); }

PxConvexMeshGeometry hull_of(void* mesh, const float* scale) {
    return PxConvexMeshGeometry(static_cast<PxConvexMesh*>(mesh), PxMeshScale(vec3(scale), PxQuat(PxIdentity)));
}

}  // namespace

extern "C" {

// Build 26139947: the sweep tables 0x2249468 (capsuleMap) and 0x22494d8 (boxMap), the overlap table 0x22492a0, 7 geometry types a row.
void* rsfpx_unity_calls(const char* so) {
    void* h = dlopen(so, RTLD_LAZY | RTLD_LOCAL);
    Dl_info info;
    if (!h || !dladdr(dlsym(h, "_Z10PlayerMainiPPc"), &info)) return nullptr;
    char* base = static_cast<char*>(info.dli_fbase);
    const PxU32 convex = PxGeometryType::eCONVEXMESH;
    auto entry = [&](size_t table, PxU32 row) { return reinterpret_cast<void**>(base + table)[7 * row + convex]; };
    return new Calls{reinterpret_cast<Gu::SweepCapsuleFunc>(entry(0x2249468, 0)), reinterpret_cast<Gu::SweepBoxFunc>(entry(0x22494d8, 0)),
                     reinterpret_cast<Gu::GeomOverlapFunc>(entry(0x22492a0, PxGeometryType::eSPHERE)),
                     reinterpret_cast<Gu::GeomOverlapFunc>(entry(0x22492a0, PxGeometryType::eCAPSULE)),
                     reinterpret_cast<Gu::GeomOverlapFunc>(entry(0x22492a0, PxGeometryType::eBOX))};
}

// Poses: p xyz, q xyzw. `box`: size holds the half extents; else radius and half length of a capsule along its pose's
// x, 0: a sphere. `calls` null: PhysX from source.
// out: distance, point, normal; 1 for a hit, 0 for none (an initial overlap is a hit at distance 0).
int rsfpx_convex_sweep(const void* calls, void* mesh, const float* scale, const float* pose, int box, const float* moved, const float* size, const float* dir, float max, float* out) {
    const Calls c = calls ? *static_cast<const Calls*>(calls) : from_source();
    const PxTransform from = pose_of(moved);
    const PxHitFlags flags = PxHitFlag::ePOSITION | PxHitFlag::eNORMAL;
    PxSweepHit hit;
    bool met;
    if (box) {
        Gu::Box obb;
        buildFrom(obb, from.p, vec3(size), from.q);
        met = c.sweep_box(hull_of(mesh, scale), pose_of(pose), PxBoxGeometry(vec3(size)), from, obb, vec3(dir), max, hit, flags, 0.0f);
    } else {
        const PxVec3 along = from.q.getBasisVector0() * size[1];
        const Gu::Capsule lss(from.p + along, from.p - along, size[0]);
        met = c.sweep_capsule(hull_of(mesh, scale), pose_of(pose), PxCapsuleGeometry(size[0], size[1]), from, lss, vec3(dir), max, hit, flags, 0.0f);
    }
    if (!met) return 0;
    const float words[7] = {hit.distance, hit.position.x, hit.position.y, hit.position.z, hit.normal.x, hit.normal.y, hit.normal.z};
    for (int i = 0; i < 7; i++) out[i] = words[i];
    return 1;
}

int rsfpx_convex_overlap(const void* calls, void* mesh, const float* scale, const float* pose, int box, const float* at, const float* size) {
    const Calls c = calls ? *static_cast<const Calls*>(calls) : from_source();
    const PxConvexMeshGeometry hull = hull_of(mesh, scale);
    if (box) return c.box(PxBoxGeometry(vec3(size)), pose_of(at), hull, pose_of(pose), nullptr);
    if (size[1] > 0.0f) return c.capsule(PxCapsuleGeometry(size[0], size[1]), pose_of(at), hull, pose_of(pose), nullptr);
    return c.sphere(PxSphereGeometry(size[0]), pose_of(at), hull, pose_of(pose), nullptr);
}

// The hull alone in the scene, as Unity makes a convex MeshCollider's shape.
void* rsfpx_convex_stand(RsfWorld* w, void* mesh, const float* scale, const float* pose) {
    PxMaterial* material = w->physics->createMaterial(0, 0, 0);
    PxConvexMeshGeometry geom = hull_of(mesh, scale);
    geom.meshFlags |= PxConvexMeshGeometryFlag::eTIGHT_BOUNDS;
    PxShape* shape = w->physics->createShape(geom, *material, true);
    PxRigidStatic* actor = w->physics->createRigidStatic(pose_of(pose));
    actor->attachShape(*shape);
    shape->release();
    material->release();
    w->scene->addActor(*actor);
    return actor;
}

void rsfpx_convex_leave(void* actor) { static_cast<PxRigidStatic*>(actor)->release(); }

static PxGeometryHolder query_shape(int box, const float* size) {
    if (box) return PxGeometryHolder(PxBoxGeometry(vec3(size)));
    if (size[1] > 0.0f) return PxGeometryHolder(PxCapsuleGeometry(size[0], size[1]));
    return PxGeometryHolder(PxSphereGeometry(size[0]));
}

// PxScene::overlap from source, which tests the bounds first; arguments as rsfpx_convex_overlap's.
int rsfpx_convex_scene_overlap(RsfWorld* w, int box, const float* at, const float* size) {
    const PxGeometryHolder shape = query_shape(box, size);
    PxOverlapHit touch;
    PxOverlapBuffer buf(&touch, 1);
    return w->scene->overlap(shape.any(), pose_of(at), buf, PxQueryFilterData(PxQueryFlag::eSTATIC | PxQueryFlag::eNO_BLOCK)) && buf.nbTouches > 0;
}

// PxScene::sweep from source, with its clip to the combined bounds; arguments as rsfpx_convex_sweep's.
int rsfpx_convex_scene_sweep(RsfWorld* w, int box, const float* moved, const float* size, const float* dir, float max, float* out) {
    const PxGeometryHolder shape = query_shape(box, size);
    PxSweepBuffer buf;
    if (!w->scene->sweep(shape.any(), pose_of(moved), vec3(dir), max, buf, PxHitFlag::ePOSITION | PxHitFlag::eNORMAL) || !buf.hasBlock) return 0;
    const PxSweepHit& hit = buf.block;
    const float words[7] = {hit.distance, hit.position.x, hit.position.y, hit.position.z, hit.normal.x, hit.normal.y, hit.normal.z};
    for (int i = 0; i < 7; i++) out[i] = words[i];
    return 1;
}

// PhysX from source only: 1 and the closest point outside the hull, 0 inside.
int rsfpx_convex_closest(void* mesh, const float* scale, const float* pose, const float* point, float* out) {
    const PxConvexMeshGeometry hull = hull_of(mesh, scale);
    PxVec3 normal, closest;
    PxReal sq;
    if (pointConvexDistance(normal, closest, sq, vec3(point), static_cast<const Gu::ConvexMesh*>(hull.convexMesh), hull.scale, pose_of(pose))) return 0;
    out[0] = closest.x, out[1] = closest.y, out[2] = closest.z;
    return 1;
}

}  // extern "C"
