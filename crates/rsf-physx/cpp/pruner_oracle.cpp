// PhysX 4.1.2's own Sq::AABBPruner(incremental) driven op by op, with PrunerExt's dirty list as
// SqSceneQueryManager.cpp does it (bounds written at the flush, one batched update), for
// rsf-physics `pruner_aabb` (bin pruner-order-check).
#include <cstdint>
#include <vector>
#include "shim.h"
#define private public
#define protected public
#include "SqAABBPruner.h"
#undef private
#undef protected
#include "GuBounds.h"
#include "geometry/PxBoxGeometry.h"
#include "geometry/PxSphereGeometry.h"

using namespace physx;

namespace {

struct Oracle {
    Sq::AABBPruner pruner;
    std::vector<Sq::PrunerHandle> dirty;
    std::vector<char> dirty_set;
    std::vector<PxBounds3> dirty_bounds;
    explicit Oracle(uint32_t rate) : pruner(true, 0) { pruner.setRebuildRateHint(rate); }

    void flush() {
        if (dirty.empty()) return;
        for (Sq::PrunerHandle h : dirty) {
            dirty_set[h] = 0;
            PxBounds3* b;
            pruner.getPayload(h, b);
            *b = dirty_bounds[h];
        }
        pruner.updateObjectsAfterManualBoundsUpdates(dirty.data(), uint32_t(dirty.size()));
        dirty.clear();
    }
};

struct Collect : Sq::PrunerCallback {
    uint64_t* out;
    uint32_t cap, n = 0;
    PxAgain invoke(PxReal&, const Sq::PrunerPayload& p) override {
        if (n < cap) out[n] = p.data[0];
        n++;
        return true;
    }
};

// The cast check's callback (mirrored by `pruner-order-check`): records payloads; a third of them
// (splitmix64 of seed and payload) shrink the distance.
struct Shrink : Sq::PrunerCallback {
    uint64_t* out;
    uint32_t cap, n = 0;
    uint64_t seed;
    PxAgain invoke(PxReal& dist, const Sq::PrunerPayload& p) override {
        const uint64_t id = p.data[0];
        if (n < cap) out[n] = id;
        n++;
        uint64_t x = (seed << 32 | (id & 0xffffffffu)) + 0x9e3779b97f4a7c15ull;
        x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
        x = (x ^ (x >> 27)) * 0x94d049bb133111ebull;
        x ^= x >> 31;
        if (x % 3 == 0) dist = dist * (float((x >> 8) % 1000) / 1000.0f);
        return true;
    }
};

PxBounds3 bounds_of(const float* b) { return PxBounds3(PxVec3(b[0], b[1], b[2]), PxVec3(b[3], b[4], b[5])); }

}  // namespace

