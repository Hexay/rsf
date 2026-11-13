// Native PhysX oracle: dlopens the install's UnityPlayer.so (Facepunch's "PhysX-Custom") and calls
// its own geometry functions by offset (build 26139947; find them again per build, docs/physics/PHYSICS.md
// § Native oracle). Build: cc -O1 -o out/unity-native/physx_oracle tools/unity-native/physx_oracle.c -ldl
// usage: physx_oracle [UnityPlayer.so] < lines (f32 as hex bits, one answer line each):
//   "cc c0p0 c0p1 c0r c1p0 c1p1 c1r dir length flags"  Gu::sweepCapsuleCapsule (xyz triples)
//   "rc origin dir p0 p1 r"                            Gu::intersectRayCapsule
//   "bx half q p origin r dir length flags"            sweepCapsule_BoxGeom, a sphere (q: xyzw)
//   "hf q p origin r dir length flags"                 sweepCapsule_HeightFieldGeom, a sphere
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
    int have_hf = argc > 3 && load_hf(argv[2], argv[3]);
    if (argc > 3 && !have_hf) { fprintf(stderr, "cannot load %s / %s\n", argv[2], argv[3]); return 1; }
    char line[4096];
    while (fgets(line, sizeof line, stdin)) {
        char* tok[64]; int n = 0;
        for (char* t = strtok(line, " \t\n"); t && n < 64; t = strtok(0, " \t\n")) tok[n++] = t;
        if (n == 0) continue;
        if (!strcmp(tok[0], "cc") && n >= 20) {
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
        } else {
            printf("? bad line\n");
        }
        fflush(stdout);
    }
    return 0;
}
