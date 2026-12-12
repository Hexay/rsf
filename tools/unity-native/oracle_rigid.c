// Rigidbody lines of physx_oracle.c (#included there; f() and b() come from it).

// --- Rigidbody.AddExplosionForce (0xda7b60, its AddForceAtPosition 0xda8150) over a fake physics dispatch ---
// "ef force px py pz radius up mode bminxyz bmaxxyz qxyzw pxyz comxyz"
// The dispatch (.bss 0x22ba0d8) answers flags (dynamic), pose, COM and the closest point on [bmin, bmax]
// (rsf-physics `force-check` mirrors it); answer: the addForce/addTorque calls' vectors, then the query count.
static float ef_bmin[3], ef_bmax[3], ef_q[4], ef_p[3], ef_com[3], ef_f[3], ef_t[3];
static int ef_forces, ef_queries;
static void ef_dispatch(void* ctx, void* in, unsigned cmd, void* out) {
    float* o = out;
    (void)ctx; (void)in;
    switch (cmd) {
    case 0xc000002: *(unsigned char*)out |= 4; break;
    case 0xc000008: memcpy(o, ef_q, 16); memcpy(o + 4, ef_p, 12); break;
    case 0xc000021: memcpy(o, ef_com, 12); break;
    case 0xc000028: {
        float d[3];
        for (int i = 0; i < 3; i++) {
            float x = o[i] < ef_bmin[i] ? ef_bmin[i] : o[i] > ef_bmax[i] ? ef_bmax[i] : o[i];
            o[3 + i] = x; d[i] = x - o[i];
        }
        float s = d[0] * d[0]; s = s + d[1] * d[1]; s = s + d[2] * d[2];
        o[6] = s; ef_queries++;
        break;
    }
    case 0xc000010: memcpy(ef_f, o, 12); ef_forces++; break;
    case 0xc000011: memcpy(ef_t, o, 12); break;
    default: fprintf(stderr, "ef: unexpected cmd %x\n", cmd); exit(2);
    }
}
static void ef_line(char** tok, char* base) {
    typedef void (*aef_t)(void*, float, const float*, float, float, int);
    static unsigned char managers[0x400], body[0x100];
    *(void**)(base + 0x2253cc0 + 9 * 8) = managers; // GetManagerFromContext(9): autoSyncTransforms off
    *(void**)(base + 0x22ba2d8) = 0;
    *(void**)(base + 0x22ba0d8) = (void*)ef_dispatch;
    *(void**)(body + 0x50) = body; *(void**)(body + 0x58) = body; body[0xbd] = 0;
    float pos[3];
    for (int i = 0; i < 3; i++) {
        pos[i] = f(tok[2 + i]); ef_bmin[i] = f(tok[8 + i]); ef_bmax[i] = f(tok[11 + i]);
        ef_p[i] = f(tok[18 + i]); ef_com[i] = f(tok[21 + i]);
    }
    for (int i = 0; i < 4; i++) ef_q[i] = f(tok[14 + i]);
    ef_forces = ef_queries = 0;
    memset(ef_f, 0, sizeof ef_f); memset(ef_t, 0, sizeof ef_t);
    ((aef_t)(base + 0xda7b60))(body, f(tok[1]), pos, f(tok[5]), f(tok[6]), (int)strtoul(tok[7], 0, 10));
    printf("%d %08x %08x %08x %08x %08x %08x %d\n", ef_forces, b(ef_f[0]), b(ef_f[1]), b(ef_f[2]), b(ef_t[0]), b(ef_t[1]), b(ef_t[2]), ef_queries);
}

