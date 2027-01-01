// The scene's one PxSimulationEventCallback, made with the scene and freed before it:
// - touches: touch-found pairs of two dynamics, Unity's OnCollisionEnter (EntityCollisionMessage).
//   Ids are body indices; a report naming a body released since is dropped.
// - reports: touches found on a reporting shape (a thrown body's OnCollisionEnter), with the
//   first contact point; any counterpart, statics included.
// - contacts (RSF_PX_CONTACTS=1): every report with its points, the counterpart of tools/truth
//   DropContacts.cs.
#include "shim.h"
#include <cstdlib>

extern "C" {

struct RsfContact {
    int32_t a, b;  // dynamic index, or −(static index + 1)
    uint32_t events;  // PxPairFlag touch bits
    float p[3], n[3], sep, impulse[3];
};

// A touch found on a reporting shape (filter word2 bit 0): actor ids as RsfContact's, each
// shape's index in its actor, the pair's first contact point; n points from shape b to shape a;
// impulse: its points' impulses summed in point order (Unity's Collision.impulse).
struct RsfReport {
    int32_t a, b;
    uint32_t sa, sb;
    float p[3], n[3], impulse[3];
    float velocity[3];  // actor b's linear velocity less a's, before the solver
    uint32_t layers[2];
};

}  // extern "C"

namespace {

struct Events : PxSimulationEventCallback {
    RsfWorld* w = nullptr;
    std::vector<uint32_t> touches;  // a0, a1 per pair, PhysX's report order
    std::vector<RsfContact> contacts;
    std::vector<RsfReport> reports;

    int32_t body_of(const PxRigidActor* a) const {
        for (size_t i = 0; i < w->bodies.size(); i++)
            if (w->bodies[i] == a) return int32_t(i);
        return -1;
    }

    int32_t id_of(const PxRigidActor* a) const {
        if (a->getType() == PxActorType::eRIGID_STATIC) return -int32_t(size_t(a->userData));
        const int32_t i = body_of(a);
        return i < 0 ? -1000000 : i;
    }

    void touch(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) {
        bool found = false;
        for (PxU32 i = 0; i < n; i++) found |= bool(pairs[i].events & PxPairFlag::eNOTIFY_TOUCH_FOUND);
        if (!found) return;
        const int32_t a = body_of(h.actors[0]), b = body_of(h.actors[1]);
        if (a < 0 || b < 0) return;
        touches.push_back(uint32_t(a));
        touches.push_back(uint32_t(b));
    }

    void dump(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) {
        PxContactPairPoint pts[64];
        for (PxU32 i = 0; i < n; i++) {
            const PxU32 k = pairs[i].extractContacts(pts, 64);
            RsfContact c{id_of(h.actors[0]), id_of(h.actors[1]), PxU32(pairs[i].events), {}, {}, 0, {}};
            if (k == 0) contacts.push_back(c);
            for (PxU32 j = 0; j < k; j++) {
                const PxContactPairPoint& q = pts[j];
                c.p[0] = q.position.x; c.p[1] = q.position.y; c.p[2] = q.position.z;
                c.n[0] = q.normal.x; c.n[1] = q.normal.y; c.n[2] = q.normal.z;
                c.sep = q.separation;
                c.impulse[0] = q.impulse.x; c.impulse[1] = q.impulse.y; c.impulse[2] = q.impulse.z;
                contacts.push_back(c);
            }
        }
    }

    static uint32_t shape_index(const PxRigidActor* a, const PxShape* s) {
        PxShape* buf[1];
        for (PxU32 i = 0, k = a->getNbShapes(); i < k; i++)
            if (a->getShapes(buf, 1, i) == 1 && buf[0] == s) return i;
        return UINT32_MAX;
    }

    // PhysX gives zero for a CCD pass's touch, vanilla the speed the step began with (data/repro/rides.txt).
    PxVec3 velocity_of(const PxRigidActor* a, const PxVec3& given) const {
        if (!given.isZero() || a->getType() == PxActorType::eRIGID_STATIC) return given;
        const int32_t i = body_of(a);
        return i >= 0 && size_t(i) < w->before.size() ? w->before[size_t(i)] : given;
    }

    // Pair `i`'s: the last item set that starts at or before it (one per CCD pass).
    PxVec3 relative_velocity(const PxContactPairHeader& h, PxU32 i) const {
        PxVec3 a(0.0f), b(0.0f);
        PxContactPairExtraDataIterator it(h.extraDataStream, h.extraDataStreamSize);
        while (it.nextItemSet() && it.contactPairIndex <= i)
            if (it.preSolverVelocity) {
                a = it.preSolverVelocity->linearVelocity[0];
                b = it.preSolverVelocity->linearVelocity[1];
            }
        return velocity_of(h.actors[1], b) - velocity_of(h.actors[0], a);
    }