extern "C" {

void* rsfpx_pruner_new(uint32_t rate) {
    // The pruner allocates through the foundation; one per process (no scene needed).
    static RsfErrors err;
    static PxDefaultAllocator alloc;
    static PxFoundation* foundation = PxCreateFoundation(PX_PHYSICS_VERSION, alloc, err);
    (void)foundation;
    return new Oracle(rate);
}
void rsfpx_pruner_free(void* o) { delete static_cast<Oracle*>(o); }

uint32_t rsfpx_pruner_add(void* p, const float* b, uint64_t payload) {
    Oracle& o = *static_cast<Oracle*>(p);
    Sq::PrunerPayload pp;
    pp.data[0] = size_t(payload);
    pp.data[1] = 0;
    PxBounds3 bb = bounds_of(b);
    Sq::PrunerHandle h;
    o.pruner.addObjects(&h, &bb, &pp, 1, false);
    if (o.dirty_set.size() <= h) {
        size_t n = o.dirty_set.size() * 2;
        if (n < 1024) n = 1024;
        if (n <= h) n = h + 1;
        o.dirty_set.resize(n, 0);
        o.dirty_bounds.resize(n);
    }
    o.dirty_set[h] = 0;
    return h;
}

void rsfpx_pruner_mark(void* p, uint32_t h, const float* b) {
    Oracle& o = *static_cast<Oracle*>(p);
    o.dirty_bounds[h] = bounds_of(b);
    if (!o.dirty_set[h]) {
        o.dirty_set[h] = 1;
        o.dirty.push_back(h);
    }
}

void rsfpx_pruner_remove(void* p, uint32_t h) {
    Oracle& o = *static_cast<Oracle*>(p);
    if (o.dirty_set[h]) {
        o.dirty_set[h] = 0;
        for (size_t i = 0; i < o.dirty.size(); i++)
            if (o.dirty[i] == h) { o.dirty[i] = o.dirty.back(); o.dirty.pop_back(); break; }
    }
    o.pruner.removeObjects(&h, 1);
}

uint32_t rsfpx_pruner_bucket_len(void* p) { return static_cast<Oracle*>(p)->pruner.mBucketPruner.getNbObjects(); }

// progress, nb calls, total work units, adaptive term, bucket objects, main tree's total prims.
void rsfpx_pruner_state(void* p, int32_t* out) {
    const Sq::AABBPruner& a = static_cast<Oracle*>(p)->pruner;
    out[0] = int32_t(a.mProgress);
    out[1] = int32_t(a.mNbCalls);
    out[2] = int32_t(a.mTotalWorkUnits);
    out[3] = int32_t(a.mAdaptiveRebuildTerm);
    out[4] = int32_t(a.mBucketPruner.getNbObjects());
    out[5] = a.mAABBTree ? int32_t(a.mAABBTree->getTotalPrims()) : -1;
}

void rsfpx_pruner_after_sync(void* p) {
    Oracle& o = *static_cast<Oracle*>(p);
    o.flush();
    o.pruner.buildStep(true);
    o.pruner.commit();
}

// flushUpdates, then an overlap: a huge box (everything) when radius < 0, else a sphere.
uint32_t rsfpx_pruner_overlap(void* p, const float* center, float radius, uint64_t* out, uint32_t cap) {
    Oracle& o = *static_cast<Oracle*>(p);
    o.flush();
    o.pruner.commit();
    Collect c;
    c.out = out;
    c.cap = cap;
    const PxTransform pose(PxVec3(center[0], center[1], center[2]));
    if (radius < 0) {
        const PxBoxGeometry g(1e7f, 1e7f, 1e7f);
        const Gu::ShapeData sd(g, pose, 0.0f);
        o.pruner.overlap(sd, c);
    } else {
        const PxSphereGeometry g(radius);
        const Gu::ShapeData sd(g, pose, 0.0f);
        o.pruner.overlap(sd, c);
    }
    return c.n;
}

// flushUpdates, then a raycast (radius <= 0) or a sphere sweep. `io`: origin xyz, dir xyz, distance in;
// out: the distance, then the sweep's pruner AABB centre and extents (what the walk used).
uint32_t rsfpx_pruner_cast(void* p, float* io, float radius, uint64_t seed, uint64_t* out, uint32_t cap) {
    Oracle& o = *static_cast<Oracle*>(p);
    o.flush();
    o.pruner.commit();
    Shrink s;
    s.out = out;
    s.cap = cap;
    s.seed = seed;
    const PxVec3 origin(io[0], io[1], io[2]), dir(io[3], io[4], io[5]);
    PxReal dist = io[6];
    if (radius <= 0) {
        o.pruner.raycast(origin, dir, dist, s);
    } else {
        const PxSphereGeometry g(radius);
        const Gu::ShapeData sd(g, PxTransform(origin), 0.0f);
        const PxBounds3& b = sd.getPrunerInflatedWorldAABB();
        const PxVec3 c = b.getCenter(), e = b.getExtents();
        io[7] = c.x; io[8] = c.y; io[9] = c.z; io[10] = e.x; io[11] = e.y; io[12] = e.z;
        o.pruner.sweep(sd, dir, dist, s);
    }
    io[6] = dist;
    return s.n;
}

}  // extern "C"
