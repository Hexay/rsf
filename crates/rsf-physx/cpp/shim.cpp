// Flat C API over PhysX 4.1.2 for the spike; structs in shim.h (src/lib.rs mirrors them).
#include "shim.h"

extern "C" {

static PxFilterFlags filter_shader(PxFilterObjectAttributes a0, PxFilterData f0, PxFilterObjectAttributes a1,
                                   PxFilterData f1, PxPairFlags& flags, const void* block, PxU32) {
    if (PxFilterObjectIsTrigger(a0) || PxFilterObjectIsTrigger(a1)) {
        flags = PxPairFlag::eTRIGGER_DEFAULT;
        return PxFilterFlag::eDEFAULT;
    }
    // Layers that ignore each other keep the pair, without contacts: the pair still counts
    // towards a body's sleep threshold (research/physx-spike.md § Sleep and broadphase pairs).
    const PxU32* collides = static_cast<const PxU32*>(block);
    if (!(collides[f0.word0 & 31] & (1u << (f1.word0 & 31)))) {
        flags = PxPairFlags();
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

// Unity MeshColliderCookingOptions: 2 CookForFasterSimulation, 4 EnableMeshCleaning,
// 8 WeldColocatedVertices, 16 UseFastMidphase. Bit 31 (ours) = BV33 even with UseFastMidphase.
static PxCookingParams cooking_params(uint32_t unity) {
    PxCookingParams p{PxTolerancesScale()};
    bool bv4 = (unity & 16) && !(unity & 0x80000000u);
    p.midphaseDesc.setToDefault(bv4 ? PxMeshMidPhase::eBVH34 : PxMeshMidPhase::eBVH33);
    if (!bv4)
        p.midphaseDesc.mBVH33Desc.meshCookingHint = (unity & 2) ? PxMeshCookingHint::eSIM_PERFORMANCE : PxMeshCookingHint::eCOOKING_PERFORMANCE;
    PxMeshPreprocessingFlags f;
    if (!(unity & 4)) f |= PxMeshPreprocessingFlag::eDISABLE_CLEAN_MESH;
    if (unity & 8) f |= PxMeshPreprocessingFlag::eWELD_VERTICES;
    p.meshPreprocessParams = f;
    return p;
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
        w->cooking->setParams(cooking_params(s.cook_flags));
        PxTriangleMesh* tm = w->cooking->createTriangleMesh(d, w->physics->getPhysicsInsertionCallback());
        if (!tm) return nullptr;
        shape = w->physics->createShape(PxTriangleMeshGeometry(tm, scale), *m, true);
        break;
    }
    case 5: {
        PxHeightFieldDesc d;
        d.nbRows = s.nverts;
        d.nbColumns = s.ntris;
        d.samples.data = s.tris;
        d.samples.stride = sizeof(PxHeightFieldSample);
        PxHeightField* hf = w->cooking->createHeightField(d, w->physics->getPhysicsInsertionCallback());
        if (!hf) return nullptr;
        shape = w->physics->createShape(PxHeightFieldGeometry(hf, PxMeshGeometryFlags(), s.a, s.b, s.c), *m, true);
        break;
    }
    default: return nullptr;
    }
    shape->setLocalPose(pose_of(s.pose));
    shape->setContactOffset(s.contact_offset);
    shape->setRestOffset(s.rest_offset);
    shape->setSimulationFilterData(PxFilterData(s.layer, 0, 0, 0));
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
    d.filterShaderData = c->collides;
    d.filterShaderDataSize = sizeof(c->collides);
    d.bounceThresholdVelocity = c->bounce_threshold;
    d.frictionOffsetThreshold = c->friction_offset_threshold;
    // 4.1.2's PxSceneDesc has no frictionCorrelationDistance (fixed 0.025 internally); field kept for 5.x.
    d.wakeCounterResetValue = c->wake_counter_reset;
    d.flags = PxSceneFlags(PxU32(c->scene_flags));
    d.frictionType = PxFrictionType::Enum(c->friction_type);
    d.solverType = PxSolverType::Enum(c->solver_type);
    d.broadPhaseType = PxBroadPhaseType::Enum(c->broadphase);
    d.ccdMaxPasses = c->ccd_max_passes;
    d.ccdThreshold = c->ccd_threshold;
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
    // A kinematic actor (a Unity collider under an isKinematic Rigidbody): flag first, since
    // PhysX refuses a triangle mesh on a non-kinematic dynamic; no mass frame or velocities.
    if (b->body_flags & PxRigidBodyFlag::eKINEMATIC) {
        a->setRigidBodyFlags(PxRigidBodyFlags(PxU16(b->body_flags)));
        for (uint32_t i = 0; i < n; i++) {
            PxShape* s = shape_of(w, shapes[i]);
            if (!s) return -1;
            a->attachShape(*s);
            s->release();
        }
        w->scene->addActor(*a);
        w->bodies.push_back(a);
        return int(w->bodies.size() - 1);
    }
    for (uint32_t i = 0; i < n; i++) {
        PxShape* s = shape_of(w, shapes[i]);
        if (!s) return -1;
        a->attachShape(*s);
        s->release();
    }
    if (b->compute_mass) {
        PxRigidBodyExt::setMassAndUpdateInertia(*a, b->mass);
    } else {
        a->setMass(b->mass);
        a->setMassSpaceInertiaTensor(PxVec3(b->inertia[0], b->inertia[1], b->inertia[2]));
        a->setCMassLocalPose(pose_of(b->com_pose));
    }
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

void rsfpx_mass(RsfWorld* w, uint32_t id, RsfMass* out) {
    PxRigidDynamic* a = w->bodies[id];
    PxVec3 i = a->getMassSpaceInertiaTensor();
    PxTransform c = a->getCMassLocalPose();
    out->mass = a->getMass();
    out->inertia[0] = i.x; out->inertia[1] = i.y; out->inertia[2] = i.z;
    out->com_pose[0] = c.p.x; out->com_pose[1] = c.p.y; out->com_pose[2] = c.p.z;
    out->com_pose[3] = c.q.x; out->com_pose[4] = c.q.y; out->com_pose[5] = c.q.z; out->com_pose[6] = c.q.w;
}

}  // extern "C"