    void report(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) {
        for (PxU32 i = 0; i < n; i++) {
            const PxContactPair& c = pairs[i];
            if (!(c.events & PxPairFlag::eNOTIFY_TOUCH_FOUND) || (c.flags & (PxContactPairFlag::eREMOVED_SHAPE_0 | PxContactPairFlag::eREMOVED_SHAPE_1))) continue;
            if (!((c.shapes[0]->getSimulationFilterData().word2 | c.shapes[1]->getSimulationFilterData().word2) & 1)) continue;
            PxContactPairPoint pt[64];
            RsfReport r{id_of(h.actors[0]), id_of(h.actors[1]), shape_index(h.actors[0], c.shapes[0]), shape_index(h.actors[1], c.shapes[1]), {}, {}, {}, {}, {c.shapes[0]->getQueryFilterData().word0, c.shapes[1]->getQueryFilterData().word0}};
            const PxVec3 v = relative_velocity(h, i);
            r.velocity[0] = v.x; r.velocity[1] = v.y; r.velocity[2] = v.z;
            const PxU32 k = c.extractContacts(pt, 64);
            if (k > 0) {
                r.p[0] = pt[0].position.x; r.p[1] = pt[0].position.y; r.p[2] = pt[0].position.z;
                r.n[0] = pt[0].normal.x; r.n[1] = pt[0].normal.y; r.n[2] = pt[0].normal.z;
            }
            for (PxU32 j = 0; j < k; j++) {
                r.impulse[0] += pt[j].impulse.x; r.impulse[1] += pt[j].impulse.y; r.impulse[2] += pt[j].impulse.z;
            }
            reports.push_back(r);
        }
    }

    void onContact(const PxContactPairHeader& h, const PxContactPair* pairs, PxU32 n) override {
        if (h.flags & (PxContactPairHeaderFlag::eREMOVED_ACTOR_0 | PxContactPairHeaderFlag::eREMOVED_ACTOR_1)) return;
        touch(h, pairs, n);
        report(h, pairs, n);
        if (rsfpx_contacts_on()) dump(h, pairs, n);
    }
    void onConstraintBreak(PxConstraintInfo*, PxU32) override {}
    void onWake(PxActor**, PxU32) override {}
    void onSleep(PxActor**, PxU32) override {}
    void onTrigger(PxTriggerPair*, PxU32) override {}
    void onAdvance(const PxRigidBody* const*, const PxTransform*, const PxU32) override {}
};

Events* events_of(RsfWorld* w) { return static_cast<Events*>(w->events); }

}  // namespace

bool rsfpx_contacts_on() {
    static const bool on = [] { const char* e = std::getenv("RSF_PX_CONTACTS"); return e && e[0] == '1'; }();
    return on;
}

void rsfpx_events_attach(RsfWorld* w) {
    Events* e = new Events();
    e->w = w;
    w->events = e;
    w->scene->setSimulationEventCallback(e);
}

void rsfpx_events_detach(RsfWorld* w) {
    delete events_of(w);
    w->events = nullptr;
}

extern "C" {

// Moves up to `cap` pairs (2 ids each) reported since the last call into `out`; returns their number.
uint32_t rsfpx_touches(RsfWorld* w, uint32_t* out, uint32_t cap) {
    Events* e = events_of(w);
    if (!e) return 0;
    std::vector<uint32_t>& v = e->touches;
    const uint32_t n = uint32_t(v.size() / 2) < cap ? uint32_t(v.size() / 2) : cap;
    for (uint32_t i = 0; i < 2 * n; i++) out[i] = v[i];
    v.erase(v.begin(), v.begin() + 2 * n);
    return n;
}

// Moves up to `cap` reports (RsfReport) gathered since the last call into `out`; returns their number.
uint32_t rsfpx_reports(RsfWorld* w, RsfReport* out, uint32_t cap) {
    Events* e = events_of(w);
    if (!e) return 0;
    std::vector<RsfReport>& v = e->reports;
    const uint32_t n = uint32_t(v.size()) < cap ? uint32_t(v.size()) : cap;
    for (uint32_t i = 0; i < n; i++) out[i] = v[i];
    v.erase(v.begin(), v.begin() + n);
    return n;
}

// Body `id`'s shapes report their touches (filter word2 bit 0); before its first step.
void rsfpx_set_reports(RsfWorld* w, uint32_t id) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (!a) return;
    PxShape* buf[1];
    for (PxU32 i = 0, k = a->getNbShapes(); i < k; i++) {
        if (a->getShapes(buf, 1, i) != 1) continue;
        PxFilterData f = buf[0]->getSimulationFilterData();
        f.word2 |= 1;
        buf[0]->setSimulationFilterData(f);
    }
}

// PxRigidDynamicLockFlags on body `id`.
void rsfpx_set_lock_flags(RsfWorld* w, uint32_t id, uint32_t flags) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (a) a->setRigidDynamicLockFlags(PxRigidDynamicLockFlags(PxU8(flags)));
}

// Moves up to `cap` contact reports gathered since the last call into `out`; returns their number.
uint32_t rsfpx_contacts(RsfWorld* w, RsfContact* out, uint32_t cap) {
    Events* e = events_of(w);
    if (!e) return 0;
    std::vector<RsfContact>& v = e->contacts;
    const uint32_t n = uint32_t(v.size()) < cap ? uint32_t(v.size()) : cap;
    for (uint32_t i = 0; i < n; i++) out[i] = v[i];
    v.erase(v.begin(), v.begin() + n);
    return n;
}

// The last step's awake dynamic bodies, contact pairs, and those of them that touch.
void rsfpx_load(RsfWorld* w, uint32_t* out) {
    PxSimulationStatistics s;
    w->scene->getSimulationStatistics(s);
    out[0] = s.nbActiveDynamicBodies;
    out[1] = s.nbDiscreteContactPairsTotal;
    out[2] = s.nbDiscreteContactPairsWithContacts;
}

}  // extern "C"