// --- Rigidbody.ClosestPointOnBounds: the dispatch's Rigidbody slot 0x28 handler (0x15b18e0) ---
// "cp pxyz aqxyzw apxyz cmpxyz n {type lqxyzw lpxyz params}*n", params by type: 0 sphere r; 2 capsule r hh;
// 3 box hxyz; 4 convex tight cxyz exyz nv vxyz*nv (identity mesh scale). The handler runs on a fake PxRigidActor
// (vfuncs +0x98 getGlobalPose, +0xb8 getNbShapes, +0xc0 getShapes, +0xe0 getCMassLocalPose) and fake PxShapes
// (+0xa0 getLocalPose, +0x50 getGeometry); answer: the out buffer's point and squared distance, the point
// pre-filled with 7fc0dead (no shape beat FLT_MAX). rsf-physics `closest-check` mirrors it.
typedef struct { void** vt; float pose[7]; unsigned char geom[48] __attribute__((aligned(16))); } CpShape;
typedef struct { void** vt; unsigned n; void* shapes[64]; float pose[7], cmass[7]; } CpActor;
static void cp_trap(void) { fprintf(stderr, "cp: unexpected vfunc\n"); exit(2); }
static void* cp_actor_pose(float* ret, CpActor* a) { memcpy(ret, a->pose, 28); return ret; }
static void* cp_actor_cmass(float* ret, CpActor* a) { memcpy(ret, a->cmass, 28); return ret; }
static unsigned cp_actor_nb(CpActor* a) { return a->n; }
static unsigned cp_actor_shapes(CpActor* a, void** buf, unsigned size, unsigned start) {
    unsigned k = 0;
    for (; k < size && start + k < a->n; k++) buf[k] = a->shapes[start + k];
    return k;
}
static void* cp_shape_pose(float* ret, CpShape* s) { memcpy(ret, s->pose, 28); return ret; }
static void* cp_shape_geom(void* ret, CpShape* s) { memcpy(ret, s->geom, 48); return ret; }
static void* cp_actor_vt[32], *cp_shape_vt[32];
static CpShape cp_shapes[64];
static unsigned char cp_meshes[64][0x50] __attribute__((aligned(16)));
static float cp_verts[64][256 * 3 + 4];

// One cp-format shape's geometry (after its pose) into a 48-byte PxGeometryHolder; mesh slot `s`.
static void cp_geom(char** tok, int* tp, int type, unsigned s, unsigned char* geom) {
    int t = *tp;
    float* g = (float*)geom;
    memcpy(geom, &type, 4);
    if (type == 0) g[1] = f(tok[t++]);
    else if (type == 2) { g[1] = f(tok[t++]); g[2] = f(tok[t++]); }
    else if (type == 3) { for (int i = 0; i < 3; i++) g[1 + i] = f(tok[t++]); }
    else if (type == 4 || type == 5) {
        unsigned char* m = cp_meshes[s];
        memset(m, 0, 0x50);
        g[1] = g[2] = g[3] = 1; g[7] = 1; // PxMeshScale identity: scale 1, rotation (0, 0, 0, 1)
        int four = 4;
        memcpy(geom, &four, 4);
        geom[0x28] = (unsigned char)atoi(tok[t++]);
        // 5: a scaled convex, its PxMeshScale (scale xyz, rotation xyzw) after the flags
        if (type == 5) for (int i = 0; i < 7; i++) g[1 + i] = f(tok[t++]);
        for (int i = 0; i < 6; i++) { float v = f(tok[t++]); memcpy(m + 0x20 + 4 * i, &v, 4); }
        int nv = atoi(tok[t++]);
        for (int i = 0; i < 3 * nv; i++) cp_verts[s][i] = f(tok[t++]);
        m[0x46] = (unsigned char)nv; m[0x47] = 0;
        void* vp = cp_verts[s]; memcpy(m + 0x48, &vp, 8);
        void* mp = m; memcpy(geom + 0x20, &mp, 8);
    }
    *tp = t;
}

