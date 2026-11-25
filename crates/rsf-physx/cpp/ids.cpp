// PhysX's RigidSim ID pool (docs/archive/physx/physx-stage11.md): read-back, forcing the next ID, and the
// field offsets tools/truth/src/PxIds.cs walks in vanilla's UnityPlayer.so.
#include "shim.h"
#include <cstddef>
#define private public
#define protected public
#include "NpRigidDynamic.h"
#include "NpRigidStatic.h"
#include "NpScene.h"
#include "NpShape.h"
#include "ScBodySim.h"
#include "ScStaticSim.h"
#include "ScShapeSim.h"
#include "ScScene.h"
#include "ScObjectIDTracker.h"
#undef private
#undef protected

namespace {

Sc::RigidSim* sim_of(PxRigidActor* a) {
    if (!a) return nullptr;
    if (a->getType() == PxActorType::eRIGID_STATIC)
        return static_cast<NpRigidStatic*>(a)->getScbRigidStaticFast().getScStatic().getSim();
    return static_cast<NpRigidDynamic*>(a)->getScbBodyFast().getScBody().getSim();
}

Sc::ObjectIDTracker& tracker(RsfWorld* w) {
    return static_cast<NpScene*>(w->scene)->getScene().getScScene().getRigidIDTracker();
}

ptrdiff_t diff(const void* a, const void* b) { return static_cast<const char*>(a) - static_cast<const char*>(b); }

}  // namespace

