// A PxVehicleNoDrive and its raycasts (vehicle.cpp), shared with constraint_ids.cpp.
#pragma once
#include "shim.h"
#include <vector>
#include "vehicle/PxVehicleSDK.h"
#include "vehicle/PxVehicleNoDrive.h"
#include "vehicle/PxVehicleUpdate.h"
#include "vehicle/PxVehicleTireFriction.h"

// WheelFrictionCurve
struct RsfFriction {
    float extremum_slip, extremum_value, asymptote_slip, asymptote_value, stiffness;
};

struct RsfTire {
    RsfFriction forward, sideways;
};

// PxVehicleComputeTireForce over an RsfTire (tire.cpp).
void rsf_tire_force(const void* data, PxF32, PxF32 long_slip, PxF32 lat_slip, PxF32, PxF32, PxF32 radius, PxF32, PxF32, PxF32,
                    PxF32 load, PxF32, PxF32, PxF32& wheel_torque, PxF32& long_force, PxF32& lat_force, PxF32& align_moment);

struct RsfVehicle {
    PxVehicleNoDrive* veh = nullptr;
    std::vector<RsfTire> tires;
    PxBatchQuery* bq = nullptr;
    PxVehicleDrivableSurfaceToTireFrictionPairs* pairs = nullptr;
    PxMaterial* material = nullptr;
    std::vector<PxRaycastQueryResult> results;
    std::vector<PxRaycastHit> hits;
    std::vector<PxWheelQueryResult> wheels;
    uint32_t n = 0;
    // The scene's own ID of each block's constraint while it holds a given one (rsfpx_vehicle_set_constraint_ids).
    std::vector<uint32_t> own_ids;
};

// Gives the constraints back the scene's own IDs, so that freeing them leaves its pool whole.
void restore_constraint_ids(RsfVehicle* v);

// Takes the constraints out of the body's scene, or puts them back under the scene's own IDs.
void constraints_in_scene(RsfVehicle* v, bool in);
