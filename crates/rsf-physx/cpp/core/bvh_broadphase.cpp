// Unity's PhysX-Custom broadphase (type 4, "BVH"; not in NVIDIA's 4.1.2), as far as it decides
// which pairs exist: each dynamic/kinematic shape keeps a stored fat box, refitted only when its
// box leaves it; pairs come from the stored boxes. Read from UnityPlayer.so
// build 26139947 (docs/archive/physx/physx-stage13.md). build.rs compiles this into the PhysX core and routes AABBManager::finalizeUpdate's
// bounds and contact distances through rsfpx_bvh_boxes; the stock broadphase then pairs the
// stored boxes with zero contact distance. RSF_PX_BVH=0 turns it off.
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <unordered_map>
#include <vector>
#include "foundation/PxBounds3.h"

using namespace physx;

namespace {

struct Stored {
    std::vector<PxBounds3> boxes;
    std::vector<PxReal> zero;
};

PxU32 bits(float f) { PxU32 b; std::memcpy(&b, &f, 4); return b; }
float from(PxU32 b) { float f; std::memcpy(&f, &b, 4); return f; }
// IntegerAABB's sortable encoding.
PxU32 enc(PxU32 b) { return PxI32(b) >= 0 ? (b | 0x80000000u) : ~b; }

// The box is encoded, widened by one 16-step of the encoding, and decoded again.
float qmin(float v) {
    const PxU32 r = (enc(bits(v)) - 16u) & ~15u;
    return from(PxI32(r) < 0 ? (r & 0x7fffffffu) : ~r);
}
float qmax(float v) {
    const PxU32 e = (enc(bits(v)) + 16u) & ~15u;
    const PxU32 r = e + 4u;
    return from(PxI32(r) < 0 ? (r & 0x7ffffff4u) : (~e ^ 4u));
}

float margin(const PxBounds3& t) {
    const float dx = t.maximum.x - t.minimum.x, dy = t.maximum.y - t.minimum.y, dz = t.maximum.z - t.minimum.z;
    return PxMin(0.05f, PxMax(dx, PxMax(dy, dz)) * 0.125f);
}

PxBounds3 fat(const PxBounds3& t, float m) { return PxBounds3(t.minimum - PxVec3(m), t.maximum + PxVec3(m)); }

bool inside(const PxBounds3& t, const PxBounds3& s) {
    for (int a = 0; a < 3; a++)
        if (s.minimum[a] > t.minimum[a] || t.maximum[a] > s.maximum[a]) return false;
    return true;
}

void update(std::vector<PxBounds3>& stored, const PxBounds3* bounds, const PxReal* cd, const PxU32* groups,
            const PxU32* handles, PxU32 n, bool added) {
    for (PxU32 i = 0; i < n; i++) {
        const PxU32 k = handles[i];
        if (stored.size() <= k) stored.resize(k + 1);
        PxBounds3 t;
        for (int a = 0; a < 3; a++) {
            t.minimum[a] = qmin(bounds[k].minimum[a] - cd[k]);
            t.maximum[a] = qmax(bounds[k].maximum[a] + cd[k]);
        }
        // Bp::FilterGroup's low two bits: 0 static, 1 kinematic, 2 dynamic.
        if ((groups[k] & 3) == 0) { stored[k] = t; continue; }
        const float m = margin(t);
        PxBounds3& s = stored[k];
        // Unity's shrink refit (box > 2x tight + 4m + 0.001) is off in its scenes: docs/archive/physx/physx-stage13.md.
        if (added || !inside(t, s)) s = fat(t, m);
    }
}

bool enabled() {
    static const int on = [] { const char* e = std::getenv("RSF_PX_BVH"); return e && e[0] == '0' ? 0 : 1; }();
    return on != 0;
}

}  // namespace

// One state per AABBManager. A manager reusing a freed one's address re-adds every handle first.
void rsfpx_bvh_boxes(const void* manager, const PxBounds3* bounds, const PxReal* cd, const PxU32* groups,
                     const PxU32* added, PxU32 n_added, const PxU32* updated, PxU32 n_updated, PxU32 capacity,
                     const PxBounds3** out_bounds, const PxReal** out_cd) {
    if (!enabled()) return;
    static std::mutex lock;
    static std::unordered_map<const void*, Stored> states;
    lock.lock();
    Stored& st = states[manager];  // stays where it is when the map grows
    lock.unlock();
    update(st.boxes, bounds, cd, groups, added, n_added, true);
    update(st.boxes, bounds, cd, groups, updated, n_updated, false);
    if (st.boxes.size() < capacity) st.boxes.resize(capacity);
    if (st.zero.size() < capacity) st.zero.resize(capacity, 0.f);
    *out_bounds = st.boxes.data();
    *out_cd = st.zero.data();
}
