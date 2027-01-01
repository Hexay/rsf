// Flat C API over PhysX 4.1.2 for the spike; structs in shim.h (src/lib.rs mirrors them).
#include "shim.h"

extern "C" {

static PxFilterFlags filter_shader(PxFilterObjectAttributes a0, PxFilterData f0, PxFilterObjectAttributes a1,
                                   PxFilterData f1, PxPairFlags& flags, const void* block, PxU32) {
    // Unity checks the layers before the trigger flag: an ignored trigger pair is suppressed too.
    // collides[32] = what an ignored layer pair returns: 0 a counted pair without contacts,
    // 1 eSUPPRESS (Unity's: research/physx-spike.md § Sleep rule), 2 eKILL.
    // word0 >> 5: an ignore group (Physics.IgnoreCollision among one ServerGib.CreateGibs' pieces).
    const PxU32* collides = static_cast<const PxU32*>(block);
    // word1: one shape's ignore of another's group (a wreck fireball vs that heli's gibs).
    const bool grouped = (f0.word0 >> 5) != 0 && (f0.word0 >> 5) == (f1.word0 >> 5);
    const bool ignored = (f0.word1 != 0 && f0.word1 == (f1.word0 >> 5)) || (f1.word1 != 0 && f1.word1 == (f0.word0 >> 5));
    const bool excluded = (f0.word3 & (1u << (f1.word0 & 31))) || (f1.word3 & (1u << (f0.word0 & 31)));
    if (grouped || ignored || excluded || !(collides[f0.word0 & 31] & (1u << (f1.word0 & 31)))) {
        flags = PxPairFlags();
        const PxU32 mode = collides[32];
        return mode == 1 ? PxFilterFlags(PxFilterFlag::eSUPPRESS) : mode == 2 ? PxFilterFlags(PxFilterFlag::eKILL) : PxFilterFlags(PxFilterFlag::eDEFAULT);
    }
    if (PxFilterObjectIsTrigger(a0) || PxFilterObjectIsTrigger(a1)) {
        flags = PxPairFlag::eTRIGGER_DEFAULT;
        return PxFilterFlag::eDEFAULT;
    }
    flags = PxPairFlag::eCONTACT_DEFAULT;
    if (rsfpx_swept(a0, f0.word2, a1, f1.word2)) flags |= PxPairFlag::eDETECT_CCD_CONTACT;
    if (PxGetFilterObjectType(a0) == PxFilterObjectType::eRIGID_DYNAMIC && PxGetFilterObjectType(a1) == PxFilterObjectType::eRIGID_DYNAMIC)
        flags |= PxPairFlag::eNOTIFY_TOUCH_FOUND;
    // word2 bit 0: a body whose collisions a script hears (`reports.cpp`); report flags leave the solver alone
    if ((f0.word2 | f1.word2) & 1)
        flags |= PxPairFlag::eNOTIFY_TOUCH_FOUND | PxPairFlag::eNOTIFY_CONTACT_POINTS | PxPairFlag::ePRE_SOLVER_VELOCITY;
    if (rsfpx_contacts_on())
        flags |= PxPairFlag::eNOTIFY_TOUCH_FOUND | PxPairFlag::eNOTIFY_TOUCH_PERSISTS | PxPairFlag::eNOTIFY_TOUCH_LOST |
                 PxPairFlag::eNOTIFY_CONTACT_POINTS;
    return PxFilterFlag::eDEFAULT;
}

static PxTransform pose_of(const float* f) {
    return PxTransform(PxVec3(f[0], f[1], f[2]), PxQuat(f[3], f[4], f[5], f[6]));
}

// One PxMaterial per distinct value set: PhysX indexes materials with 16 bits.
static PxMaterial* material_of(RsfWorld* w, const RsfShape& s) {
    PxMaterial* found[1];
    for (PxU32 i = 0, n = w->physics->getNbMaterials(); i < n; i++) {
        w->physics->getMaterials(found, 1, i);
        PxMaterial* m = found[0];
        if (m->getStaticFriction() == s.static_friction && m->getDynamicFriction() == s.dynamic_friction &&
            m->getRestitution() == s.restitution && m->getFrictionCombineMode() == PxCombineMode::Enum(s.friction_combine) &&
            m->getRestitutionCombineMode() == PxCombineMode::Enum(s.restitution_combine))
            return m;
    }
    PxMaterial* m = w->physics->createMaterial(s.static_friction, s.dynamic_friction, s.restitution);
    m->setFrictionCombineMode(PxCombineMode::Enum(s.friction_combine));
    m->setRestitutionCombineMode(PxCombineMode::Enum(s.restitution_combine));
    return m;
}

// Unity MeshColliderCookingOptions: 2 CookForFasterSimulation, 4 EnableMeshCleaning,
// 8 WeldColocatedVertices, 16 UseFastMidphase. Bit 31 (ours) = BV33 even with UseFastMidphase.
PxCookingParams rsfpx_cooking_params(uint32_t unity) {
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
        if (s.mesh_key && w->meshes.count(s.mesh_key)) {
            shape = w->physics->createShape(PxConvexMeshGeometry(static_cast<PxConvexMesh*>(w->meshes[s.mesh_key]), scale), *m, true);
            break;
        }
        PxConvexMeshDesc d;
        d.points.count = s.nverts;
        d.points.stride = sizeof(float) * 3;
        d.points.data = s.verts;
        // cook_flags are Unity's MeshColliderCookingOptions, not PxConvexFlags: vanilla's hulls cook with none (convex-cook)
        d.flags = PxConvexFlag::eCOMPUTE_CONVEX;
        // PhysX 4.1.2 writes the result unchecked on a zero-area hull: a null pointer segfaults.
        PxConvexMeshCookingResult::Enum result;
        PxConvexMesh* cm = w->cooking->createConvexMesh(d, w->physics->getPhysicsInsertionCallback(), &result);
        if (!cm) return nullptr;
        if (s.mesh_key) w->meshes[s.mesh_key] = cm;
        else w->unkeyed.push_back(cm);
        shape = w->physics->createShape(PxConvexMeshGeometry(cm, scale), *m, true);
        break;
    }
    case 4: {
        if (s.mesh_key && w->meshes.count(s.mesh_key)) {
            shape = w->physics->createShape(PxTriangleMeshGeometry(static_cast<PxTriangleMesh*>(w->meshes[s.mesh_key]), scale), *m, true);
            break;
        }
        PxTriangleMeshDesc d;
        d.points.count = s.nverts;
        d.points.stride = sizeof(float) * 3;
        d.points.data = s.verts;
        d.triangles.count = s.ntris;
        d.triangles.stride = sizeof(uint32_t) * 3;
        d.triangles.data = s.tris;
        w->cooking->setParams(rsfpx_cooking_params(s.cook_flags));
        PxTriangleMesh* tm = w->cooking->createTriangleMesh(d, w->physics->getPhysicsInsertionCallback());
        if (!tm) return nullptr;
        if (s.mesh_key) w->meshes[s.mesh_key] = tm;
        else w->unkeyed.push_back(tm);
        shape = w->physics->createShape(PxTriangleMeshGeometry(tm, scale), *m, true);
        break;
    }
    case 5: {
        PxHeightFieldDesc d;
        d.nbRows = s.nverts;
        d.nbColumns = s.ntris;
        d.samples.stride = sizeof(PxHeightFieldSample);
        // As Unity: a flat field (same tess bits), then the heights through modifySamples without
        // shrinking, so the bounds keep height 0 (docs/physics/PHYSICS.md § Native oracle).
        std::vector<uint32_t> flat(size_t(s.nverts) * s.ntris);
        for (size_t i = 0; i < flat.size(); i++) flat[i] = ((const uint32_t*)s.tris)[i] & 0xffff0000u;
        d.samples.data = flat.data();
        PxHeightField* hf = w->cooking->createHeightField(d, w->physics->getPhysicsInsertionCallback());
        if (!hf) return nullptr;
        w->unkeyed.push_back(hf);
        d.samples.data = s.tris;
        hf->modifySamples(0, 0, d, false);
        shape = w->physics->createShape(PxHeightFieldGeometry(hf, PxMeshGeometryFlags(), s.a, s.b, s.c), *m, true);
        break;
    }
    default: return nullptr;
    }
    shape->setLocalPose(pose_of(s.pose));
    shape->setContactOffset(s.contact_offset);
    shape->setRestOffset(s.rest_offset);
    shape->setSimulationFilterData(PxFilterData(s.layer, s.ignores, 0, s.excludes));
    shape->setQueryFilterData(PxFilterData(s.layer, 0, s.trigger, 0));
    if (s.trigger) {
        shape->setFlag(PxShapeFlag::eSIMULATION_SHAPE, false);
        shape->setFlag(PxShapeFlag::eTRIGGER_SHAPE, true);
    }
    return shape;
}

