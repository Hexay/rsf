// Tyre line of physx_oracle.c (#included there; f() and b() come from it).
//
// "tf {extremumSlip extremumValue asymptoteSlip asymptoteValue stiffness}*2 longSlip latSlip radius load": Unity's
// PxVehicleComputeTireForce (0x15bd1e0) on a WheelCollider's forward and sideways curves.
// Answer: wheelTorque longForce latForce alignMoment. rsf-physx's cpp/tire.cpp mirrors it.
typedef void (*tire_t)(const void*, float, float, float, float, float, float, float, float, float, float, float, float,
                       float*, float*, float*, float*);

static void tf_line(char** tok, char* base) {
    float v[14], o[4];
    for (int i = 0; i < 14; i++) v[i] = f(tok[1 + i]);
    ((tire_t)(base + 0x15bd1e0))(v, 1.0f, v[10], v[11], 0.0f, 0.0f, v[12], 1.0f / v[12], v[13], 1.0f, v[13], 9.81f,
                                 1.0f / 9.81f, &o[0], &o[1], &o[2], &o[3]);
    printf("%08x %08x %08x %08x\n", b(o[0]), b(o[1]), b(o[2]), b(o[3]));
}
