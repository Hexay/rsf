// Flat C API structs over PhysX 4.1.2 for the spike (src/lib.rs mirrors them).
#pragma once
#include "PxPhysicsAPI.h"
#include <unordered_map>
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
    float ccd_threshold;  // PxSceneDesc::ccdThreshold
    uint32_t collides[32];  // Unity's layer collision matrix: bit l1 of collides[l0]
    uint32_t ignored;       // follows collides (filter block): see filter_shader
};

// kind 0 box(a,b,c half extents) 1 sphere(a) 2 capsule(a radius, b half height) 3 convex
// 4 trimesh (cook_flags = Unity MeshColliderCookingOptions) 5 heightfield: a heightScale,
// b rowScale, c columnScale, nverts rows × ntris columns of PxHeightFieldSample packed in tris.
struct RsfShape {
    uint32_t kind;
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
    uint32_t cook_flags;  // convex: PxConvexFlags bits; trimesh: Unity cooking options
    uint32_t layer;       // Unity layer (filter word0)
    uint64_t mesh_key;    // ≠ 0: shapes with the same key share one cooked mesh
    uint32_t ignores;     // ≠ 0: no contact with this ignore group (filter word1)
    uint32_t trigger;     // ≠ 0: a trigger shape (isTrigger)
    uint32_t excludes;    // Collider.excludeLayers (filter word3)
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
    uint32_t compute_mass;  // 1: setMassAndUpdateInertia(mass) over the shapes, ignoring inertia/com_pose
    uint32_t frozen;  // rsfpx_apply_constraints' axes
};

struct RsfMass {
    float mass;
    float inertia[3];
    float com_pose[7];
};

struct RsfState {
    float p[3], q[4], v[3], w[3];
    uint32_t sleeping;
};

// Drops eDEBUG_WARNING: cooking warns once per mesh about the zero weld tolerance Unity uses too.
struct RsfErrors : PxDefaultErrorCallback {
    void reportError(PxErrorCode::Enum code, const char* msg, const char* file, int line) override {
        if (code != PxErrorCode::eDEBUG_WARNING) PxDefaultErrorCallback::reportError(code, msg, file, line);
    }
};

struct RsfWorld {
    PxPhysics* physics = nullptr;  // the process' (process.cpp)
    PxCooking* cooking = nullptr;
    PxDefaultCpuDispatcher* dispatcher = nullptr;
    PxScene* scene = nullptr;
    std::vector<PxRigidDynamic*> bodies;  // removed: nullptr
    std::vector<uint32_t> frozen;  // each body's RsfBody::frozen
    std::vector<uint32_t> ccd;  // each body's CCD flags, off while it is kinematic (ccd.cpp)
    std::vector<PxVec3> before;  // each body's linear velocity as the step began
    // by body: the shapes rsfpx_switch_shapes switches, a reference each, and whether they are on
    std::unordered_map<uint32_t, std::pair<std::vector<PxShape*>, uint32_t>> switched;
    std::vector<PxRigidStatic*> statics;  // removed: nullptr; userData = index + 1
    std::unordered_map<uint64_t, PxBase*> meshes;  // cooked meshes by RsfShape::mesh_key
    std::vector<PxBase*> unkeyed;  // the other cooked meshes and height fields
    void* events = nullptr;  // events.cpp
};

}  // extern "C"

// process.cpp: one enter per user of PhysX, one leave when it is done; null when PhysX can't start.
PxPhysics* rsfpx_process_enter();
void rsfpx_process_leave();

// events.cpp: the scene's one contact callback (touches + the RSF_PX_CONTACTS dump), made with
// the scene and freed after it.
bool rsfpx_contacts_on();
void rsfpx_events_attach(RsfWorld* w);
void rsfpx_events_detach(RsfWorld* w);

void rsfpx_apply_constraints(PxRigidDynamic* a, uint32_t axes);  // constraints.cpp
void rsfpx_apply_step_constraints(RsfWorld* w);

// ccd.cpp: `flags`' mode on the body's shapes (filter word2); whether a pair of such shapes asks for CCD contacts.
static const PxU32 RSFPX_CCD = PxU32(PxRigidBodyFlag::eENABLE_CCD) | PxU32(PxRigidBodyFlag::eENABLE_SPECULATIVE_CCD);
extern "C" void rsfpx_set_ccd_mode(PxRigidDynamic* a, uint32_t flags);
extern "C" bool rsfpx_swept(PxFilterObjectAttributes a0, uint32_t mode0, PxFilterObjectAttributes a1, uint32_t mode1);

// shim.cpp: PxCookingParams for Unity's MeshColliderCookingOptions bits.
extern "C" physx::PxCookingParams rsfpx_cooking_params(uint32_t unity);
