// PxVehicleNoDrive over one of the world's bodies: the WheelCollider spike (research/vehicles/car-sim.md § d3).
#include "shim.h"
#include "vehicle/PxVehicleSDK.h"
#include "vehicle/PxVehicleNoDrive.h"
#include "vehicle/PxVehicleUpdate.h"
#include "vehicle/PxVehicleTireFriction.h"
#include "PxVehicleSuspWheelTire4.h"

extern "C" {

// Actor-frame vectors are relative to the actor (not the centre of mass) unless named otherwise.
struct RsfWheel {
    float radius, width, mass, moi, damping;
    float spring, damper, max_compression, max_droop, sprung_mass;
    float centre[3];     // wheel centre at rest, from the centre of mass
    float susp_dir[3];   // travel direction, actor frame
    float susp_app[3], tire_app[3];  // force application points, from the centre of mass
    uint32_t layer_mask; // raycast hits shapes whose query word0 (Unity layer) bit is set
};

struct RsfWheelOut {
    float jounce, spring_force, tire_friction;
    uint32_t in_air;
    float point[3], normal[3];
    float start[3], dir[3], length;
    float long_dir[3], lat_dir[3];  // WheelHit.forwardDir / sidewaysDir
};

struct RsfVehicleOut {
    float lin_vel[3], ang_vel[3];
    uint32_t stay_sleeping, wakeup;
};

struct RsfVehicle {
    PxVehicleNoDrive* veh = nullptr;
    PxBatchQuery* bq = nullptr;
    PxVehicleDrivableSurfaceToTireFrictionPairs* pairs = nullptr;
    PxMaterial* material = nullptr;
    std::vector<PxRaycastQueryResult> results;
    std::vector<PxRaycastHit> hits;
    std::vector<PxWheelQueryResult> wheels;
    uint32_t n = 0;
};

// Query word0 = the shape's Unity layer (low 5 bits); word1 = body id + 1 on a vehicle's own shapes, which its
// wheels (query word1 the same) never hit; word2 ≠ 0 = a trigger shape, skipped as Unity's wheel prefilter does (wheelcollider.md § Query filter).
static PxQueryHitType::Enum wheel_filter(PxFilterData q, PxFilterData o, const void*, PxU32, PxHitFlags&) {
    if (o.word2 != 0 || (o.word1 != 0 && o.word1 == q.word1) || !(q.word0 & (1u << (o.word0 & 31)))) return PxQueryHitType::eNONE;
    return PxQueryHitType::eBLOCK;
}

static PxVec3 v3(const float* f) { return PxVec3(f[0], f[1], f[2]); }
static void put(float* f, const PxVec3& v) { f[0] = v.x; f[1] = v.y; f[2] = v.z; }

// mode 0: velocity change (PhysX's default), 1: acceleration.
// Unity's WheelCollider friction curves at stiffness 0 (all CarPhysics uses): no tyre force, no wheel torque.
static void zero_tire(const void*, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32, PxF32,
                      PxF32& wheel_torque, PxF32& long_force, PxF32& lat_force, PxF32& align_moment) {
    wheel_torque = long_force = lat_force = align_moment = 0.0f;
}

bool rsfpx_vehicle_sdk(RsfWorld* w, uint32_t mode) {
    if (!w->vehicle_sdk && !PxInitVehicleSDK(*w->physics)) return false;
    w->vehicle_sdk = true;
    PxVehicleSetBasisVectors(PxVec3(0, 1, 0), PxVec3(0, 0, 1));
    PxVehicleSetUpdateMode(mode ? PxVehicleUpdateMode::eACCELERATION : PxVehicleUpdateMode::eVELOCITY_CHANGE);
    return true;
}

static void set_offsets(PxVehicleWheelsSimData& sim, uint32_t i, const RsfWheel& x) {
    sim.setWheelCentreOffset(i, v3(x.centre));
    sim.setSuspForceAppPointOffset(i, v3(x.susp_app));
    sim.setTireForceAppPointOffset(i, v3(x.tire_app));
}

// Every wheel's sprung mass and offsets, as Unity's ResetSprungMasses writes them; the rest of its data is kept.
void rsfpx_vehicle_reset_sprung_masses(RsfVehicle* v, const RsfWheel* wh) {
    PxVehicleWheelsSimData& sim = v->veh->mWheelsSimData;
    for (uint32_t i = 0; i < v->n; i++) {
        PxVehicleSuspensionData sd = sim.getSuspensionData(i);
        sd.mSprungMass = wh[i].sprung_mass;
        sim.setSuspensionData(i, sd);
        set_offsets(sim, i, wh[i]);
    }
}

RsfVehicle* rsfpx_vehicle_new(RsfWorld* w, uint32_t body, const RsfWheel* wh, uint32_t n, uint32_t sim_flags) {
    if (body >= w->bodies.size() || !w->bodies[body] || n == 0) return nullptr;
    PxRigidDynamic* actor = w->bodies[body];
    std::vector<PxShape*> shapes(actor->getNbShapes());
    actor->getShapes(shapes.data(), (PxU32)shapes.size());
    for (PxShape* s : shapes) s->setQueryFilterData(PxFilterData(s->getQueryFilterData().word0, body + 1, 0, 0));
    PxVehicleWheelsSimData* sim = PxVehicleWheelsSimData::allocate(n);
    for (uint32_t i = 0; i < n; i++) {
        const RsfWheel& x = wh[i];
        PxVehicleWheelData wd;
        wd.mRadius = x.radius; wd.mWidth = x.width; wd.mMass = x.mass; wd.mMOI = x.moi; wd.mDampingRate = x.damping;
        wd.mMaxBrakeTorque = 1e9f; wd.mMaxHandBrakeTorque = 0; wd.mMaxSteer = PxPi * 0.5f; wd.mToeAngle = 0;
        PxVehicleSuspensionData sd;
        sd.mSpringStrength = x.spring; sd.mSpringDamperRate = x.damper; sd.mMaxCompression = x.max_compression;
        sd.mMaxDroop = x.max_droop; sd.mSprungMass = x.sprung_mass;
        PxVehicleTireData td;
        sim->setWheelData(i, wd);
        sim->setSuspensionData(i, sd);
        sim->setTireData(i, td);
        set_offsets(*sim, i, x);
        sim->setSuspTravelDirection(i, v3(x.susp_dir));
        sim->setSceneQueryFilterData(i, PxFilterData(x.layer_mask, body + 1, 0, 0));
        sim->setWheelShapeMapping(i, -1);
    }
    sim->setSubStepCount(1000.0f, 1, 1);
    sim->setFlags(PxVehicleWheelsSimFlags(sim_flags));
    auto* v = new RsfVehicle();
    v->n = n;
    v->veh = PxVehicleNoDrive::allocate(n);
    v->veh->setup(w->physics, actor, *sim);
    sim->free();
    v->material = w->physics->createMaterial(0, 0, 0);
    const PxMaterial* mats[1] = {v->material};
    PxVehicleDrivableSurfaceType types[1];
    types[0].mType = 0;
    v->pairs = PxVehicleDrivableSurfaceToTireFrictionPairs::allocate(1, 1);
    v->pairs->setup(1, 1, mats, types);
    // A nonzero pair friction keeps PhysX's sticky-tyre timers and constraints running (they're skipped at zero);
    // the tyre forces themselves come from zero_tire.
    v->pairs->setTypePairFriction(0, 0, 1.0f);
    v->veh->mWheelsDynData.setTireForceShaderFunction(zero_tire);
    for (uint32_t i = 0; i < n; i++) v->veh->mWheelsDynData.setTireForceShaderData(i, v);
    v->results.resize(n);
    v->hits.resize(n);
    v->wheels.resize(n);
    PxBatchQueryDesc d(n, 0, 0);
    d.queryMemory.userRaycastResultBuffer = v->results.data();
    d.queryMemory.userRaycastTouchBuffer = v->hits.data();
    d.queryMemory.raycastTouchBufferSize = n;
    d.preFilterShader = wheel_filter;
    v->bq = w->scene->createBatchQuery(d);
    return v;
}

void rsfpx_vehicle_rest(RsfVehicle* v) { v->veh->setToRestState(); }


// Overwrites the first `n` words of the first PxVehicleWheels4DynData (wheel speeds, corrected speeds, rotation
// angles, low-speed timers, jounces: 24 floats) with a dump of Unity's; the stock layout has
// mWheels4DynData as PxVehicleWheelsDynData's first member.
void rsfpx_vehicle_seed_dyn(RsfVehicle* v, const uint32_t* words, uint32_t n) {
    uint32_t* dyn = *reinterpret_cast<uint32_t**>(&v->veh->mWheelsDynData);
    for (uint32_t i = 0; i < n && i < 24; i++) dyn[i] = words[i];
}

void rsfpx_vehicle_read_dyn(RsfVehicle* v, uint32_t* words, uint32_t n) {
    const uint32_t* dyn = *reinterpret_cast<uint32_t* const*>(&v->veh->mWheelsDynData);
    for (uint32_t i = 0; i < n && i < 256; i++) words[i] = dyn[i];
}

// WheelCollider motorTorque / brakeTorque / steerAngle (radians) per wheel.
void rsfpx_vehicle_controls(RsfVehicle* v, const float* drive, const float* brake, const float* steer) {
    for (uint32_t i = 0; i < v->n; i++) {
        v->veh->setDriveTorque(i, drive[i]);
        v->veh->setBrakeTorque(i, brake[i]);
        v->veh->setSteerAngle(i, steer[i]);
    }
}

struct RsfWheelRay {
    float start[3], dir[3], length;
    uint32_t layer_mask;
    uint32_t on_terrain;  // the blocking hit is a height field's
};

// The suspension raycasts, kept for the next rsfpx_vehicle_update.
void rsfpx_vehicle_raycast(RsfVehicle* v, RsfWheelRay* out) {
    PxVehicleWheels* vs[1] = {v->veh};
    PxVehicleSuspensionRaycasts(v->bq, 1, vs, v->n, v->results.data());
    const PxVehicleWheels4DynData* dyn = v->veh->mWheelsDynData.getWheel4DynData();
    for (uint32_t i = 0; i < v->n; i++) {
        const auto& ray = reinterpret_cast<const PxVehicleWheels4DynData::SuspLineRaycast&>(dyn[i / 4].mQueryOrCachedHitResults);
        const PxRaycastQueryResult& r = v->results[i];
        put(out[i].start, ray.mStarts[i % 4]);
        put(out[i].dir, ray.mDirs[i % 4]);
        out[i].length = ray.mLengths[i % 4];
        out[i].layer_mask = v->veh->mWheelsSimData.getSceneQueryFilterData(i).word0;
        out[i].on_terrain = r.hasBlock && r.block.shape->getGeometryType() == PxGeometryType::eHEIGHTFIELD;
    }
}

// PxVehicleUpdates on the last raycasts; the actor's velocities change as PhysX's update mode says.
// `inject` (n × 7: flag, point xyz, normal xyz; null = none): replaces a wheel's blocking hit point/normal
// (the update builds its hit plane from these two only).
void rsfpx_vehicle_update(RsfVehicle* v, float dt, const float* gravity, RsfWheelOut* out, RsfVehicleOut* vo, const float* inject) {
    PxVehicleWheels* vs[1] = {v->veh};
    for (uint32_t i = 0; inject && i < v->n; i++) {
        const float* x = inject + 7 * i;
        if (x[0] != 0 && v->results[i].hasBlock) {
            v->results[i].block.position = v3(x + 1);
            v->results[i].block.normal = v3(x + 4);
        }
    }
    PxVehicleWheelQueryResult q[1] = {{v->wheels.data(), v->n}};
    PxVehicleUpdates(dt, v3(gravity), *v->pairs, 1, vs, q);
    // The update's velocity writes (setLinearVelocity/setAngularVelocity in velocity-change mode) read back.
    PxRigidDynamic* a = v->veh->getRigidDynamicActor();
    put(vo->lin_vel, a->getLinearVelocity());
    put(vo->ang_vel, a->getAngularVelocity());
    vo->stay_sleeping = a->isSleeping();
    vo->wakeup = 0;
    for (uint32_t i = 0; i < v->n; i++) {
        const PxWheelQueryResult& r = v->wheels[i];
        RsfWheelOut& o = out[i];
        o.jounce = r.suspJounce; o.spring_force = r.suspSpringForce; o.tire_friction = r.tireFriction;
        o.in_air = r.isInAir;
        put(o.point, r.tireContactPoint); put(o.normal, r.tireContactNormal);
        put(o.start, r.suspLineStart); put(o.dir, r.suspLineDir); o.length = r.suspLineLength;
        put(o.long_dir, r.tireLongitudinalDir); put(o.lat_dir, r.tireLateralDir);
    }
}

void rsfpx_vehicle_free(RsfVehicle* v) {
    if (!v) return;
    v->bq->release();
    v->pairs->release();
    v->material->release();
    v->veh->free();
    delete v;
}

bool rsfpx_sprung_masses(uint32_t n, const float* offsets, const float* com, float mass, uint32_t gravity_dir, float* out) {
    if (n == 0 || n > PX_MAX_NB_WHEELS) return false;
    PxVec3 p[PX_MAX_NB_WHEELS];
    for (uint32_t i = 0; i < n; i++) p[i] = PxVec3(offsets[3 * i], offsets[3 * i + 1], offsets[3 * i + 2]);
    PxVehicleComputeSprungMasses(n, p, PxVec3(com[0], com[1], com[2]), mass, gravity_dir, out);
    return true;
}

}  // extern "C"
