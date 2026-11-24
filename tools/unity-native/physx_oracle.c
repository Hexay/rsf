// Native PhysX oracle: dlopens the install's UnityPlayer.so (Facepunch's "PhysX-Custom") and calls
// its own geometry functions by offset (build 26139947; find them again per build, docs/physics/PHYSICS.md
// § Native oracle). Build: cc -O1 -o out/unity-native/physx_oracle tools/unity-native/physx_oracle.c -ldl
// usage: physx_oracle [UnityPlayer.so] < lines (f32 as hex bits, one answer line each):
//   "cc c0p0 c0p1 c0r c1p0 c1p1 c1r dir length flags"  Gu::sweepCapsuleCapsule (xyz triples)
//   "rc origin dir p0 p1 r"                            Gu::intersectRayCapsule
//   "bx half q p origin r dir length flags"            sweepCapsule_BoxGeom, a sphere (q: xyzw)
//   "hf q p origin r dir length flags"                 sweepCapsule_HeightFieldGeom, a sphere
//   "ef force pos radius up mode bmin bmax q p com"    Rigidbody.AddExplosionForce (see ef_line)
// The hf line needs `physx_oracle <so> <answers.samples> <answers.terrain>` (tools/truth PxTerrain):
// the live Gu::HeightField and geometry words, the samples pointer patched to our copy.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

typedef struct { float p0[3], p1[3], r; } Capsule;
typedef int (*sweep_cc_t)(const Capsule*, const Capsule*, const float*, float, float*, float*, float*, unsigned, unsigned short*);
typedef int (*ray_cap_t)(const float*, const float*, const float*, const float*, float, float*);
typedef struct { int type; float a, b, c; } Geom;
typedef struct { float q[4], p[3]; } Pose;
// PxSweepHit as the build lays it out: flags u16 at 0x14, position 0x18, normal 0x24, distance 0x30.
typedef struct { unsigned char head[0x14]; unsigned short flags, pad; float pos[3], nrm[3], dist, pad2[3]; } SweepHit;
typedef int (*sweep_box_t)(const Geom*, const Pose*, const Geom*, const Pose*, const Capsule*, const float*, float, SweepHit*, const unsigned short*, float);

// --- Sq::BVHPruner (research/physx-pruner.md): a fake pruner over a PxPruner dump's nodes ---
// "ts minx miny minz maxx maxy maxz dx dy dz dist seed"  BVHPruner::sweep (0x1f91e00), the box = ShapeData bounds
// "tr ox oy oz dx dy dz dist seed"                       BVHPruner::raycast (0x1f92450)
// Answer: the leaf nodes in visit order, then the final distance. The callback (pruner_hit, mirrored by
// `rsf-physics pruner-check`) shrinks the distance on a third of the leaves.
typedef struct { float box[6]; int c1, c2, parent; unsigned short height, flags; } TreeNode;
typedef struct Cb { void** vt; int n; int seed; int visits[1 << 16]; } Cb;
typedef int (*tree_sweep_t)(void*, const void*, const float*, float*, Cb*);
typedef int (*tree_ray_t)(void*, const float*, const float*, float*, Cb*);
static unsigned char pruner[0x100] __attribute__((aligned(16)));
static unsigned char shape_data[0x100] __attribute__((aligned(16)));

static uint64_t mix(uint64_t x) {
    x += 0x9e3779b97f4a7c15ull; x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebull; return x ^ (x >> 31);
}
static char pruner_hit(Cb* cb, float* dist, const size_t* payload) {
    int node = (int)payload[0];
    if (cb->n < (1 << 16)) cb->visits[cb->n++] = node;
    uint64_t h = mix(((uint64_t)cb->seed << 32) | (uint32_t)node);
    if (h % 3 == 0) *dist = *dist * ((float)((h >> 8) % 1000) / 1000.0f);
    return 1;
}
static void* cb_vt[1] = {(void*)pruner_hit};

static int load_tree(const char* path) {
    FILE* t = fopen(path, "r");
    if (!t) return 0;
    static char line[1 << 12];
    int root = -1, max = 0;
    TreeNode* nodes = calloc(1 << 20, sizeof(TreeNode));
    while (fgets(line, sizeof line, t)) {
        if (!strncmp(line, "pruner root ", 12)) root = atoi(line + 12);
        if (strncmp(line, "n ", 2)) continue;
        char* p = line + 2;
        int i = strtol(p, &p, 10);
        TreeNode* n = &nodes[i];
        n->c1 = strtol(p, &p, 10); n->c2 = strtol(p, &p, 10); n->parent = strtol(p, &p, 10);
        n->height = strtol(p, &p, 10); n->flags = strtoul(p, &p, 16);
        for (int k = 0; k < 6; k++) { uint32_t u = strtoul(p, &p, 16); memcpy(&n->box[k], &u, 4); }
        if (n->flags & 4) n->c1 = i;  // leaf handle = its node index
        if (i >= max) max = i + 1;
    }
    size_t* payloads = calloc(max, 16);
    uint32_t* to_index = calloc(max, 4);
    for (int i = 0; i < max; i++) { payloads[2 * i] = i; to_index[i] = i; }
    void* np = nodes; void* pp = payloads; void* tp = to_index;
    memcpy(pruner + 0x18, &pp, 8); memcpy(pruner + 0x20, &tp, 8); memcpy(pruner + 0x38, &np, 8);
    memcpy(pruner + 0x40, &root, 4); memcpy(pruner + 0x44, &max, 4);
    pruner[0xe8] = 1;
    return root >= 0;
}

