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
        float* g = (float*)sh->geom;
        memcpy(sh->geom, &type, 4);
        if (type == 0) g[1] = f(tok[t++]);
        else if (type == 2) { g[1] = f(tok[t++]); g[2] = f(tok[t++]); }
        else if (type == 3) { for (int i = 0; i < 3; i++) g[1 + i] = f(tok[t++]); }
        else if (type == 4) {
            unsigned char* m = cp_meshes[s];
            memset(m, 0, 0x50);
            g[1] = g[2] = g[3] = 1; g[7] = 1; // PxMeshScale identity: scale 1, rotation (0, 0, 0, 1)
            sh->geom[0x28] = (unsigned char)atoi(tok[t++]);
            for (int i = 0; i < 6; i++) { float v = f(tok[t++]); memcpy(m + 0x20 + 4 * i, &v, 4); }
            int nv = atoi(tok[t++]);
            for (int i = 0; i < 3 * nv; i++) cp_verts[s][i] = f(tok[t++]);
            m[0x46] = (unsigned char)nv; m[0x47] = 0;
            void* vp = cp_verts[s]; memcpy(m + 0x48, &vp, 8);
            void* mp = m; memcpy(sh->geom + 0x20, &mp, 8);
        }
        if (t > n) { printf("? short cp line\n"); return; }
    }
    uint32_t sentinel = 0x7fc0dead;
    for (int i = 3; i < 6; i++) memcpy(&buf[i], &sentinel, 4);
    buf[6] = 0;
    ((cpob_t)(base + 0x15b18e0))(&actor, 0, buf);
    printf("%08x %08x %08x %08x\n", b(buf[3]), b(buf[4]), b(buf[5]), b(buf[6]));
}
