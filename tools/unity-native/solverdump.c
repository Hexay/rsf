// Dumps PhysX 4.1 PGS solver input/output for the bodies near a target, from inside UnityPlayer (loaded by the tap,
// tools/tap CarShapesTap RSF_TAP_SOLVER_DUMP) or a car-spike run (LD_PRELOAD), so both sides diff row by row
// (research/vehicles/wheelcollider.md § Solver vs UnityPlayer). It swaps the SolverCoreGeneral vtable slots of
// solveV_Blocks and solveVParallelAndWriteBack for wrappers.
// Build: cc -O1 -fPIC -shared -o out/unity-native/solverdump.so tools/unity-native/solverdump.c -ldl -lpthread
// Env: RSFDUMP_OUT=<file>, RSFDUMP_LIB=<loaded object name substring, empty = the executable>,
//   RSFDUMP_SOLVEV / RSFDUMP_SOLVEP=<link-time hex address of the two methods>, RSFDUMP_ALL=1 (every dynamic body).
// Lines: `solve`, `hdr`, `desc`, `cons` (constraint bytes), `body` (PxSolverBody + PxSolverBodyData), `post`.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <link.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

#define BODY 32
#define BODYDATA 112
#define DESC 48

typedef void (*SolveV)(void*, void*);
typedef int (*SolveP)(void*, void*, void*, void*);

static FILE* out;
static SolveV orig_v;
static SolveP orig_p;
static uintptr_t obj_base;
static const char* obj_name;
static int found_obj, all_bodies;
#define MAXTARGET 16
static struct { char tag[32]; float p[3]; } targets[MAXTARGET];
static int ntargets;
static long seq;
static void* par_params;
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;

struct Params {
    uint32_t pos_iters, vel_iters;
    uint8_t* bodies;
    uint8_t* body_data;
    uint32_t body_count, body_offset;
    void* artics;
    uint32_t artic_count, pad0;
    uint8_t* descs;
    uint8_t* headers;
    uint32_t header_count, pad1;
    uint32_t* headers_per_partition;
    uint32_t partitions, pad2;
};

static void hex(const uint8_t* p, size_t n) {
    for (size_t i = 0; i < n; i += 4) fprintf(out, " %08x", *(const uint32_t*)(p + i));
}

// The target a dynamic body's centre of mass lies within 0.5 m of, as its tag; NULL when none.
static const char* near(const uint8_t* data) {
    float inv_mass;
    memcpy(&inv_mass, data + 12, 4);
    if (inv_mass == 0.0f) return NULL;
    if (all_bodies) return "all";
    float p[3];
    memcpy(p, data + 96, 12);
    for (int t = 0; t < ntargets; t++) {
        float d = 0;
        for (int k = 0; k < 3; k++) d += (p[k] - targets[t].p[k]) * (p[k] - targets[t].p[k]);
        if (d < 0.25f) return targets[t].tag;
    }
    return NULL;
}

// The matched bodies' PxSolverBody pointers from dump_pre, for their post-solve state.
#define MAXSEEN 64
static const uint8_t* seen[MAXSEEN];
static uint32_t seen_idx[MAXSEEN];
static int nseen;

static void remember(const uint8_t* body, uint32_t idx) {
    for (int i = 0; i < nseen; i++) if (seen[i] == body) return;
    if (nseen < MAXSEEN) { seen[nseen] = body; seen_idx[nseen++] = idx; }
}

// Each desc touching a matched body, its header, its constraint bytes, and the matched bodies (pre-solve).
static int dump_pre(const struct Params* p, const char* path) {
    int any = 0;
    for (uint32_t h = 0; h < p->header_count; h++) {
        const uint8_t* hd = p->headers + 8 * h;
        uint32_t start = *(const uint32_t*)hd;
        uint16_t stride = *(const uint16_t*)(hd + 4), type = *(const uint16_t*)(hd + 6);
        for (uint32_t j = start; j < start + stride; j++) {
            const uint8_t* d = p->descs + DESC * (size_t)j;
            uint32_t ia = *(const uint32_t*)(d + 20), ib = *(const uint32_t*)(d + 24);
            if (!near(p->body_data + BODYDATA * (size_t)ia) && !near(p->body_data + BODYDATA * (size_t)ib)) continue;
            if (!any) {
                fprintf(out, "solve %ld path %s pos %u vel %u bodies %u offset %u headers %u parts %u\n", seq, path,
                    p->pos_iters, p->vel_iters, p->body_count, p->body_offset, p->header_count, p->partitions);
                any = 1;
            }
            uint16_t wb = *(const uint16_t*)(d + 28), len16 = *(const uint16_t*)(d + 30);
            fprintf(out, "hdr %u start %u stride %u type %u\n", h, start, stride, type);
            fprintf(out, "desc %u a %u b %u links %04x %04x wb %u len %u\n", j, ia, ib, *(const uint16_t*)(d + 16), *(const uint16_t*)(d + 18), wb, len16);
            const uint8_t* c = *(uint8_t* const*)(d + 32);
            fprintf(out, "cons %u", j);
            if (c) hex(c, (size_t)len16 * 16);
            fputc('\n', out);
            for (int s = 0; s < 2; s++) {
                uint32_t idx = s ? ib : ia;
                const uint8_t* body = *(uint8_t* const*)(d + 8 * s);
                const char* who = near(p->body_data + BODYDATA * (size_t)idx);
                if (who) remember(body, idx);
                fprintf(out, "body %u car %s", idx, who ? who : "-");
                hex(body, BODY);
                fprintf(out, " data");
                hex(p->body_data + BODYDATA * (size_t)idx, BODYDATA);
                fputc('\n', out);
            }
        }
    }
    return any;
}