// --- NpRigidDynamic::getWorldBounds (vfunc +0x50, 0x1ebcbd0 → NpShapeManager::getWorldBounds 0x1ed68b0) ---
// "wb", a cp line's fields: a fake actor (vtable +0x98 getGlobalPose; NpShapeManager at +0x28: the shape pointer
// itself for one shape, else the array, count u16 at +0x30) over fake NpShapes (flags +0x38 = 0: unbuffered,
// own core; local pose +0x70; PxGeometryHolder +0x98). Inflation 1.01, as computeMassAndDiagInertia calls it.
// Answer: min xyz, max xyz. rsf-physics `closest-check --bounds` mirrors it.
static unsigned char wb_shapes[64][0x100] __attribute__((aligned(16)));
static float wb_pose[7];
static void* wb_actor_vt[32];
static void* wb_actor_pose(float* ret, void* self) { (void)self; memcpy(ret, wb_pose, 28); return ret; }
static void wb_line(char** tok, int n, char* base) {
    typedef void* (*wb_t)(float*, void*, float);
    static unsigned char actor[0x40] __attribute__((aligned(16)));
    static void* shapes[64];
    for (int i = 0; i < 32; i++) wb_actor_vt[i] = (void*)cp_trap;
    wb_actor_vt[0x98 / 8] = (void*)wb_actor_pose;
    int t = 4; // the query point is unused
    for (int i = 0; i < 7; i++) wb_pose[i] = f(tok[t++]);
    t += 3; // cmass unused
    unsigned ns = strtoul(tok[t++], 0, 10);
    if (ns > 64) { printf("? too many shapes\n"); return; }
    for (unsigned s = 0; s < ns; s++) {
        unsigned char* sh = wb_shapes[s];
        memset(sh, 0, 0x100);
        int type = atoi(tok[t++]);
        float pose[7];
        for (int i = 0; i < 7; i++) pose[i] = f(tok[t++]);
        memcpy(sh + 0x70, pose, 28);
        cp_geom(tok, &t, type, s, sh + 0x98);
        shapes[s] = sh;
        if (t > n) { printf("? short wb line\n"); return; }
    }
    memset(actor, 0, sizeof actor);
    void** vt = wb_actor_vt;
    memcpy(actor, &vt, 8);
    void* list = ns == 1 ? shapes[0] : (void*)shapes;
    memcpy(actor + 0x28, &list, 8);
    unsigned short cnt = (unsigned short)ns;
    memcpy(actor + 0x30, &cnt, 2);
    float out[6] __attribute__((aligned(16)));
    ((wb_t)(base + 0x1ebcbd0))(out, actor, 1.01f);
    printf("%08x %08x %08x %08x %08x %08x\n", b(out[0]), b(out[1]), b(out[2]), b(out[3]), b(out[4]), b(out[5]));
}

static void cp_line(char** tok, int n, char* base) {
    typedef void (*cpob_t)(void*, void*, float*);
    static CpActor actor;
    for (int i = 0; i < 32; i++) cp_actor_vt[i] = cp_shape_vt[i] = (void*)cp_trap;
    cp_actor_vt[0x98 / 8] = (void*)cp_actor_pose; cp_actor_vt[0xb8 / 8] = (void*)cp_actor_nb;
    cp_actor_vt[0xc0 / 8] = (void*)cp_actor_shapes; cp_actor_vt[0xe0 / 8] = (void*)cp_actor_cmass;
    cp_shape_vt[0xa0 / 8] = (void*)cp_shape_pose; cp_shape_vt[0x50 / 8] = (void*)cp_shape_geom;
    actor.vt = cp_actor_vt;
    float buf[8] __attribute__((aligned(16)));
    int t = 1;
    for (int i = 0; i < 3; i++) buf[i] = f(tok[t++]);
    for (int i = 0; i < 7; i++) actor.pose[i] = f(tok[t++]);
    memset(actor.cmass, 0, sizeof actor.cmass); actor.cmass[3] = 1;
    for (int i = 0; i < 3; i++) actor.cmass[4 + i] = f(tok[t++]);
    actor.n = strtoul(tok[t++], 0, 10);
    for (unsigned s = 0; s < actor.n && s < 64; s++) {
        CpShape* sh = &cp_shapes[s];
        memset(sh, 0, sizeof *sh);
        sh->vt = cp_shape_vt; actor.shapes[s] = sh;
        int type = atoi(tok[t++]);
        for (int i = 0; i < 7; i++) sh->pose[i] = f(tok[t++]);
        cp_geom(tok, &t, type, s, sh->geom);
        if (t > n) { printf("? short cp line\n"); return; }
    }
    uint32_t sentinel = 0x7fc0dead;
    for (int i = 3; i < 6; i++) memcpy(&buf[i], &sentinel, 4);
    buf[6] = 0;
    ((cpob_t)(base + 0x15b18e0))(&actor, 0, buf);
    printf("%08x %08x %08x %08x\n", b(buf[3]), b(buf[4]), b(buf[5]), b(buf[6]));
}

