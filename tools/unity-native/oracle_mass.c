// Mass-distribution lines of physx_oracle.c (#included there; f() and b() come from it).
//
// "ma mass com? cxyz n {type flags lqxyzw lpxyz params}*n": PxRigidBodyExt::setMassAndUpdateInertia's wrapper
// (0x1e6ea70 → 0x1e6e840) as Unity's automatic inertia calls it (0x15c2aa0: getMass(), &com when com? is 1, no
// non-simulation shapes), on a fake actor (+0xb8 getNbShapes, +0xc0 getShapes; +0xe8 setMass, +0x100
// setMassSpaceInertiaTensor, +0xd8 setCMassLocalPose recorded) with fake shapes (+0x138 getFlags, +0x40
// getGeometryType, +0x58/0x60/0x68/0x78 get{Box,Sphere,Capsule,ConvexMesh}Geometry, +0xa0 getLocalPose) and a
// fake foundation for the shape array's allocation. params by type: 0 sphere r; 2 capsule r hh; 3 box hxyz;
// 4 convex scale xyz, scale rotation xyzw, mass, inertia (9, columns), com xyz (mesh vfunc +0x68).
// Then optionally the actor's getWorldBounds answer (min xyz, max xyz; vfunc +0x50) and getGlobalPose (qxyzw pxyz;
// +0x98), which only the ill-conditioned fallback reads.
// Answer: ok, setMass's value, the tensor, the frame (qxyzw pxyz), the inflation getWorldBounds was called with
// (0: not called). rsf-physics `mass-check` mirrors it.
typedef struct { void** vt; int type; unsigned char flags; float pose[7]; unsigned char geom[48] __attribute__((aligned(16))); } MaShape;
typedef struct { void** vt; float mass, inertia[9], com[3]; } MaMesh;
typedef struct { void** vt; unsigned n; void* shapes[128]; float mass, tensor[3], frame[7], wb[6], gp[7], infl; } MaActor;
static void ma_trap(void) { fprintf(stderr, "ma: unexpected vfunc\n"); exit(2); }
static void ma_trap_actor(void) { fprintf(stderr, "ma: unexpected actor vfunc\n"); exit(2); }
static void ma_trap_found(void) { fprintf(stderr, "ma: unexpected foundation vfunc\n"); exit(2); }
static unsigned ma_nb(MaActor* a) { return a->n; }
static unsigned ma_shapes(MaActor* a, void** buf, unsigned size, unsigned start) {
    unsigned k = 0;
    for (; k < size && start + k < a->n; k++) buf[k] = a->shapes[start + k];
    return k;
}
static void* ma_world_bounds(float* ret, MaActor* a, float inflation) { a->infl = inflation; memcpy(ret, a->wb, 24); return ret; }
static void* ma_global_pose(float* ret, MaActor* a) { memcpy(ret, a->gp, 28); return ret; }
static void ma_set_mass(MaActor* a, float m) { a->mass = m; }
static void ma_set_tensor(MaActor* a, const float* t) { memcpy(a->tensor, t, 12); }
static void ma_set_frame(MaActor* a, const float* p) { memcpy(a->frame, p, 28); }
static void* ma_flags(unsigned char* ret, MaShape* s) { *ret = s->flags; return ret; }
static int ma_type(MaShape* s) { return s->type; }
static int ma_geom(MaShape* s, void* out, int type, int size) {
    if (s->type != type) return 0;
    memcpy(out, s->geom, size);
    return 1;
}
static int ma_box(MaShape* s, void* g) { return ma_geom(s, g, 3, 16); }
static int ma_sphere(MaShape* s, void* g) { return ma_geom(s, g, 0, 8); }
static int ma_capsule(MaShape* s, void* g) { return ma_geom(s, g, 2, 12); }
static int ma_convex(MaShape* s, void* g) { return ma_geom(s, g, 4, 48); }
static void* ma_pose(float* ret, MaShape* s) { memcpy(ret, s->pose, 28); return ret; }
static void ma_mass_info(MaMesh* m, float* mass, float* inertia, float* com) {
    *mass = m->mass; memcpy(inertia, m->inertia, 36); memcpy(com, m->com, 12);
}
static void* ma_alloc(void* self, size_t size, const char* n, const char* file, int line) {
    (void)self; (void)n; (void)file; (void)line;
    return aligned_alloc(16, (size + 15) & ~(size_t)15);
}
static void ma_free(void* self, void* p) { (void)self; free(p); }
static int ma_false(void* self) { (void)self; return 0; }
static void* ma_actor_vt[0x40], *ma_shape_vt[0x40], *ma_mesh_vt[0x20], *ma_found_vt[0x20], *ma_alloc_vt[0x20];
// Foundation::error (0x1e72550) tests its mask at +0x16c: zero, so the fallback's eDEBUG_WARNING returns at once
static void* ma_found[0x30];
static MaShape ma_shape_buf[128];
static MaMesh ma_mesh_buf[128];

