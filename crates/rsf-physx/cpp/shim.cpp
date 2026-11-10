// Flat C API over PhysX 4.1.2 for the spike (src/lib.rs mirrors these structs).
#include "PxPhysicsAPI.h"
#include <vector>

using namespace physx;

extern "C" {

struct RsfSceneCfg {
    float gravity[3];
    float bounce_threshold;
    float friction_offset_threshold;
    float friction_correlation_distance;
    float wake_counter_reset;
    uint32_t scene_flags;  // PxSceneFlags bits
    uint32_t friction_type;  // PxFrictionType
    uint32_t solver_type;    // PxSolverType
    uint32_t broadphase;     // PxBroadPhaseType
    uint32_t ccd_max_passes;
    uint32_t threads;
};

struct RsfShape {
    uint32_t kind;  // 0 box(a,b,c half extents) 1 sphere(a) 2 capsule(a radius, b half height) 3 convex 4 trimesh
    float a, b, c;
    float pose[7];  // local p xyz, q xyzw
    float scale[3];
    float static_friction, dynamic_friction, restitution;
    uint32_t friction_combine, restitution_combine;
    float contact_offset, rest_offset;
    const float* verts;
    uint32_t nverts;
    const uint32_t* tris;
    uint32_t ntris;
    uint32_t cook_flags;  // PxMeshPreprocessingFlags / PxConvexFlags bits
};

struct RsfBody {
    float mass;
    float inertia[3];
    float com_pose[7];
    float linear_damping, angular_damping;
    float sleep_threshold, stabilization_threshold;
    float max_angular_velocity, max_depenetration_velocity;
    uint32_t pos_iters, vel_iters;
    uint32_t body_flags;  // PxRigidBodyFlags bits
    float lin_vel[3], ang_vel[3];
    float wake_counter;  // < 0: leave PhysX's default
};

struct RsfState {
    float p[3], q[4], v[3], w[3];
    uint32_t sleeping;
};

struct RsfWorld {
    PxDefaultAllocator alloc;
    PxDefaultErrorCallback err;
    PxFoundation* foundation = nullptr;
    PxPhysics* physics = nullptr;
    PxCooking* cooking = nullptr;
    PxDefaultCpuDispatcher* dispatcher = nullptr;
    PxScene* scene = nullptr;
    std::vector<PxRigidDynamic*> bodies;
};

static PxFilterFlags filter_shader(PxFilterObjectAttributes a0, PxFilterData, PxFilterObjectAttributes a1,
                                   PxFilterData, PxPairFlags& flags, const void*, PxU32) {
    if (PxFilterObjectIsTrigger(a0) || PxFilterObjectIsTrigger(a1)) {
        flags = PxPairFlag::eTRIGGER_DEFAULT;
        return PxFilterFlag::eDEFAULT;
    }
    flags = PxPairFlag::eCONTACT_DEFAULT | PxPairFlag::eDETECT_CCD_CONTACT;
    return PxFilterFlag::eDEFAULT;
}

static PxTransform pose_of(const float* f) {
    return PxTransform(PxVec3(f[0], f[1], f[2]), PxQuat(f[3], f[4], f[5], f[6]));
}

static PxMaterial* material_of(RsfWorld* w, const RsfShape& s) {
    PxMaterial* m = w->physics->createMaterial(s.static_friction, s.dynamic_friction, s.restitution);
    m->setFrictionCombineMode(PxCombineMode::Enum(s.friction_combine));
    m->setRestitutionCombineMode(PxCombineMode::Enum(s.restitution_combine));
    return m;
}

static PxShape* shape_of(RsfWorld* w, const RsfShape& s) {
    PxMaterial* m = material_of(w, s);
    PxShape* shape = nullptr;
    PxMeshScale scale(PxVec3(s.scale[0], s.scale[1], s.scale[2]), PxQuat(PxIdentity));
    switch (s.kind) {
    case 0: shape = w->physics->createShape(PxBoxGeometry(s.a, s.b, s.c), *m, true); break;
    case 1: shape = w->physics->createShape(PxSphereGeometry(s.a), *m, true); break;
    case 2: shape = w->physics->createShape(PxCapsuleGeometry(s.a, s.b), *m, true); break;
    case 3: {
        PxConvexMeshDesc d;
        d.points.count = s.nverts;
        d.points.stride = sizeof(float) * 3;
        d.points.data = s.verts;
        d.flags = PxConvexFlags(PxU16(s.cook_flags)) | PxConvexFlag::eCOMPUTE_CONVEX;
        PxConvexMesh* cm = w->cooking->createConvexMesh(d, w->physics->getPhysicsInsertionCallback());
        if (!cm) return nullptr;
        shape = w->physics->createShape(PxConvexMeshGeometry(cm, scale), *m, true);
        break;
    }
    case 4: {
        PxTriangleMeshDesc d;
        d.points.count = s.nverts;
        d.points.stride = sizeof(float) * 3;
        d.points.data = s.verts;
        d.triangles.count = s.ntris;
        d.triangles.stride = sizeof(uint32_t) * 3;
        d.triangles.data = s.tris;
        PxTriangleMesh* tm = w->cooking->createTriangleMesh(d, w->physics->getPhysicsInsertionCallback());
        if (!tm) return nullptr;
        shape = w->physics->createShape(PxTriangleMeshGeometry(tm, scale), *m, true);
        break;
    }
    default: return nullptr;
    }
    shape->setLocalPose(pose_of(s.pose));
    shape->setContactOffset(s.contact_offset);
    shape->setRestOffset(s.rest_offset);
    return shape;
}

RsfWorld* rsfpx_new(const RsfSceneCfg* c) {
    RsfWorld* w = new RsfWorld();
    w->foundation = PxCreateFoundation(PX_PHYSICS_VERSION, w->alloc, w->err);
    PxTolerancesScale tol;
    w->physics = PxCreatePhysics(PX_PHYSICS_VERSION, *w->foundation, tol);
    PxCookingParams cp(tol);
    w->cooking = PxCreateCooking(PX_PHYSICS_VERSION, *w->foundation, cp);
    w->dispatcher = PxDefaultCpuDispatcherCreate(c->threads);
    PxSceneDesc d(tol);
    d.gravity = PxVec3(c->gravity[0], c->gravity[1], c->gravity[2]);
    d.cpuDispatcher = w->dispatcher;
    d.filterShader = filter_shader;
    d.bounceThresholdVelocity = c->bounce_threshold;
    d.frictionOffsetThreshold = c->friction_offset_threshold;
    // 4.1.2's PxSceneDesc has no frictionCorrelationDistance (fixed 0.025 internally); field kept for 5.x.
    d.wakeCounterResetValue = c->wake_counter_reset;
    d.flags = PxSceneFlags(PxU32(c->scene_flags));
    d.frictionType = PxFrictionType::Enum(c->friction_type);
    d.solverType = PxSolverType::Enum(c->solver_type);
    d.broadPhaseType = PxBroadPhaseType::Enum(c->broadphase);
    d.ccdMaxPasses = c->ccd_max_passes;
    w->scene = w->physics->createScene(d);
    if (!w->scene) { delete w; return nullptr; }
    if (c->broadphase == PxBroadPhaseType::eMBP) {
        PxBroadPhaseRegion r;
        r.bounds = PxBounds3(PxVec3(-1e4f), PxVec3(1e4f));
        r.userData = nullptr;
        w->scene->addBroadPhaseRegion(r);
    }
    return w;
}

void rsfpx_free(RsfWorld* w) {
    if (!w) return;
    w->scene->release();
    w->dispatcher->release();
    w->cooking->release();
    w->physics->release();
    w->foundation->release();
    delete w;
}

int rsfpx_add_static(RsfWorld* w, const float* pose, const RsfShape* shapes, uint32_t n) {
    PxRigidStatic* a = w->physics->createRigidStatic(pose_of(pose));
    for (uint32_t i = 0; i < n; i++) {
        PxShape* s = shape_of(w, shapes[i]);
        if (!s) return -1;
        a->attachShape(*s);
        s->release();
    }
    w->scene->addActor(*a);
    return 0;
}

int rsfpx_add_dynamic(RsfWorld* w, const float* pose, const RsfShape* shapes, uint32_t n, const RsfBody* b) {
    PxRigidDynamic* a = w->physics->createRigidDynamic(pose_of(pose));
    for (uint32_t i = 0; i < n; i++) {
        PxShape* s = shape_of(w, shapes[i]);
        if (!s) return -1;
        a->attachShape(*s);
        s->release();
    }
    a->setMass(b->mass);
    a->setMassSpaceInertiaTensor(PxVec3(b->inertia[0], b->inertia[1], b->inertia[2]));
    a->setCMassLocalPose(pose_of(b->com_pose));
    a->setLinearDamping(b->linear_damping);
    a->setAngularDamping(b->angular_damping);
    a->setSleepThreshold(b->sleep_threshold);
    a->setStabilizationThreshold(b->stabilization_threshold);
    a->setMaxAngularVelocity(b->max_angular_velocity);
    a->setMaxDepenetrationVelocity(b->max_depenetration_velocity);
    a->setSolverIterationCounts(b->pos_iters, b->vel_iters);
    a->setRigidBodyFlags(PxRigidBodyFlags(PxU16(b->body_flags)));
    w->scene->addActor(*a);
    a->setLinearVelocity(PxVec3(b->lin_vel[0], b->lin_vel[1], b->lin_vel[2]));
    a->setAngularVelocity(PxVec3(b->ang_vel[0], b->ang_vel[1], b->ang_vel[2]));
    if (b->wake_counter >= 0.0f) a->setWakeCounter(b->wake_counter);
    w->bodies.push_back(a);
    return int(w->bodies.size() - 1);
}

void rsfpx_step(RsfWorld* w, float dt) {
    w->scene->simulate(dt);
    w->scene->fetchResults(true);
}

void rsfpx_state(RsfWorld* w, uint32_t id, RsfState* out) {
    PxRigidDynamic* a = w->bodies[id];
    PxTransform t = a->getGlobalPose();
    PxVec3 v = a->getLinearVelocity(), av = a->getAngularVelocity();
    out->p[0] = t.p.x; out->p[1] = t.p.y; out->p[2] = t.p.z;
    out->q[0] = t.q.x; out->q[1] = t.q.y; out->q[2] = t.q.z; out->q[3] = t.q.w;
    out->v[0] = v.x; out->v[1] = v.y; out->v[2] = v.z;
    out->w[0] = av.x; out->w[1] = av.y; out->w[2] = av.z;
    out->sleeping = a->isSleeping() ? 1 : 0;
}

}  // extern "C"