static float f(const char* s);
static uint32_t b(float x);

static void tree_line(char** tok, int n, char* base) {
    static Cb cb;
    float v[12]; for (int i = 1; i < n && i < 11; i++) v[i - 1] = f(tok[i]);
    cb.vt = cb_vt; cb.n = 0;
    float dist;
    if (!strcmp(tok[0], "ts") && n >= 12) {
        memcpy(shape_data + 0x48, v, 24);
        dist = v[9]; cb.seed = atoi(tok[11]);
        ((tree_sweep_t)(base + 0x1f91e00))(pruner, shape_data, v + 6, &dist, &cb);
    } else if (!strcmp(tok[0], "tr") && n >= 9) {
        dist = v[6]; cb.seed = atoi(tok[8]);
        ((tree_ray_t)(base + 0x1f92450))(pruner, v, v + 3, &dist, &cb);
    } else { printf("? bad line\n"); return; }
    for (int i = 0; i < cb.n; i++) printf("%d ", cb.visits[i]);
    printf("| %08x\n", b(dist));
}

static float f(const char* s) { uint32_t u = strtoul(s, 0, 16); float x; memcpy(&x, &u, 4); return x; }
static uint32_t b(float x) { uint32_t u; memcpy(&u, &x, 4); return u; }

// 96 live words of the Gu::HeightField (vtables zeroed: the sweep calls none) and the shape's
// PxHeightFieldGeometryLL (shape words 38–47 + the LL's heightFieldData pointer).
static uint32_t hf_obj[96] __attribute__((aligned(16)));
static uint32_t hf_geom[12] __attribute__((aligned(16)));

static int load_hf(const char* samples_path, const char* terrain_path) {
    FILE* s = fopen(samples_path, "rb");
    FILE* t = fopen(terrain_path, "r");
    if (!s || !t) return 0;
    fseek(s, 0, SEEK_END); long n = ftell(s); fseek(s, 0, SEEK_SET);
    void* samples = malloc(n);
    if (fread(samples, 1, n, s) != (size_t)n) return 0;
    static char text[1 << 16];
    size_t len = fread(text, 1, sizeof text - 1, t); text[len] = 0;
    char* shape = strstr(text, " shape ");
    char* obj = strstr(text, " ptr 40 ");
    if (!shape || !obj) return 0;
    char* p = shape + 7;
    for (int i = 0; i < 48; i++) { uint32_t w = strtoul(p, &p, 16); if (i >= 38) hf_geom[i - 38] = w; }
    p = obj + 8;
    for (int i = 0; i < 96; i++) hf_obj[i] = strtoul(p, &p, 16);
    hf_obj[0] = hf_obj[1] = hf_obj[4] = hf_obj[5] = 0;
    memcpy(&hf_obj[20], &samples, 8);
    void* obj_p = hf_obj; void* data_p = (char*)hf_obj + 32;
    memcpy(&hf_geom[2], &obj_p, 8);
    memcpy(&hf_geom[8], &data_p, 8);
    return 1;
}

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

