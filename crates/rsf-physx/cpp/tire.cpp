// Unity's PxVehicleComputeTireForce for a WheelCollider (UnityPlayer.so 0x15bd1e0; research/vehicles/wheelcollider.md § Tyres).
#include "vehicle.h"

// WheelFrictionCurve's value at `slip` ≥ 0, without its stiffness: two smoothsteps, then flat.
static PxF32 curve(const RsfFriction& c, PxF32 slip) {
    if (c.extremum_slip > slip) {
        const PxF32 t = slip / c.extremum_slip;
        const PxF32 t2 = t * t;
        return ((t2 - t * t2) + t) * c.extremum_value;
    }
    if (c.asymptote_slip > slip) {
        const PxF32 t = (slip - c.extremum_slip) / (c.asymptote_slip - c.extremum_slip);
        const PxF32 rise = c.asymptote_value - c.extremum_value;
        const PxF32 t2 = t * t;
        return (t2 * (rise * 3.0f) - (t * t2) * (rise * 2.0f)) + c.extremum_value;
    }
    return c.asymptote_value;
}

void rsf_tire_force(const void* data, PxF32, PxF32 long_slip, PxF32 lat_slip, PxF32, PxF32, PxF32 radius, PxF32, PxF32, PxF32,
                    PxF32 load, PxF32, PxF32, PxF32& wheel_torque, PxF32& long_force, PxF32& lat_force, PxF32& align_moment) {
    const RsfTire& t = *static_cast<const RsfTire*>(data);
    PxF32 along = curve(t.forward, PxAbs(long_slip));
    PxF32 side = curve(t.sideways, PxAbs(lat_slip));
    if (!(0.0f <= long_slip)) along = -along;
    if (0.0f <= lat_slip) side = -side;
    const PxF32 x = along / t.forward.extremum_value, y = side / t.sideways.extremum_value;
    along *= load;
    side *= load;
    // Gotcha: 0 / 0 on a zero curve is NaN, which must not scale
    const PxF32 sum = y * y + x * x;
    if (sum > 1.0f) {
        const PxF32 inv = 1.0f / PxSqrt(sum);
        along *= inv;
        side *= inv;
    }
    long_force = along * t.forward.stiffness;
    lat_force = side * t.sideways.stiffness;
    wheel_torque = -long_force * radius;
    align_moment = 0.0f;
}

extern "C" {

// Wheel `i`'s friction curves (WheelCollider.forwardFriction / sidewaysFriction); a new vehicle's are zero.
void rsfpx_vehicle_tire(RsfVehicle* v, uint32_t i, const RsfTire* tire) { v->tires[i] = *tire; }

// WheelCollider.ConfigureVehicleSubsteps
void rsfpx_vehicle_substeps(RsfVehicle* v, float threshold, uint32_t below, uint32_t above) {
    v->veh->mWheelsSimData.setSubStepCount(threshold, below, above);
}

// `out`: wheel torque, forward, sideways force, aligning moment.
void rsfpx_tire_force(const RsfTire* t, float long_slip, float lat_slip, float radius, float load, float* out) {
    rsf_tire_force(t, 1, long_slip, lat_slip, 0, 0, radius, 0, 0, 0, load, 0, 0, out[0], out[1], out[2], out[3]);
}

}  // extern "C"