RsfWorld* rsfpx_new(const RsfSceneCfg* c) {
    RsfWorld* w = new RsfWorld();
    w->physics = rsfpx_process_enter();
    if (!w->physics) {
        delete w;
        return nullptr;
    }
    PxTolerancesScale tol;
    PxCookingParams cp(tol);
    w->cooking = PxCreateCooking(PX_PHYSICS_VERSION, w->physics->getFoundation(), cp);
    w->dispatcher = PxDefaultCpuDispatcherCreate(c->threads);
    PxSceneDesc d(tol);
    d.gravity = PxVec3(c->gravity[0], c->gravity[1], c->gravity[2]);
    d.cpuDispatcher = w->dispatcher;
    d.filterShader = filter_shader;
    d.filterShaderData = c->collides;
    d.filterShaderDataSize = sizeof(c->collides) + sizeof(c->ignored);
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
    if (!w->scene) {
        w->dispatcher->release();
        w->cooking->release();
        delete w;
        rsfpx_process_leave();
        return nullptr;
    }
    rsfpx_events_attach(w);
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
    rsfpx_events_detach(w);
    w->dispatcher->release();
    w->cooking->release();
    // PxPhysics outlives this world when another is live
    for (auto& g : w->switched) for (PxShape* s : g.second.first) s->release();
    for (PxRigidDynamic* a : w->bodies) if (a) a->release();
    for (PxRigidStatic* a : w->statics) if (a) a->release();
    for (auto& m : w->meshes) m.second->release();
    for (PxBase* m : w->unkeyed) m->release();
    delete w;
    rsfpx_process_leave();
}

