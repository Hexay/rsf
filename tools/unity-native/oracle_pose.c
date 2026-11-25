// Shape-pose lines of physx_oracle.c (#included there; f() and b() come from it).
//
// "rp cxyz nc {pxyz qxyzw sxyz}*nc nb {…}*nb": BoxCollider's shape pose in its body's frame (0xd65520) for a
// collider of center c whose transform chain is the nc levels and a body transform of the nb levels (each root
// first, one fake TransformHierarchy each: +0x18 the 48-byte pos/rot/scale nodes, +0x20 the parent indices).
// Answer: pxyz qxyzw, before setLocalPose's normalize. rsf-physics `pose-check` mirrors it.
typedef struct { float p[4], q[4], s[4]; } RpNode;
typedef struct { char pad[0x18]; RpNode* nodes; int* parents; } RpHier;
typedef struct { RpHier* h; int index; } RpAccess;
static RpNode rp_nodes[2][64] __attribute__((aligned(16)));
static int rp_parents[2][64];
static RpHier rp_hier[2];

static int rp_chain(char** tok, int* t, int n, int k, RpAccess* out) {
    int levels = atoi(tok[(*t)++]);
    if (levels < 1 || levels > 64 || *t + 10 * levels > n) return 0;
    for (int l = 0; l < levels; l++) {
        RpNode* node = &rp_nodes[k][l];
        memset(node, 0, sizeof *node);
        for (int i = 0; i < 3; i++) node->p[i] = f(tok[(*t)++]);
        for (int i = 0; i < 4; i++) node->q[i] = f(tok[(*t)++]);
        for (int i = 0; i < 3; i++) node->s[i] = f(tok[(*t)++]);
        rp_parents[k][l] = l - 1;
    }
    rp_hier[k].nodes = rp_nodes[k];
    rp_hier[k].parents = rp_parents[k];
    out->h = &rp_hier[k];
    out->index = levels - 1;
    return 1;
}

static void rp_line(char** tok, int n, char* base) {
    typedef void (*relpose_t)(void*, RpAccess*, RpAccess*, float*, float*);
    static unsigned char collider[0x80] __attribute__((aligned(16)));
    float pos[4] __attribute__((aligned(16))), rot[4] __attribute__((aligned(16)));
    int t = 1;
    memset(collider, 0, sizeof collider);
    float c[3];
    for (int i = 0; i < 3; i++) c[i] = f(tok[t++]);
    memcpy(collider + 0x64, c, 12);
    RpAccess col, body;
    if (!rp_chain(tok, &t, n, 0, &col) || !rp_chain(tok, &t, n, 1, &body)) { printf("? bad rp line\n"); return; }
    ((relpose_t)(base + 0xd65520))(collider, &body, &col, pos, rot);
    for (int i = 0; i < 3; i++) printf("%08x ", b(pos[i]));
    printf("%08x %08x %08x %08x\n", b(rot[0]), b(rot[1]), b(rot[2]), b(rot[3]));
}