static void ma_line(char** tok, int n, char* base) {
    typedef int (*smaui_t)(void*, float, const float*, int);
    static MaActor actor;
    for (int i = 0; i < 0x40; i++) { ma_actor_vt[i] = (void*)ma_trap_actor; ma_shape_vt[i] = (void*)ma_trap; }
    for (int i = 0; i < 0x20; i++) { ma_mesh_vt[i] = ma_alloc_vt[i] = (void*)ma_trap; ma_found_vt[i] = (void*)ma_trap_found; }
    ma_actor_vt[0xb8 / 8] = (void*)ma_nb; ma_actor_vt[0xc0 / 8] = (void*)ma_shapes;
    ma_actor_vt[0xe8 / 8] = (void*)ma_set_mass; ma_actor_vt[0x100 / 8] = (void*)ma_set_tensor;
    ma_actor_vt[0xd8 / 8] = (void*)ma_set_frame;
    ma_actor_vt[0x50 / 8] = (void*)ma_world_bounds; ma_actor_vt[0x98 / 8] = (void*)ma_global_pose;
    ma_shape_vt[0x138 / 8] = (void*)ma_flags; ma_shape_vt[0x40 / 8] = (void*)ma_type;
    ma_shape_vt[0x58 / 8] = (void*)ma_box; ma_shape_vt[0x60 / 8] = (void*)ma_sphere;
    ma_shape_vt[0x68 / 8] = (void*)ma_capsule; ma_shape_vt[0x78 / 8] = (void*)ma_convex;
    ma_shape_vt[0xa0 / 8] = (void*)ma_pose;
    ma_mesh_vt[0x68 / 8] = (void*)ma_mass_info;
    // Ps::getFoundation: *GOT 0x222d998 → the instance; +0x18 its allocator (vfunc +0x10 allocate, +0x18 free),
    // vfunc +0x28 getReportAllocationNames
    ma_found_vt[0x28 / 8] = (void*)ma_false;
    ma_alloc_vt[0x10 / 8] = (void*)ma_alloc; ma_alloc_vt[0x18 / 8] = (void*)ma_free;
    ma_found[0] = ma_found_vt; ma_found[3] = ma_alloc_vt;
    void** instance = *(void***)(base + 0x222d998);
    *instance = ma_found;
    actor.vt = ma_actor_vt;
    int t = 1;
    float mass = f(tok[t++]);
    int has_com = atoi(tok[t++]);
    float com[3] __attribute__((aligned(16)));
    for (int i = 0; i < 3; i++) com[i] = f(tok[t++]);
    actor.n = strtoul(tok[t++], 0, 10);
    if (actor.n > 128) { printf("? too many shapes\n"); return; }
    for (unsigned s = 0; s < actor.n; s++) {
        MaShape* sh = &ma_shape_buf[s];
        memset(sh, 0, sizeof *sh);
        sh->vt = ma_shape_vt; actor.shapes[s] = sh;
        sh->type = atoi(tok[t++]);
        sh->flags = (unsigned char)atoi(tok[t++]);
        for (int i = 0; i < 7; i++) sh->pose[i] = f(tok[t++]);
        float* g = (float*)sh->geom;
        memcpy(sh->geom, &sh->type, 4);
        if (sh->type == 0) g[1] = f(tok[t++]);
        else if (sh->type == 2) { g[1] = f(tok[t++]); g[2] = f(tok[t++]); }
        else if (sh->type == 3) { for (int i = 0; i < 3; i++) g[1 + i] = f(tok[t++]); }
        else if (sh->type == 4) {
            MaMesh* m = &ma_mesh_buf[s];
            m->vt = ma_mesh_vt;
            for (int i = 0; i < 7; i++) g[1 + i] = f(tok[t++]);
            m->mass = f(tok[t++]);
            for (int i = 0; i < 9; i++) m->inertia[i] = f(tok[t++]);
            for (int i = 0; i < 3; i++) m->com[i] = f(tok[t++]);
            void* mp = m; memcpy(sh->geom + 0x20, &mp, 8);
        }
        if (t > n) { printf("? short ma line\n"); return; }
    }
    for (int i = 0; i < 6; i++) actor.wb[i] = t < n ? f(tok[t++]) : 0;
    for (int i = 0; i < 7; i++) actor.gp[i] = t < n ? f(tok[t++]) : 0;
    actor.infl = 0;
    int ok = ((smaui_t)(base + 0x1e6ea70))(&actor, mass, has_com ? com : 0, 0);
    printf("%d %08x", ok & 0xff, b(actor.mass));
    for (int i = 0; i < 3; i++) printf(" %08x", b(actor.tensor[i]));
    for (int i = 0; i < 7; i++) printf(" %08x", b(actor.frame[i]));
    printf(" %08x\n", b(actor.infl));
}