int rsfpx_add_static(RsfWorld* w, const float* pose, const RsfShape* shapes, uint32_t n) {
    PxRigidStatic* a = w->physics->createRigidStatic(pose_of(pose));
    for (uint32_t i = 0; i < n; i++) {
        PxShape* s = shape_of(w, shapes[i]);
        if (!s) {
            a->release();
            return -1;
        }
        a->attachShape(*s);
        s->release();
    }
    w->statics.push_back(a);
    a->userData = reinterpret_cast<void*>(size_t(w->statics.size()));
    w->scene->addActor(*a);
    return int(w->statics.size() - 1);
}

void rsfpx_remove_static(RsfWorld* w, uint32_t id) {
    if (id >= w->statics.size() || !w->statics[id]) return;
    w->statics[id]->release();
    w->statics[id] = nullptr;
}

static void drop_switched(RsfWorld* w, uint32_t id) {
    auto it = w->switched.find(id);
    if (it == w->switched.end()) return;
    for (PxShape* s : it->second.first) s->release();
    w->switched.erase(it);
}

void rsfpx_remove_dynamic(RsfWorld* w, uint32_t id) {
    if (id >= w->bodies.size() || !w->bodies[id]) return;
    drop_switched(w, id);
    w->bodies[id]->release();
    w->bodies[id] = nullptr;
}

