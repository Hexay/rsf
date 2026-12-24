// A body's PxsBodyCore poses and its shapes' transform-cache entries, and the offsets
// tools/truth/src/PxIds.cs uses to read the same in vanilla (docs/archive/physx/physx-stage12.md).
#include "shim.h"
#include <cstring>
#define private public
#define protected public
#include "NpRigidDynamic.h"
#include "NpScene.h"
#include "ScBodySim.h"
#include "ScShapeSim.h"
#include "ScScene.h"
#include "PxsContext.h"
#include "PxsTransformCache.h"
#undef private
#undef protected

namespace {

ptrdiff_t diff(const void* a, const void* b) { return static_cast<const char*>(a) - static_cast<const char*>(b); }

Sc::BodyCore* core_of(RsfWorld* w, uint32_t id) {
    if (id >= w->bodies.size() || !w->bodies[id]) return nullptr;
    return &static_cast<NpRigidDynamic*>(w->bodies[id])->getScbBodyFast().getScBody();
}

// q then p, as PxTransform lies in memory.
uint32_t put(float* out, uint32_t n, const PxTransform& t) {
    std::memcpy(out + n, &t, sizeof(float) * 7);
    return n + 7;
}

}  // namespace

extern "C" {

// out: body2World, body2Actor, then each shape's cache transform (7 floats each, q then p), up to cap.
uint32_t rsfpx_body_core(RsfWorld* w, uint32_t id, float* out, uint32_t cap) {
    Sc::BodyCore* c = core_of(w, id);
    if (!c || cap < 14) return 0;
    uint32_t n = put(out, 0, c->getCore().body2World);
    n = put(out, n, c->getCore().getBody2Actor());
    Sc::BodySim* sim = c->getSim();
    if (!sim) return n;
    PxsTransformCache& tc = sim->getScene().getLowLevelContext()->getTransformCache();
    for (Sc::ElementSim* e = sim->getElements_(); e && n + 7 <= cap; e = e->mNextInActor)
        n = put(out, n, tc.getTransformCache(static_cast<Sc::ShapeSim*>(e)->getTransformCacheID()).transform);
    return n;
}

// out: PxsBodyCore's wakeCounter, solverWakeCounter, numCountedInteractions, numBodyInteractions (raw words).
uint32_t rsfpx_body_sleep(RsfWorld* w, uint32_t id, uint32_t* out) {
    Sc::BodyCore* c = core_of(w, id);
    if (!c) return 0;
    std::memcpy(out, &c->getCore().wakeCounter, 16);
    return 4;
}

// out: the first shape's contact distance, then its broadphase bounds (min, max).
uint32_t rsfpx_body_bounds(RsfWorld* w, uint32_t id, float* out) {
    Sc::BodyCore* c = core_of(w, id);
    if (!c || !c->getSim() || !c->getSim()->getElements_()) return 0;
    Sc::Scene& s = c->getSim()->getScene();
    PxU32 el = c->getSim()->getElements_()->getElementID();
    out[0] = (*s.mContactDistance)[el];
    std::memcpy(out + 1, &s.getBoundsArray().begin()[el], 24);
    return 7;
}

// Body `id`'s body2World (q xyzw, p xyz) into Scb's buffer and the PxsBodyCore the solver reads
// (NpRigidDynamic+0x140 is only Scb's mBufferedBody2World); setGlobalPose would round through body2Actor.
// `b2a` (null = keep): PxsBodyCore::body2Actor, raw.
void rsfpx_set_body2world(RsfWorld* w, uint32_t id, const float* qp, const float* b2a) {
    Sc::BodyCore* c = core_of(w, id);
    if (!c) return;
    if (b2a) std::memcpy(&c->getCore().body2Actor, b2a, sizeof(float) * 7);
    PxTransform t;
    std::memcpy(&t, qp, sizeof(float) * 7);
    static_cast<NpRigidDynamic*>(w->bodies[id])->getScbBodyFast().setBody2World(t, false);
}

// Body `id`'s stored inverses, which setMass and setMassSpaceInertiaTensor would take from a reciprocal of a reciprocal.
void rsfpx_set_inverse_mass(RsfWorld* w, uint32_t id, float inv_mass, const float* inv_inertia) {
    if (!core_of(w, id)) return;
    Scb::Body& b = static_cast<NpRigidDynamic*>(w->bodies[id])->getScbBodyFast();
    b.setInverseMass(inv_mass);
    b.setInverseInertia(PxVec3(inv_inertia[0], inv_inertia[1], inv_inertia[2]));
}

// setMass, setMassSpaceInertiaTensor and setCMassLocalPose with what those leave stored (`cmass`: q xyzw, p xyz): the
// setters would take the inverses and normalize q a second time.
void rsfpx_store_mass_frame(RsfWorld* w, uint32_t id, float inv_mass, const float* inv_inertia, const float* cmass) {
    if (!core_of(w, id)) return;
    rsfpx_set_inverse_mass(w, id, inv_mass, inv_inertia);
    PxTransform t;
    std::memcpy(&t, cmass, sizeof(float) * 7);
    static_cast<NpRigidDynamic*>(w->bodies[id])->setCMassLocalPoseInternal(t);
}

// getSolverIterationCounts: position, velocity.
void rsfpx_solver_iterations(RsfWorld* w, uint32_t id, uint32_t* out) {
    w->bodies[id]->getSolverIterationCounts(out[0], out[1]);
}

// 0 BodyCore::mCore, 1 PxsBodyCore::body2Actor, 2 Scene::mLLContext, 3 PxsContext::mTransformCache,
// 4 the cache array's data pointer in PxsTransformCache, 5 sizeof(PxsCachedTransform),
// 6 PxsBodyCore::wakeCounter, 7 Scene::mContactDistance, 8 Scene::mBoundsArray.
uint32_t rsfpx_core_layout(RsfWorld* w, uint32_t id, int64_t* out) {
    Sc::BodyCore* c = core_of(w, id);
    if (!c || !c->getSim()) return 0;
    Sc::Scene& s = c->getSim()->getScene();
    PxsContext* ctx = s.getLowLevelContext();
    PxsTransformCache& tc = ctx->getTransformCache();
    out[0] = diff(&c->getCore(), c);
    out[1] = diff(&c->getCore().body2Actor, &c->getCore());
    out[2] = diff(&s.mLLContext, &s);
    out[3] = diff(&ctx->mTransformCache, ctx);
    out[4] = -1;
    const void* data = &tc.getTransformCache(0);
    for (int64_t off = 0; off + 8 <= int64_t(sizeof(PxsTransformCache)); off += 8)
        if (std::memcmp(reinterpret_cast<const char*>(&tc) + off, &data, 8) == 0) { out[4] = off; break; }
    out[5] = sizeof(PxsCachedTransform);
    out[6] = diff(&c->getCore().wakeCounter, &c->getCore());
    out[7] = diff(&s.mContactDistance, &s);
    out[8] = diff(&s.mBoundsArray, &s);
    return 9;
}

}  // extern "C"
