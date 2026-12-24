// A PxVehicleNoDrive and its raycasts (vehicle.cpp), shared with constraint_ids.cpp.
#pragma once
#include "shim.h"
#include <vector>
#include "vehicle/PxVehicleSDK.h"
#include "vehicle/PxVehicleNoDrive.h"
#include "vehicle/PxVehicleUpdate.h"
#include "vehicle/PxVehicleTireFriction.h"

struct RsfVehicle {
    PxVehicleNoDrive* veh = nullptr;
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