// --- PxRigidDynamic state: eFORCE addForce/addTorque and the Rigidbody reads over it ---
// "ac invMass invIxyz cmass(qxyzw pxyz) body2World(qxyzw pxyz) linAcc angAcc linDv angDv F T step"
// A fake NpRigidDynamic (layout: research/vehicles/car-sim.md § Push 3) under a vtable of vanilla's own vfuncs:
// addSpatialForce (0x1eba500) with F, then with T, as addForce/addTorque call it; then getGlobalPose (+0x98),
// getMass (+0xf0), getMassSpaceInertiaTensor (+0x108) and the dispatch's GetAccumulatedForce/Torque handlers
// (slots 0x24 0x15b1680, 0x25 0x15b1720). Answer: global pose, mass, inertia, linAcc, angAcc, force, torque.
// rsf-physics `body-check` mirrors it.
static void ac_line(char** tok, char* base) {
    typedef void (*spatial_t)(void*, const float*, const float*, int);
    typedef void* (*sret_t)(float*, void*);
    typedef float (*mass_t)(void*);
    typedef void (*slot_t)(void*, void*, float*);
    static void* vt[0x48];
    static unsigned char obj[0x200] __attribute__((aligned(16))), scene[0x2000], sim[0x40] __attribute__((aligned(16)));
    static const struct { int slot; unsigned off; } fns[] = {
        {0x98, 0x1ebd000}, {0xf0, 0x1ebd2d0}, {0x108, 0x1ebd480}, {0x1f0, 0x1ebbe10}, {0x1f8, 0x1ebbec0},
        {0x200, 0x1ebbf70}, {0x208, 0x1ebc020}, {0x210, 0x1ebc0d0}};
    for (unsigned i = 0; i < sizeof fns / sizeof fns[0]; i++) vt[fns[i].slot / 8] = base + fns[i].off;
    memset(obj, 0, sizeof obj); memset(scene, 0, sizeof scene); memset(sim, 0, sizeof sim);
    void* p = vt; memcpy(obj, &p, 8);
    p = scene; memcpy(obj + 0x60, &p, 8);
    p = sim; memcpy(obj + 0x130, &p, 8);
    float w[37];
    for (int i = 0; i < 37; i++) w[i] = f(tok[1 + i]);
    memcpy(obj + 0x10c, &w[0], 4);
    memcpy(obj + 0x100, &w[1], 12);
    memcpy(obj + 0xb0, &w[4], 28);
    memcpy(obj + 0x140, &w[11], 28);
    memcpy(sim, &w[18], 12); memcpy(sim + 0x10, &w[21], 12); memcpy(sim + 0x20, &w[24], 12); memcpy(sim + 0x30, &w[27], 12);
    ((spatial_t)(base + 0x1eba500))(obj, &w[30], 0, 0);
    ((spatial_t)(base + 0x1eba500))(obj, 0, &w[33], 0);
    float pose[8], inertia[4], force[4] = {w[36]}, torque[4] = {w[36]}, acc[6];
    ((sret_t)vt[0x98 / 8])(pose, obj);
    float mass = ((mass_t)vt[0xf0 / 8])(obj);
    ((sret_t)vt[0x108 / 8])(inertia, obj);
    memcpy(acc, sim, 12); memcpy(acc + 3, sim + 0x10, 12);
    ((slot_t)(base + 0x15b1680))(obj, 0, force);
    ((slot_t)(base + 0x15b1720))(obj, 0, torque);
    float out[] = {pose[0], pose[1], pose[2], pose[3], pose[4], pose[5], pose[6], mass, inertia[0], inertia[1], inertia[2],
                   acc[0], acc[1], acc[2], acc[3], acc[4], acc[5], force[1], force[2], force[3], torque[1], torque[2], torque[3]};
    for (unsigned i = 0; i < sizeof out / sizeof out[0]; i++) printf(i ? " %08x" : "%08x", b(out[i]));
    printf("\n");
}

