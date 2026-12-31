// Constraint IDs given by the server (src/constraint_pool.rs) in place of the scene's own, and a one-row constraint
// standing in for a joint ours doesn't simulate (research/vehicles/wheelcollider.md § Constraint ids).
#include "vehicle.h"
#define private public
#define protected public
#include "NpConstraint.h"
#include "NpScene.h"
#include "ScConstraintCore.h"
#include "ScConstraintSim.h"
#include "ScScene.h"
#include "DyContext.h"
#include "PxVehicleSuspWheelTire4.h"
#include "PxVehicleSuspLimitConstraintShader.h"
#undef private
#undef protected

namespace {

// Null while the body is out of the scene.
Sc::ConstraintSim* sim_of(PxConstraint* c) {
    return static_cast<NpConstraint*>(c)->getScbConstraint().getScConstraint().getSim();
}

PxConstraint* block(RsfVehicle* v, uint32_t b) {
    auto* dyn = const_cast<PxVehicleWheels4DynData*>(v->veh->mWheelsDynData.getWheel4DynData());
    return dyn[b].getVehicletConstraintShader().getPxConstraint();
}

// The write-back slot follows the index (ScConstraintSim.cpp's constructor).
uint32_t swap_index(Sc::ConstraintSim* s, uint32_t id) {
    auto& pool = s->mScene.getDynamicsContext()->getConstraintWriteBackPool();
    if (id >= pool.size()) pool.resize(id + 1);
    pool[id].initialize();
    const uint32_t was = s->mLowLevelConstraint.index;
    s->mLowLevelConstraint.index = id;
    return was;
}

struct Row : PxConstraintConnector {
    PxConstraint* con = nullptr;
    uint32_t own_id = UINT32_MAX;
    uint32_t data = 0;

    static PxU32 prep(Px1DConstraint* c, PxVec3& offset, PxU32, PxConstraintInvMassScale& s, const void*, const PxTransform& a,
                      const PxTransform& b, bool, PxVec3& ca, PxVec3& cb) {
        s.linear0 = s.angular0 = s.linear1 = s.angular1 = 1.0f;
        offset = PxVec3(0);
        ca = a.p;
        cb = b.p;
        c->linear0 = c->linear1 = PxVec3(1, 0, 0);
        c->angular0 = c->angular1 = PxVec3(0);
        return 1;
    }
    static void project(const void*, PxTransform&, PxTransform&, bool) {}
    static void draw(PxConstraintVisualizer&, const void*, const PxTransform&, const PxTransform&, PxU32) {}

    void* prepareData() override { return &data; }
    bool updatePvdProperties(pvdsdk::PvdDataStream&, const PxConstraint*, PxPvdUpdateType::Enum) const override { return true; }
    void onConstraintRelease() override {}
    void onComShift(PxU32) override {}
    void onOriginShift(const PxVec3&) override {}
    void* getExternalReference(PxU32& type) override { type = PxConstraintExtIDs::eNEXT_FREE_ID; return this; }
    PxBase* getSerializable() override { return nullptr; }
    PxConstraintSolverPrep getPrep() const override { return prep; }
    const void* getConstantBlock() const override { return &data; }
};

}  // namespace

void restore_constraint_ids(RsfVehicle* v) {
    for (uint32_t b = 0; b < v->own_ids.size(); b++)
        if (Sc::ConstraintSim* s = sim_of(block(v, b)))
            if (v->own_ids[b] != UINT32_MAX) swap_index(s, v->own_ids[b]);
    v->own_ids.clear();
}

void constraints_in_scene(RsfVehicle* v, bool in) {
    if (!in) restore_constraint_ids(v);
    for (uint32_t b = 0; b < (v->n + 3) / 4; b++) {
        NpConstraint& c = *static_cast<NpConstraint*>(block(v, b));
        NpScene* now = c.getNpScene();
        NpScene* want = in ? static_cast<NpScene*>(v->veh->getRigidDynamicActor()->getScene()) : nullptr;
        if (now == want) continue;
        if (now) {
            now->removeFromConstraintList(c);
            now->getScene().removeConstraint(c.getScbConstraint());
        }
        if (want) {
            want->addToConstraintList(c);
            want->getScene().addConstraint(c.getScbConstraint());
        }
    }
}

extern "C" {

// One ID per block of four wheels. Kept until the vehicle is freed, which must come before its body leaves the scene.
void rsfpx_vehicle_set_constraint_ids(RsfVehicle* v, const uint32_t* ids) {
    const uint32_t blocks = (v->n + 3) / 4;
    v->own_ids.resize(blocks, UINT32_MAX);
    for (uint32_t b = 0; b < blocks; b++) {
        Sc::ConstraintSim* s = sim_of(block(v, b));
        if (!s) continue;
        const uint32_t was = swap_index(s, ids[b]);
        if (v->own_ids[b] == UINT32_MAX) v->own_ids[b] = was;
    }
}

// The vehicle's rays pass through body `id`'s shapes, as through its own.
void rsfpx_vehicle_pass(RsfWorld* w, uint32_t vehicle_body, uint32_t id) {
    if (id >= w->bodies.size() || !w->bodies[id]) return;
    std::vector<PxShape*> shapes(w->bodies[id]->getNbShapes());
    w->bodies[id]->getShapes(shapes.data(), PxU32(shapes.size()));
    for (PxShape* s : shapes) {
        PxFilterData d = s->getQueryFilterData();
        d.word1 = vehicle_body + 1;
        s->setQueryFilterData(d);
    }
}

// The joint's constraint takes ID `id`; returns the one it had (UINT32_MAX: a body of it is out of the scene).
uint32_t rsfpx_joint_set_id(PxJoint* j, uint32_t id) {
    Sc::ConstraintSim* s = sim_of(j->getConstraint());
    return s ? swap_index(s, id) : UINT32_MAX;
}

// `other` UINT32_MAX: the world.
void* rsfpx_row_new(RsfWorld* w, uint32_t body, uint32_t other, uint32_t id) {
    const auto live = [&](uint32_t b) { return b < w->bodies.size() && w->bodies[b]; };
    if (!live(body) || (other != UINT32_MAX && !live(other))) return nullptr;
    static const PxConstraintShaderTable table = {Row::prep, Row::project, Row::draw, PxConstraintFlag::Enum(0)};
    Row* r = new Row();
    r->con = w->physics->createConstraint(w->bodies[body], other == UINT32_MAX ? nullptr : w->bodies[other], *r, table, sizeof(r->data));
    if (Sc::ConstraintSim* s = sim_of(r->con)) r->own_id = swap_index(s, id);
    return r;
}

void rsfpx_row_free(void* p) {
    Row* r = static_cast<Row*>(p);
    if (Sc::ConstraintSim* s = sim_of(r->con))
        if (r->own_id != UINT32_MAX) swap_index(s, r->own_id);
    r->con->release();
    delete r;
}

}  // extern "C"
