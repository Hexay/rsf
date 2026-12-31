// Broadphase pairs of one body, read from PhysX's internals (research/physx-spike.md § Sleep rule).
#include "shim.h"
#include "NpRigidDynamic.h"
#include "ScBodySim.h"
#include "ScShapeSim.h"
#include "ScRigidSim.h"
#include "ScElementSimInteraction.h"

extern "C" {

// Writes one entry per interaction of body `id`: partner actor userData | InteractionType << 24.
// Returns PhysX's counted-interaction number (the sleep test's clusterFactor − 1).
uint32_t rsfpx_pairs(RsfWorld* w, uint32_t id, uint32_t* out, uint32_t cap, uint32_t* n_out) {
    *n_out = 0;
    if (id >= w->bodies.size() || !w->bodies[id]) return 0;
    NpRigidDynamic* np = static_cast<NpRigidDynamic*>(w->bodies[id]);
    Sc::BodySim* sim = np->getScbBodyFast().getScBody().getSim();
    if (!sim) return 0;
    Sc::Interaction** it = sim->getActorInteractions();
    const PxU32 count = sim->getActorInteractionCount();
    for (PxU32 i = 0; i < count && *n_out < cap; i++) {
        const PxU32 type = PxU32(it[i]->getType());
        if (type >= Sc::InteractionType::eTRACKED_IN_SCENE_COUNT) continue;
        Sc::ElementSimInteraction* e = static_cast<Sc::ElementSimInteraction*>(it[i]);
        Sc::ElementSim& other = (&e->getElement0().getActor() == sim) ? e->getElement1() : e->getElement0();
        PxActor* a = static_cast<Sc::ShapeSim&>(other).getRbSim().getPxActor();
        out[(*n_out)++] = PxU32(size_t(a->userData)) | (type << 24);
    }
    return sim->getNumCountedInteractions();
}

// Writes the other actor of each of body `id`'s contact pairs, asleep or not: a body index, or −(static index + 1).
// Returns how many there are, which may be more than `cap`.
uint32_t rsfpx_partners(RsfWorld* w, uint32_t id, int32_t* out, uint32_t cap) {
    if (id >= w->bodies.size() || !w->bodies[id]) return 0;
    Sc::BodySim* sim = static_cast<NpRigidDynamic*>(w->bodies[id])->getScbBodyFast().getScBody().getSim();
    if (!sim) return 0;
    Sc::Interaction** it = sim->getActorInteractions();
    uint32_t n = 0;
    for (PxU32 i = 0, count = sim->getActorInteractionCount(); i < count; i++) {
        if (it[i]->getType() != Sc::InteractionType::eOVERLAP) continue;
        Sc::ElementSimInteraction* e = static_cast<Sc::ElementSimInteraction*>(it[i]);
        Sc::ElementSim& other = (&e->getElement0().getActor() == sim) ? e->getElement1() : e->getElement0();
        PxActor* a = static_cast<Sc::ShapeSim&>(other).getRbSim().getPxActor();
        int32_t who = -int32_t(size_t(a->userData));
        if (a->getType() != PxActorType::eRIGID_STATIC)
            for (size_t k = 0; k < w->bodies.size(); k++)
                if (w->bodies[k] == a) who = int32_t(k);
        if (n < cap) out[n] = who;
        n++;
    }
    return n;
}

}  // extern "C"