static void dump_post(void) {
    for (int i = 0; i < nseen; i++) {
        fprintf(out, "post %u", seen_idx[i]);
        hex(seen[i], BODY);
        fputc('\n', out);
    }
}

static void wrap_v(void* self, void* params) {
    pthread_mutex_lock(&mu);
    nseen = 0;
    int any = out && dump_pre(params, "seq");
    pthread_mutex_unlock(&mu);
    orig_v(self, params);
    if (any) {
        pthread_mutex_lock(&mu);
        dump_post();
        fflush(out);
        pthread_mutex_unlock(&mu);
    }
    __atomic_add_fetch(&seq, 1, __ATOMIC_RELAXED);
}

// Parallel: every worker enters with the same params; the first one dumps the inputs, no post (others still run).
static int wrap_p(void* self, void* params, void* z, void* dv) {
    pthread_mutex_lock(&mu);
    if (out && par_params != params) {
        par_params = params;
        if (dump_pre(params, "par")) fflush(out);
    }
    pthread_mutex_unlock(&mu);
    return orig_p(self, params, z, dv);
}

static int find_obj(struct dl_phdr_info* info, size_t size, void* data) {
    (void)size; (void)data;
    const char* n = info->dlpi_name ? info->dlpi_name : "";
    if (found_obj) return 0;
    if ((!*obj_name && !*n) || (*obj_name && strstr(n, obj_name))) {
        obj_base = info->dlpi_addr;
        found_obj = 1;
        for (int i = 0; i < info->dlpi_phnum; i++) {
            const ElfW(Phdr)* ph = &info->dlpi_phdr[i];
            if (ph->p_type != PT_LOAD || !(ph->p_flags & PF_W)) continue;
            uintptr_t lo = obj_base + ph->p_vaddr, hi = lo + ph->p_memsz;
            uintptr_t* data_lo = (uintptr_t*)((lo + 7) & ~(uintptr_t)7);
            void (*cb)(uintptr_t*, uintptr_t*) = *(void (**)(uintptr_t*, uintptr_t*))data;
            if (cb) cb(data_lo, (uintptr_t*)hi);
        }
    }
    return 0;
}

static uintptr_t want_v, want_p;
static int slots;

static void patch_range(uintptr_t* lo, uintptr_t* hi) {
    for (uintptr_t* q = lo; q < hi; q++) {
        if (*q != want_v && *q != want_p) continue;
        uintptr_t page = (uintptr_t)q & ~(uintptr_t)0xfff;
        mprotect((void*)page, 0x2000, PROT_READ | PROT_WRITE);
        if (*q == want_v) { orig_v = (SolveV)*q; *q = (uintptr_t)wrap_v; }
        else { orig_p = (SolveP)*q; *q = (uintptr_t)wrap_p; }
        slots++;
    }
}

int rsfdump_install(void) {
    const char* path = getenv("RSFDUMP_OUT");
    const char* v = getenv("RSFDUMP_SOLVEV");
    const char* pp = getenv("RSFDUMP_SOLVEP");
    if (!path || !v || !pp) return -1;
    obj_name = getenv("RSFDUMP_LIB") ? getenv("RSFDUMP_LIB") : "";
    all_bodies = getenv("RSFDUMP_ALL") && !strcmp(getenv("RSFDUMP_ALL"), "1");
    out = fopen(path, "w");
    if (!out) return -2;
    // the base is only known inside the walk: resolve want_* there through a two-pass walk
    void (*cb)(uintptr_t*, uintptr_t*) = NULL;
    found_obj = 0;
    dl_iterate_phdr(find_obj, &cb);
    if (!found_obj) return -3;
    want_v = obj_base + strtoull(v, NULL, 16);
    want_p = obj_base + strtoull(pp, NULL, 16);
    cb = patch_range;
    found_obj = 0;
    dl_iterate_phdr(find_obj, &cb);
    fprintf(out, "install base %#lx slots %d\n", (unsigned long)obj_base, slots);
    fflush(out);
    return slots;
}

// Sets (or moves) the target named `t`: a body's world centre of mass, e.g. a car's at its VehicleFixedUpdate.
void rsfdump_target(const char* t, float x, float y, float z) {
    pthread_mutex_lock(&mu);
    int i = 0;
    while (i < ntargets && strcmp(targets[i].tag, t)) i++;
    if (i < MAXTARGET) {
        snprintf(targets[i].tag, sizeof targets[i].tag, "%s", t);
        targets[i].p[0] = x; targets[i].p[1] = y; targets[i].p[2] = z;
        if (i == ntargets) ntargets++;
    }
    pthread_mutex_unlock(&mu);
}

// Marks the frame the following solves belong to.
void rsfdump_mark(const char* m) {
    pthread_mutex_lock(&mu);
    if (out) fprintf(out, "mark %s\n", m);
    pthread_mutex_unlock(&mu);
}

__attribute__((constructor)) static void auto_install(void) {
    if (getenv("RSFDUMP_AUTO") && !strcmp(getenv("RSFDUMP_AUTO"), "1")) rsfdump_install();
}
