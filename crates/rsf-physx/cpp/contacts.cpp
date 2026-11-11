// Contact report dump (RSF_PX_CONTACTS=1), the counterpart of tools/truth DropContacts.cs.
#include "shim.h"
#include <cstdlib>

extern "C" {

struct RsfContact {
    int32_t a, b;  // dynamic index, or −(static index + 1)
    uint32_t events;  // PxPairFlag touch bits
    float p[3], n[3], sep, impulse[3];
};

}  // extern "C"

namespace {

struct Reports : PxSimulationEventCallback {
    RsfWorld* w = nullptr;
    std::vector<RsfContact> out;

    int32_t id_of(const PxRigidActor* a) const {
        if (a->getType() == PxActorType::eRIGID_STATIC) return -int32_t(size_t(a->userData));
        for (size_t i = 0; i < w->bodies.size(); i++)
            if (w->bodies[i] == a) return int32_t(i);
        return -1000000;
    }

    void onContact(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) override {
        if (h.flags & (PxContactPairHeaderFlag::eREMOVED_ACTOR_0 | PxContactPairHeaderFlag::eREMOVED_ACTOR_1)) return;
        PxContactPairPoint pts[64];
        for (PxU32 i = 0; i < n; i++) {
            const PxU32 k = pairs[i].extractContacts(pts, 64);
            RsfContact c{id_of(h.actors[0]), id_of(h.actors[1]), PxU32(pairs[i].events), {}, {}, 0, {}};
            if (k == 0) out.push_back(c);
            for (PxU32 j = 0; j < k; j++) {
                const PxContactPairPoint& q = pts[j];
                c.p[0] = q.position.x; c.p[1] = q.position.y; c.p[2] = q.position.z;
                c.n[0] = q.normal.x; c.n[1] = q.normal.y; c.n[2] = q.normal.z;
                c.sep = q.separation;
                c.impulse[0] = q.impulse.x; c.impulse[1] = q.impulse.y; c.impulse[2] = q.impulse.z;
                out.push_back(c);
            }
        }
    }
    void onConstraintBreak(PxConstraintInfo*, PxU32) override {}
    void onWake(PxActor**, PxU32) override {}
    void onSleep(PxActor**, PxU32) override {}
    void onTrigger(PxTriggerPair*, PxU32) override {}
    void onAdvance(const PxRigidBody* const*, const PxTransform*, const PxU32) override {}
};

Reports g_reports;

}  // namespace

bool rsfpx_contacts_on() {
    static const bool on = [] { const char* e = std::getenv("RSF_PX_CONTACTS"); return e && e[0] == '1'; }();
    return on;
}

void rsfpx_contacts_attach(RsfWorld* w) {
    if (!rsfpx_contacts_on()) return;
    g_reports.w = w;
    g_reports.out.clear();
    w->scene->setSimulationEventCallback(&g_reports);
}

extern "C" {

// Moves up to `cap` reports gathered since the last call into `out`; returns their number.
uint32_t rsfpx_contacts(RsfWorld* w, RsfContact* out, uint32_t cap) {
    if (g_reports.w != w) return 0;
    const uint32_t n = uint32_t(g_reports.out.size()) < cap ? uint32_t(g_reports.out.size()) : cap;
    for (uint32_t i = 0; i < n; i++) out[i] = g_reports.out[i];
    g_reports.out.clear();
    return n;
}

}  // extern "C"
