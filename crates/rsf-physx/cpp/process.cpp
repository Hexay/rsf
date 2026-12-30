// PhysX's process-wide objects: PxCreateFoundation refuses a second call and PxPhysics is one instance, so every live
// RsfWorld shares them; the last one frees them. A world's scene, cooker, actors and meshes are its own.
#include "shim.h"
#include <mutex>

namespace {

struct Process {
    PxDefaultAllocator alloc;
    RsfErrors err;
    PxFoundation* foundation;
    PxPhysics* physics;
};

std::mutex g_lock;
Process* g_process = nullptr;
uint32_t g_users = 0;

}  // namespace

PxPhysics* rsfpx_process_enter() {
    std::lock_guard<std::mutex> hold(g_lock);
    if (!g_process) {
        Process* p = new Process();
        p->foundation = PxCreateFoundation(PX_PHYSICS_VERSION, p->alloc, p->err);
        if (!p->foundation) {
            delete p;
            return nullptr;
        }
        p->physics = PxCreatePhysics(PX_PHYSICS_VERSION, *p->foundation, PxTolerancesScale());
        // it resets the vehicle SDK's globals, so once and before any world has a vehicle
        PxInitVehicleSDK(*p->physics);
        PxVehicleSetBasisVectors(PxVec3(0, 1, 0), PxVec3(0, 0, 1));
        g_process = p;
    }
    g_users++;
    return g_process->physics;
}

void rsfpx_process_leave() {
    std::lock_guard<std::mutex> hold(g_lock);
    if (--g_users) return;
    PxCloseVehicleSDK();
    g_process->physics->release();
    g_process->foundation->release();
    delete g_process;
    g_process = nullptr;
}