extern "C" {

// RigidSim ID of dynamic `id` (statics: `stat` = 1); u32::MAX when absent.
uint32_t rsfpx_rigid_id(RsfWorld* w, uint32_t id, uint32_t stat) {
    PxRigidActor* a = nullptr;
    if (stat) a = id < w->statics.size() ? w->statics[id] : nullptr;
    else a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    Sc::RigidSim* s = sim_of(a);
    return s ? s->getRigidID() : UINT32_MAX;
}

// out: current (next fresh ID), free count, pending count, then up to cap − 3 free IDs from the
// top of the LIFO (next to be reused first).
uint32_t rsfpx_rigid_pool(RsfWorld* w, uint32_t* out, uint32_t cap) {
    Sc::ObjectIDTracker& t = tracker(w);
    const Ps::Array<PxU32>& f = t.mIDPool.mFreeIDs;
    out[0] = t.mIDPool.mCurrentID;
    out[1] = f.size();
    out[2] = t.mPendingReleasedIDs.size();
    uint32_t n = 3;
    for (uint32_t i = f.size(); i > 0 && n < cap; i--) out[n++] = f[i - 1];
    return n;
}

// The next actor added gets RigidSim ID `id`. Returns 0 when a live dynamic holds it already.
// `id` ≥ the pool's current: the IDs in between go under the free list (reused last).
uint32_t rsfpx_force_rigid_id(RsfWorld* w, uint32_t id) {
    for (PxRigidDynamic* b : w->bodies)
        if (b && sim_of(b)->getRigidID() == id) return 0;
    Cm::IDPool& p = tracker(w).mIDPool;
    Ps::Array<PxU32>& f = p.mFreeIDs;
    for (uint32_t i = 0; i < f.size(); i++)
        if (f[i] == id) { f.remove(i); break; }
    if (id >= p.mCurrentID) {
        Ps::Array<PxU32> skipped;
        for (PxU32 k = id; k > p.mCurrentID; k--) skipped.pushBack(k - 1);
        for (uint32_t i = 0; i < f.size(); i++) skipped.pushBack(f[i]);
        f = skipped;
        p.mCurrentID = id + 1;
        return 1;
    }
    f.pushBack(id);
    return 1;
}

// Unforced actors draw fresh IDs from `base` up (forced ones stay below it): sets the pool's
// current to `base` if lower and drops free IDs under it.
void rsfpx_rigid_base(RsfWorld* w, uint32_t base) {
    Cm::IDPool& p = tracker(w).mIDPool;
    if (p.mCurrentID < base) p.mCurrentID = base;
    Ps::Array<PxU32>& f = p.mFreeIDs;
    for (uint32_t i = f.size(); i > 0; i--)
        if (f[i - 1] < base) f.remove(i - 1);
}

// Field offsets (bytes) for the vanilla probe, from a live dynamic `id` and static `sid`:
// 0 PxRigidDynamic→BodyCore, 1 PxRigidStatic→StaticCore, 2 ActorCore::mSim, 3 RigidSim::mRigidId,
// 4 ActorSim::mScene, 5 ActorSim::mCore, 6 ActorSim::mFirstElement, 7 ElementSim::mNextInActor,
// 8 ElementSim's mElementID word, 9 Scene::mRigidIDTracker, 10 Scene::mElementIDPool,
// 11 ObjectIDTracker::mIDPool, 12 IDPool::mCurrentID, 13 IDPool::mFreeIDs,
// 14 ObjectIDTracker::mPendingReleasedIDs, 15 Scene::mActiveBodies, 16 Scene::mActiveKinematicBodyCount,
// 17 Ps::Array::mData, 18 Ps::Array::mSize, 19 PxActor::userData, 20 PxShape→NpShape::mActor.
uint32_t rsfpx_ids_layout(RsfWorld* w, uint32_t id, uint32_t sid, int64_t* out) {
    if (id >= w->bodies.size() || !w->bodies[id] || sid >= w->statics.size() || !w->statics[sid]) return 0;
    NpRigidDynamic* d = static_cast<NpRigidDynamic*>(w->bodies[id]);
    NpRigidStatic* s = static_cast<NpRigidStatic*>(w->statics[sid]);
    out[0] = diff(&d->getScbBodyFast().getScBody(), static_cast<PxRigidDynamic*>(d));
    out[1] = diff(&s->getScbRigidStaticFast().getScStatic(), static_cast<PxRigidStatic*>(s));
    out[2] = offsetof(Sc::ActorCore, mSim);
    out[3] = offsetof(Sc::RigidSim, mRigidId);
    out[4] = offsetof(Sc::ActorSim, mScene);
    out[5] = offsetof(Sc::ActorSim, mCore);
    out[6] = offsetof(Sc::ActorSim, mFirstElement);
    out[7] = offsetof(Sc::ElementSim, mNextInActor);
    alignas(16) unsigned char buf[sizeof(Sc::ShapeSim)] = {};
    reinterpret_cast<Sc::ElementSim*>(buf)->mElementID = 0x7fffffff;
    out[8] = -1;
    for (size_t i = 0; i + 4 <= sizeof(Sc::ElementSim); i += 4)
        if (*reinterpret_cast<uint32_t*>(buf + i)) { out[8] = int64_t(i); break; }
    out[9] = offsetof(Sc::Scene, mRigidIDTracker);
    out[10] = offsetof(Sc::Scene, mElementIDPool);
    out[11] = offsetof(Sc::ObjectIDTracker, mIDPool);
    out[12] = offsetof(Cm::IDPool, mCurrentID);
    out[13] = offsetof(Cm::IDPool, mFreeIDs);
    out[14] = offsetof(Sc::ObjectIDTracker, mPendingReleasedIDs);
    out[15] = offsetof(Sc::Scene, mActiveBodies);
    out[16] = offsetof(Sc::Scene, mActiveKinematicBodyCount);
    out[17] = offsetof(Ps::Array<PxU32>, mData);
    out[18] = offsetof(Ps::Array<PxU32>, mSize);
    out[19] = offsetof(PxActor, userData);
    PxShape* shape = nullptr;
    d->getShapes(&shape, 1);
    out[20] = shape ? diff(&static_cast<NpShape*>(shape)->mActor, shape) : -1;
    return 21;
}

}  // extern "C"
