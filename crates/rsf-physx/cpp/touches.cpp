// Touch-found pairs of two dynamics: Unity's OnCollisionEnter (EntityCollisionMessage). Ids are
// body indices; a report naming a body released since is dropped.
#include "shim.h"

namespace {

struct Touches : PxSimulationEventCallback {
    RsfWorld* w = nullptr;
    std::vector<uint32_t> out;  // a0, a1 per pair, PhysX's report order

    int32_t id_of(const PxRigidActor* a) const {
        for (size_t i = 0; i < w->bodies.size(); i++)
            if (w->bodies[i] == a) return int32_t(i);
        return -1;
    }

    void onContact(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) override {
        if (h.flags & (PxContactPairHeaderFlag::eREMOVED_ACTOR_0 | PxContactPairHeaderFlag::eREMOVED_ACTOR_1)) return;
        bool found = false;
        for (PxU32 i = 0; i < n; i++) found |= bool(pairs[i].events & PxPairFlag::eNOTIFY_TOUCH_FOUND);
        const int32_t a = id_of(h.actors[0]), b = id_of(h.actors[1]);
        if (!found || a < 0 || b < 0) return;
        out.push_back(uint32_t(a));
        out.push_back(uint32_t(b));
    }
    void onConstraintBreak(PxConstraintInfo*, PxU32) override {}
    void onWake(PxActor**, PxU32) override {}
    void onSleep(PxActor**, PxU32) override {}
    void onTrigger(PxTriggerPair*, PxU32) override {}
    void onAdvance(const PxRigidBody* const*, const PxTransform*, const PxU32) override {}
};

std::unordered_map<RsfWorld*, Touches*> g_touches;

}  // namespace

void rsfpx_touches_attach(RsfWorld* w) {
    Touches* t = new Touches();
    t->w = w;
    g_touches[w] = t;
    w->scene->setSimulationEventCallback(t);
}

void rsfpx_touches_detach(RsfWorld* w) {
    auto it = g_touches.find(w);
    if (it == g_touches.end()) return;
    delete it->second;
    g_touches.erase(it);
}

extern "C" {

// Moves up to `cap` pairs (2 ids each) reported since the last call into `out`; returns their number.
uint32_t rsfpx_touches(RsfWorld* w, uint32_t* out, uint32_t cap) {
    auto it = g_touches.find(w);
    if (it == g_touches.end()) return 0;
    std::vector<uint32_t>& v = it->second->out;
    const uint32_t n = uint32_t(v.size() / 2) < cap ? uint32_t(v.size() / 2) : cap;
    for (uint32_t i = 0; i < 2 * n; i++) out[i] = v[i];
    v.erase(v.begin(), v.begin() + 2 * n);
    return n;
}

}  // extern "C"