// port: Rigidbody mass sync (UnityPlayer 0x15c2aa0) — with a non-trigger, non-heightfield shape,
// setMassAndUpdateInertia(getMass()); without one Unity's defaults (identity mass frame: no pose change).
// Each is a setCMassLocalPose round trip that never renormalises the pose (research/thrown-handover.md); the
// constraints, if any, are applied again after each.
static void unity_mass_update(PxRigidDynamic* a, const PxVec3* com, uint32_t frozen) {
    PxShape* s[64];
    bool solid = false;
    for (PxU32 at = 0, n = a->getNbShapes(); at < n && !solid; at += 64) {
        const PxU32 got = a->getShapes(s, 64, at);
        for (PxU32 i = 0; i < got && !solid; i++)
            solid = !(s[i]->getFlags() & PxShapeFlag::eTRIGGER_SHAPE) && s[i]->getGeometryType() != PxGeometryType::eHEIGHTFIELD;
    }
    if (solid) PxRigidBodyExt::setMassAndUpdateInertia(*a, a->getMass(), com);
    rsfpx_apply_constraints(a, frozen);
}

// port: Unity's transform sync of a moved collider on a Rigidbody (BoxCollider 0xd650a0 → setLocalPose, then the
// mass update 0x15c2aa0 about the explicit centre of mass `com`, if any): body `id`'s shape `index` to `pose`.
void rsfpx_move_shape(RsfWorld* w, uint32_t id, uint32_t index, const float* pose, const float* com) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    PxShape* s = nullptr;
    if (!a || a->getShapes(&s, 1, index) != 1) return;
    s->setLocalPose(pose_of(pose));
    const PxVec3 c = com ? PxVec3(com[0], com[1], com[2]) : PxVec3(0.0f);
    unity_mass_update(a, com ? &c : nullptr, w->frozen[id]);
}

// port: Rigidbody.mass = m (0xda8d00): clamped, setMass, then the mass update, an unchanged mass too (about the
// explicit centre of mass `com`, if any).
void rsfpx_unity_set_mass(RsfWorld* w, uint32_t id, float mass, const float* com) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (!a) return;
    a->setMass(mass < 1e-7f ? 1e-7f : (mass > 1e9f ? 1e9f : mass));
    const PxVec3 c = com ? PxVec3(com[0], com[1], com[2]) : PxVec3(0.0f);
    unity_mass_update(a, com ? &c : nullptr, w->frozen[id]);
}

// port: Unity's OnDisable of a collider on a Rigidbody: body `id` loses shape `index`, then one mass update.
void rsfpx_detach_shape(RsfWorld* w, uint32_t id, uint32_t index) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    PxShape* s = nullptr;
    if (!a || a->getShapes(&s, 1, index) != 1) return;
    a->detachShape(*s);
    unity_mass_update(a, nullptr, w->frozen[id]);
}

// port: GameObject.SetActive over colliders on a Rigidbody: body `id`'s group leaves (`on` 0) or joins last, one mass
// update each about `com`, none with `own_mass`. `index` names the group at the body's first call only: later the
// shapes have moved.
void rsfpx_switch_shapes(RsfWorld* w, uint32_t id, const uint32_t* index, uint32_t n, uint32_t on, uint32_t own_mass,
                         const float* com) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (!a) return;
    auto it = w->switched.find(id);
    if (it == w->switched.end()) {
        std::vector<PxShape*> group;
        for (uint32_t i = 0; i < n; i++) {
            PxShape* s = nullptr;
            if (a->getShapes(&s, 1, index[i]) != 1) continue;
            s->acquireReference();
            group.push_back(s);
        }
        it = w->switched.emplace(id, std::make_pair(group, 1u)).first;
    }
    if (it->second.second == on) return;
    it->second.second = on;
    const PxVec3 c = com ? PxVec3(com[0], com[1], com[2]) : PxVec3(0.0f);
    for (PxShape* s : it->second.first) {
        if (on) a->attachShape(*s);
        else a->detachShape(*s);
        if (!own_mass) unity_mass_update(a, com ? &c : nullptr, w->frozen[id]);
    }
}

