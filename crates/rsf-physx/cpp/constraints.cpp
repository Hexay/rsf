// port: Unity's Rigidbody constraints (UnityPlayer 0xda7080, build 26139947), run after every mass update (0x15c2aa0)
// of a body with constraints and after every step. Written in its SSE operations: the add order and the reciprocal decide the last bits.
#include "shim.h"
#include <emmintrin.h>

using namespace physx;

#define SHUF(v, i) _mm_shuffle_ps(v, v, i)

static __m128 vec(const PxVec3& v) { return _mm_setr_ps(v.x, v.y, v.z, 0.0f); }
static __m128 vec(const PxQuat& q) { return _mm_setr_ps(q.x, q.y, q.z, q.w); }
static PxVec3 vec3(__m128 v) {
    alignas(16) float f[4];
    _mm_store_ps(f, v);
    return PxVec3(f[0], f[1], f[2]);
}
static PxQuat quat(__m128 v) {
    alignas(16) float f[4];
    _mm_store_ps(f, v);
    return PxQuat(f[0], f[1], f[2], f[3]);
}

static __m128 conjugate(__m128 q) { return _mm_xor_ps(q, _mm_setr_ps(-0.0f, -0.0f, -0.0f, 0.0f)); }

// v + 2w(q × v) + 2q × (q × v)
static __m128 rotate_cross(__m128 q, __m128 v) {
    const __m128 v2 = _mm_add_ps(v, v), qs = SHUF(q, 0xc9);
    const __m128 d = _mm_sub_ps(_mm_mul_ps(q, SHUF(v2, 0xc9)), _mm_mul_ps(v2, qs)), ds = SHUF(d, 0xc9);
    const __m128 r = _mm_add_ps(_mm_mul_ps(SHUF(q, 0xff), ds), v);
    const __m128 e = _mm_sub_ps(_mm_mul_ps(SHUF(d, 0xd2), q), _mm_mul_ps(qs, ds));
    return _mm_add_ps(SHUF(e, 0xc9), r);
}

// (v.x·Mx + v) + (v.y·My + v.z·Mz), M = R(q) − 1
static __m128 rotate_matrix(__m128 q, __m128 v) {
    const __m128 a = _mm_setr_ps(-2, 2, -2, 0), b = _mm_setr_ps(2, -2, -2, 0), c = _mm_setr_ps(-2, -2, 2, 0);
    const __m128 x = SHUF(q, 0x00), y = SHUF(q, 0x55), z = SHUF(q, 0xaa);
    const __m128 i = SHUF(q, 0xf1), j = SHUF(q, 0x4e), k = SHUF(q, 0xdb);
    const __m128 mx = _mm_sub_ps(_mm_mul_ps(_mm_mul_ps(y, a), i), _mm_mul_ps(_mm_mul_ps(z, b), j));
    const __m128 my = _mm_sub_ps(_mm_mul_ps(_mm_mul_ps(z, c), k), _mm_mul_ps(_mm_mul_ps(x, a), i));
    const __m128 mz = _mm_sub_ps(_mm_mul_ps(_mm_mul_ps(x, b), j), _mm_mul_ps(_mm_mul_ps(y, c), k));
    return _mm_add_ps(_mm_add_ps(_mm_mul_ps(SHUF(v, 0x55), my), _mm_mul_ps(SHUF(v, 0xaa), mz)),
                      _mm_add_ps(_mm_mul_ps(SHUF(v, 0x00), mx), v));
}

static __m128 mul_normalized(__m128 a, __m128 b) {
    __m128 r = _mm_sub_ps(_mm_mul_ps(SHUF(a, 0x2d), SHUF(b, 0x9c)), _mm_mul_ps(SHUF(a, 0x93), SHUF(b, 0x22)));
    r = _mm_sub_ps(r, _mm_mul_ps(_mm_unpackhi_ps(a, a), SHUF(b, 0x4b)));
    r = _mm_sub_ps(r, _mm_mul_ps(_mm_movelh_ps(a, a), SHUF(b, 0xf5)));
    r = _mm_xor_ps(r, _mm_setr_ps(-0.0f, 0.0f, -0.0f, -0.0f));
    const __m128 n = _mm_mul_ps(r, r), half = _mm_add_ps(SHUF(n, 0x93), SHUF(n, 0x4e));
    const __m128 length = _mm_sqrt_ps(_mm_add_ps(SHUF(half, 0x4e), half));
    return _mm_mul_ps(_mm_div_ps(_mm_set1_ps(1.0f), length), SHUF(r, 0x4e));
}

// The refined reciprocal of a unit scale: rcpps differs between CPU makers, so 1 ulp below one or not.
static __m128 unit_reciprocal() {
    const volatile float one = 1.0f;
    const __m128 r = _mm_rcp_ps(_mm_set1_ps(one));
    const __m128 s = _mm_mul_ps(_mm_sub_ps(_mm_set1_ps(2.0000004768371582f), r), r);
    return _mm_mul_ps(_mm_sub_ps(_mm_set1_ps(2.0f), s), s);
}

static void clear_axes(PxVec3& v, uint32_t axes) {
    for (uint32_t i = 0; i < 3; i++)
        if (axes >> i & 1) v[i] = 0.0f;
}

// FreezeRotation x 1, y 2, z 4: no lock flag, but no inertia and no spin about the frozen axes of the mass frame; then the
// pose is set again, renormalised. TODO(exact): FreezePosition, which holds the centre of mass at the Transform's.
void rsfpx_apply_constraints(PxRigidDynamic* a, uint32_t axes) {
    if (!axes) return;
    const PxTransform pose = a->getGlobalPose(), mass = a->getCMassLocalPose();
    const __m128 q = vec(pose.q), cq = vec(mass.q), cp = vec(mass.p);
    const __m128 centre = _mm_add_ps(rotate_cross(q, cp), vec(pose.p));
    const __m128 frame = mul_normalized(q, cq);

    PxVec3 inertia = a->getMassSpaceInertiaTensor();
    clear_axes(inertia, axes);
    a->setMassSpaceInertiaTensor(inertia);
    PxVec3 spin = vec3(rotate_matrix(conjugate(frame), vec(a->getAngularVelocity())));
    clear_axes(spin, axes);
    a->setAngularVelocity(vec3(rotate_matrix(frame, vec(spin))), false);

    const __m128 back = conjugate(cq);
    const __m128 origin = rotate_matrix(back, _mm_mul_ps(_mm_xor_ps(cp, _mm_set1_ps(-0.0f)), unit_reciprocal()));
    const __m128 p = _mm_add_ps(rotate_cross(frame, origin), centre);
    a->setGlobalPose(PxTransform(vec3(p), quat(mul_normalized(frame, back))), false);
}

// port: after the simulation, before the Transforms are written (0xd84ad4 → 0xdab7b0): once more on every awake body.
void rsfpx_apply_step_constraints(RsfWorld* w) {
    for (size_t i = 0; i < w->bodies.size(); i++)
        if (w->bodies[i] && w->frozen[i] && !w->bodies[i]->isSleeping()) rsfpx_apply_constraints(w->bodies[i], w->frozen[i]);
}