int main(int argc, char** argv) {
    const char* so = argc > 1 ? argv[1] : "/srv/agents/work/rust-builds/26139947/UnityPlayer.so";
    void* h = dlopen(so, RTLD_LAZY | RTLD_LOCAL);
    if (!h) { fprintf(stderr, "dlopen: %s\n", dlerror()); return 1; }
    Dl_info info;
    void* pm = dlsym(h, "_Z10PlayerMainiPPc");
    dladdr(pm, &info);
    char* base = (char*)info.dli_fbase;
    sweep_cc_t sweep_cc = (sweep_cc_t)(base + 0x2113ce0);
    ray_cap_t ray_cap = (ray_cap_t)(base + 0x2038880);
    // the capsule sweep table at 0x2249468 (sphere, plane, capsule, box, ...), its box entry
    sweep_box_t sweep_box = (sweep_box_t)(base + 0x203a660);
    // registered at runtime (PxRegisterHeightFields, 0x203d2e0) from the GOT slot 0x222e610
    sweep_box_t sweep_hf = (sweep_box_t)(base + 0x209df60);
    int have_tree = argc > 3 && !strcmp(argv[2], "--tree");
    if (have_tree && !load_tree(argv[3])) { fprintf(stderr, "cannot load %s\n", argv[3]); return 1; }
    int have_hf = !have_tree && argc > 3 && load_hf(argv[2], argv[3]);
    if (!have_tree && argc > 3 && !have_hf) { fprintf(stderr, "cannot load %s / %s\n", argv[2], argv[3]); return 1; }
    char line[4096];
    while (fgets(line, sizeof line, stdin)) {
        char* tok[64]; int n = 0;
        for (char* t = strtok(line, " \t\n"); t && n < 64; t = strtok(0, " \t\n")) tok[n++] = t;
        if (n == 0) continue;
        if (have_tree && tok[0][0] == 't') {
            tree_line(tok, n, base);
        } else if (!strcmp(tok[0], "cc") && n >= 20) {
            Capsule c0, c1; float dir[3], dist = 0, ip[3] = {0}, nrm[3] = {0}; unsigned short of = 0;
            for (int i = 0; i < 3; i++) { c0.p0[i] = f(tok[1 + i]); c0.p1[i] = f(tok[4 + i]); }
            c0.r = f(tok[7]);
            for (int i = 0; i < 3; i++) { c1.p0[i] = f(tok[8 + i]); c1.p1[i] = f(tok[11 + i]); }
            c1.r = f(tok[14]);
            for (int i = 0; i < 3; i++) dir[i] = f(tok[15 + i]);
            int hit = sweep_cc(&c0, &c1, dir, f(tok[18]), &dist, ip, nrm, strtoul(tok[19], 0, 16), &of);
            printf("%d %08x %08x %08x %08x %08x %08x %08x  %.9g\n", hit & 1, b(dist), b(ip[0]), b(ip[1]), b(ip[2]), b(nrm[0]), b(nrm[1]), b(nrm[2]), dist);
        } else if (!strcmp(tok[0], "rc") && n >= 14) {
            float o[3], d[3], p0[3], p1[3], t = 0;
            for (int i = 0; i < 3; i++) { o[i] = f(tok[1 + i]); d[i] = f(tok[4 + i]); p0[i] = f(tok[7 + i]); p1[i] = f(tok[10 + i]); }
            int hit = ray_cap(o, d, p0, p1, f(tok[13]), &t);
            printf("%d %08x  %.9g\n", hit & 1, b(t), t);
        } else if (!strcmp(tok[0], "bx") && n >= 20) {
            Geom box = {3, 0, 0, 0}, cap = {2, f(tok[14]), 0, 0};
            Pose bp = {{0, 0, 0, 1}, {0, 0, 0}}, cp = {{0, 0, 0, 1}, {0, 0, 0}};
            Capsule lss; float dir[3]; SweepHit hit; unsigned short fl = strtoul(tok[19], 0, 16);
            memset(&hit, 0, sizeof hit);
            box.a = f(tok[1]); box.b = f(tok[2]); box.c = f(tok[3]);
            for (int i = 0; i < 4; i++) bp.q[i] = f(tok[4 + i]);
            for (int i = 0; i < 3; i++) { bp.p[i] = f(tok[8 + i]); cp.p[i] = lss.p0[i] = lss.p1[i] = f(tok[11 + i]); dir[i] = f(tok[15 + i]); }
            lss.r = cap.a;
            int r = sweep_box(&box, &bp, &cap, &cp, &lss, dir, f(tok[18]), &hit, &fl, 0.0f);
            printf("%d %08x %08x %08x %08x %08x %08x %08x  %.9g\n", r & 1, b(hit.dist), b(hit.pos[0]), b(hit.pos[1]), b(hit.pos[2]), b(hit.nrm[0]), b(hit.nrm[1]), b(hit.nrm[2]), hit.dist);
        } else if (!strcmp(tok[0], "hf") && n >= 17 && have_hf) {
            Geom cap = {2, f(tok[11]), 0, 0};
            Pose hp, cp = {{0, 0, 0, 1}, {0, 0, 0}};
            Capsule lss; float dir[3]; SweepHit hit; unsigned short fl = strtoul(tok[16], 0, 16);
            memset(&hit, 0, sizeof hit);
            for (int i = 0; i < 4; i++) hp.q[i] = f(tok[1 + i]);
            for (int i = 0; i < 3; i++) { hp.p[i] = f(tok[5 + i]); cp.p[i] = lss.p0[i] = lss.p1[i] = f(tok[8 + i]); dir[i] = f(tok[12 + i]); }
            lss.r = cap.a;
            int r = sweep_hf((const Geom*)hf_geom, &hp, &cap, &cp, &lss, dir, f(tok[15]), &hit, &fl, 0.0f);
            unsigned face; memcpy(&face, hit.head + 0x10, 4);
            printf("%d %08x %08x %08x %08x %08x %08x %08x %u  %.9g\n", r & 1, b(hit.dist), b(hit.pos[0]), b(hit.pos[1]), b(hit.pos[2]), b(hit.nrm[0]), b(hit.nrm[1]), b(hit.nrm[2]), face, hit.dist);
        } else if (!strcmp(tok[0], "ef") && n >= 24) {
            ef_line(tok, base);
        } else {
            printf("? bad line\n");
        }
        fflush(stdout);
    }
    return 0;
}
