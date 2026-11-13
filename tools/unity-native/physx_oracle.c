// Native PhysX oracle: dlopens the install's UnityPlayer.so (Facepunch's "PhysX-Custom") and calls
// its own geometry functions by offset (build 26139947; find them again per build, docs/physics/PHYSICS.md
// § Native oracle). Build: cc -O1 -o out/unity-native/physx_oracle tools/unity-native/physx_oracle.c -ldl
// usage: physx_oracle [UnityPlayer.so] < lines (f32 as hex bits, one answer line each):
//   "cc c0p0 c0p1 c0r c1p0 c1p1 c1r dir length flags"  Gu::sweepCapsuleCapsule (xyz triples)
//   "rc origin dir p0 p1 r"                            Gu::intersectRayCapsule
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

typedef struct { float p0[3], p1[3], r; } Capsule;
typedef int (*sweep_cc_t)(const Capsule*, const Capsule*, const float*, float, float*, float*, float*, unsigned, unsigned short*);
typedef int (*ray_cap_t)(const float*, const float*, const float*, const float*, float, float*);

static float f(const char* s) { uint32_t u = strtoul(s, 0, 16); float x; memcpy(&x, &u, 4); return x; }
static uint32_t b(float x) { uint32_t u; memcpy(&u, &x, 4); return u; }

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
        } else {
            printf("? bad line\n");
        }
        fflush(stdout);
    }
    return 0;
}