uint32_t rsfpx_shape_count(RsfWorld* w, uint32_t id) {
    return id < w->bodies.size() && w->bodies[id] ? w->bodies[id]->getNbShapes() : 0;
}

int rsfpx_add_dynamic(RsfWorld* w, const float* pose, const RsfShape* shapes, uint32_t n, const RsfBody* b,
                      const uint8_t* sync, uint32_t n_sync) {
    PxRigidDynamic* a = w->physics->createRigidDynamic(pose_of(pose));
    // A kinematic actor (a Unity collider under an isKinematic Rigidbody): flag first, since
    // PhysX refuses a triangle mesh on a non-kinematic dynamic; no mass frame or velocities.
    if (b->body_flags & PxRigidBodyFlag::eKINEMATIC) {
        a->setRigidBodyFlags(PxRigidBodyFlags(PxU16(b->body_flags)));
        for (uint32_t i = 0; i < n; i++) {
            PxShape* s = shape_of(w, shapes[i]);
            if (!s) {
                a->release();
                return -1;
            }
            a->attachShape(*s);
            s->release();
        }
        w->scene->addActor(*a);
        w->bodies.push_back(a);
        w->frozen.push_back(0);
        w->ccd.push_back(0);
        return int(w->bodies.size() - 1);
    }
    uint32_t next = 0;
    auto attach_next = [&]() {
        PxShape* s = next < n ? shape_of(w, shapes[next]) : nullptr;
        if (!s) return false;
        next++;
        a->attachShape(*s);
        s->release();
        return true;
    };
    // sync: Unity's mass updates as the colliders join (see World::add_dynamic_synced); the rest attach after.
    // The Rigidbody's own first update has no shape yet: constraints only.
    if (b->compute_mass && n_sync) {
        a->setMass(b->mass);
        rsfpx_apply_constraints(a, b->frozen);
    }
    for (uint32_t i = 0; i < n_sync && b->compute_mass; i++) {
        if (sync[i] && next < n && !attach_next()) {
            a->release();
            return -1;
        }
        unity_mass_update(a, nullptr, b->frozen);
    }
    while (next < n) {
        if (!attach_next()) {
            a->release();
            return -1;
        }
    }
    if (b->compute_mass) {
        if (!n_sync) PxRigidBodyExt::setMassAndUpdateInertia(*a, b->mass);
        // 2: then Rigidbody.centerOfMass = com_pose.p; Unity retakes its automatic tensor about it
        if (b->compute_mass == 2) {
            const PxVec3 com(b->com_pose[0], b->com_pose[1], b->com_pose[2]);
            PxRigidBodyExt::setMassAndUpdateInertia(*a, b->mass, &com);
        }
        if (!n_sync || b->compute_mass == 2) rsfpx_apply_constraints(a, b->frozen);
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
    rsfpx_set_ccd_mode(a, b->body_flags);
    w->scene->addActor(*a);
    a->setLinearVelocity(PxVec3(b->lin_vel[0], b->lin_vel[1], b->lin_vel[2]));
    a->setAngularVelocity(PxVec3(b->ang_vel[0], b->ang_vel[1], b->ang_vel[2]));
    if (b->wake_counter >= 0.0f) a->setWakeCounter(b->wake_counter);
    w->bodies.push_back(a);
    w->frozen.push_back(b->frozen);
    w->ccd.push_back(b->body_flags & RSFPX_CCD);
    return int(w->bodies.size() - 1);
}

void rsfpx_step(RsfWorld* w, float dt) {
    w->before.assign(w->bodies.size(), PxVec3(0.0f));
    for (size_t i = 0; i < w->bodies.size(); i++)
        if (w->bodies[i]) w->before[i] = w->bodies[i]->getLinearVelocity();
    w->scene->simulate(dt);
    w->scene->fetchResults(true);
    rsfpx_apply_step_constraints(w);
}

void rsfpx_state(RsfWorld* w, uint32_t id, RsfState* out) {
    PxRigidDynamic* a = id < w->bodies.size() ? w->bodies[id] : nullptr;
    if (!a) {
        *out = RsfState();
        return;
    }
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
