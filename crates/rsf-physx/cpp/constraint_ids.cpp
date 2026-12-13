// PhysX's constraint IDs (Dy::Constraint::index: the solve order, research/vehicles/wheelcollider.md § Solve order):
// every scene constraint's ID and bodies, the ID pool, and the field offsets tools/truth/src/PxIds.cs walks in
// vanilla's UnityPlayer.so (`cons` lines).
#include "shim.h"
#include <cstddef>
#define private public
#define protected public
#include "NpScene.h"
#include "ScBodySim.h"
#include "ScConstraintCore.h"
#include "ScConstraintSim.h"
#include "ScScene.h"
#include "ScObjectIDTracker.h"
#undef private
#undef protected

namespace {

Sc::Scene& sc(RsfWorld* w) { return static_cast<NpScene*>(w->scene)->getScene().getScScene(); }

uint32_t rigid_of(Sc::BodySim* b) { return b ? b->getRigidID() : UINT32_MAX; }

}  // namespace

extern "C" {

// out: per constraint (hash-set order) its ID and its two bodies' RigidSim IDs (u32::MAX: static or world);
// returns the number of u32 written (3 per constraint, at most cap).
uint32_t rsfpx_constraints(RsfWorld* w, uint32_t* out, uint32_t cap) {
    Sc::Scene& s = sc(w);
    Sc::ConstraintCore* const* e = s.mConstraints.getEntries();
    uint32_t n = 0;
    for (uint32_t i = 0; i < s.mConstraints.size() && n + 3 <= cap; i++) {
        Sc::ConstraintSim* c = e[i]->getSim();
        if (!c) continue;
        out[n++] = c->getLowLevelConstraint().index;
        out[n++] = rigid_of(c->getBody(0));
        out[n++] = rigid_of(c->getBody(1));
    }
    return n;
}

// out: current (next fresh ID), free count, pending count, then up to cap − 3 free IDs from the top of the LIFO.
uint32_t rsfpx_constraint_pool(RsfWorld* w, uint32_t* out, uint32_t cap) {
    Sc::ObjectIDTracker& t = sc(w).getConstraintIDTracker();
    const Ps::Array<PxU32>& f = t.mIDPool.mFreeIDs;
    out[0] = t.mIDPool.mCurrentID;
    out[1] = f.size();
    out[2] = t.mPendingReleasedIDs.size();
    uint32_t n = 3;
    for (uint32_t i = f.size(); i > 0 && n < cap; i--) out[n++] = f[i - 1];
    return n;
}

// Offsets (bytes): 0 Scene::mConstraints, 1 its entry array, 2 its entry count, 3 ConstraintCore::mSim,
// 4 ConstraintSim's Dy::Constraint::index, 5 ConstraintSim::mBodies, 6 ConstraintSim::mCore (a reference: found
// in a live sim, −1 without a constraint), 7 Scene::mConstraintIDTracker.
uint32_t rsfpx_constraint_layout(RsfWorld* w, int64_t* out) {
    using Set = Ps::CoalescedHashSet<Sc::ConstraintCore*>;
    using Base = Ps::internal::HashSetBase<Sc::ConstraintCore*, Ps::Hash<Sc::ConstraintCore*>, Ps::NonTrackingAllocator, true>;
    out[0] = offsetof(Sc::Scene, mConstraints);
    out[1] = offsetof(Set, mBase) + offsetof(Base::BaseMap, mEntries);
    out[2] = offsetof(Set, mBase) + offsetof(Base::BaseMap, mEntriesCount);
    out[3] = offsetof(Sc::ConstraintCore, mSim);
    out[4] = offsetof(Sc::ConstraintSim, mLowLevelConstraint) + offsetof(Dy::Constraint, index);
    out[5] = offsetof(Sc::ConstraintSim, mBodies);
    out[6] = -1;
    Sc::Scene& s = sc(w);
    if (s.mConstraints.size() && s.mConstraints.getEntries()[0]->getSim()) {
        Sc::ConstraintCore* core = s.mConstraints.getEntries()[0];
        const char* sim = reinterpret_cast<const char*>(core->getSim());
        for (size_t i = 0; i + 8 <= sizeof(Sc::ConstraintSim); i += 8)
            if (*reinterpret_cast<Sc::ConstraintCore* const*>(sim + i) == core) { out[6] = int64_t(i); break; }
    }
    out[7] = offsetof(Sc::Scene, mConstraintIDTracker);
    return 8;
}

}  // extern "C"