// "sg cmass(qxyzw pxyz) pose(qxyzw pxyz)": NpRigidDynamic::setGlobalPose (vfunc +0xa0, 0x1eb8920) on a fake actor
// outside a scene. Answer: body2World, then getGlobalPose (+0x98) read back.
static void sg_line(char** tok, char* base) {
    typedef void (*set_t)(void*, const float*, int);
    typedef void* (*sret_t)(float*, void*);
    static unsigned char obj[0x200] __attribute__((aligned(16))), scene[0x2000];
    memset(obj, 0, sizeof obj); memset(scene, 0, sizeof scene);
    void* p = scene; memcpy(obj + 0x60, &p, 8);
    float w[14] __attribute__((aligned(16)));
    for (int i = 0; i < 14; i++) w[i] = f(tok[1 + i]);
    memcpy(obj + 0xb0, w, 28);
    ((set_t)(base + 0x1eb8920))(obj, &w[7], 0);
    float pose[8];
    ((sret_t)(base + 0x1ebd000))(pose, obj);
    float out[14];
    memcpy(out, obj + 0x140, 28); memcpy(out + 7, pose, 28);
    for (int i = 0; i < 14; i++) printf(i ? " %08x" : "%08x", b(out[i]));
    printf("\n");
}

// "sc cmass(qxyzw pxyz) body2World(qxyzw pxyz) newCmass(qxyzw pxyz)": the body2World update setCMassLocalPose (vfunc
// +0xd8, 0x1eb9460) makes through 0x1eb9920 with the q-normalized new pose (the scene-side rest needs a real scene).
// Answer: body2World, then getGlobalPose (+0x98) read back.
static sigjmp_buf sc_jmp;
static void sc_fault(int sig) { (void)sig; siglongjmp(sc_jmp, 1); }
static void sc_line(char** tok, char* base) {
    typedef void (*set_t)(void*, const float*);
    typedef void* (*sret_t)(float*, void*);
    static unsigned char obj[0x200] __attribute__((aligned(16))), scene[0x2000];
    static void* vt[0x40];
    memset(obj, 0, sizeof obj); memset(scene, 0, sizeof scene);
    vt[0x98 / 8] = base + 0x1ebd000;
    void* p = vt; memcpy(obj, &p, 8);
    p = scene; memcpy(obj + 0x60, &p, 8);
    float w[21] __attribute__((aligned(16)));
    for (int i = 0; i < 21; i++) w[i] = f(tok[1 + i]);
    memcpy(obj + 0xb0, w, 28);
    memcpy(obj + 0x140, &w[7], 28);
    float* c = &w[14];
    float s = 1.0f / __builtin_sqrtf(c[0] * c[0] + c[1] * c[1] + c[2] * c[2] + c[3] * c[3]);
    float norm[7] __attribute__((aligned(16))) = {c[0] * s, c[1] * s, c[2] * s, c[3] * s, c[4], c[5], c[6]};
    // the scene-side updates after the body2World store fault on the fake actor
    struct sigaction sa = {0}, old_segv;
    sa.sa_handler = sc_fault;
    sigaction(SIGSEGV, &sa, &old_segv);
    if (!sigsetjmp(sc_jmp, 1)) ((set_t)(base + 0x1eb9920))(obj, norm);
    sigaction(SIGSEGV, &old_segv, 0);
    float pose[8], out[14];
    ((sret_t)(base + 0x1ebd000))(pose, obj);
    memcpy(out, obj + 0x140, 28); memcpy(out + 7, pose, 28);
    for (int i = 0; i < 14; i++) printf(i ? " %08x" : "%08x", b(out[i]));
    printf("\n");
}
