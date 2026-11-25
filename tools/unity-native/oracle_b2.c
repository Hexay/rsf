// Included by physx_oracle.c. The BVHPruner's b2 tree (research/physics/query-order.md § BVHPruner): one
// native tree, allocating through a fake PxFoundation (the allocator getter 0x1e72910 reads the
// foundation pointer through GOT 0x222d998; its allocator object sits at +0x18, alloc slot 2, free slot 3).
//   "bn cap"        tree init 0x1f93280 (the old tree released first, 0x1f931c0)
//   "bc user box"   CreateProxy 0x1f94ba0 -> the proxy
//   "bd proxy"      DestroyProxy 0x1f94c30
//   "bm proxy box"  MoveProxy 0x1f94c80
//   "bh"            FNV-1a 64 over root count capacity proxies free (i32 LE) and the 40-byte nodes
//   "bq"            the header, then every node: index box(hex) c1 c2 parent height flags

static void* b2_alloc(void* self, size_t n, const char* t, const char* f, int l) {
    (void)self; (void)t; (void)f; (void)l;
    return aligned_alloc(16, (n + 15) & ~(size_t)15);
}
static void b2_free(void* self, void* p) { (void)self; free(p); }
static void* b2_alloc_vt[4] = {0, 0, (void*)b2_alloc, (void*)b2_free};
static struct { unsigned char pad[0x18]; void** vt; } b2_foundation = {{0}, b2_alloc_vt};
static unsigned char b2_tree[0x100] __attribute__((aligned(16)));
static int b2_ready;

typedef void (*b2_init_t)(void*, int);
typedef void (*b2_release_t)(void*);
typedef int (*b2_create_t)(void*, const float*, int);
typedef void (*b2_destroy_t)(void*, int);
typedef void (*b2_move_t)(void*, int, const float*);

static int b2_i32(int off) { int v; memcpy(&v, b2_tree + off, 4); return v; }
static unsigned char* b2_nodes(void) { unsigned char* p; memcpy(&p, b2_tree, 8); return p; }

static void b2_line(char** tok, int n, char* base) {
    static int installed;
    if (!installed) {
        void** var = *(void***)(base + 0x222d998);
        *var = &b2_foundation;
        installed = 1;
    }
    float box[6];
    if (!strcmp(tok[0], "bn") && n >= 2) {
        if (b2_ready) ((b2_release_t)(base + 0x1f931c0))(b2_tree);
        memset(b2_tree, 0, sizeof b2_tree);
        ((b2_init_t)(base + 0x1f93280))(b2_tree, atoi(tok[1]));
        b2_ready = 1;
        printf("ok\n");
    } else if (!b2_ready) {
        printf("? no tree\n");
    } else if (!strcmp(tok[0], "bc") && n >= 8) {
        for (int i = 0; i < 6; i++) box[i] = f(tok[2 + i]);
        printf("%d\n", ((b2_create_t)(base + 0x1f94ba0))(b2_tree, box, atoi(tok[1])));
    } else if (!strcmp(tok[0], "bd") && n >= 2) {
        ((b2_destroy_t)(base + 0x1f94c30))(b2_tree, atoi(tok[1]));
        printf("ok\n");
    } else if (!strcmp(tok[0], "bm") && n >= 8) {
        for (int i = 0; i < 6; i++) box[i] = f(tok[2 + i]);
        ((b2_move_t)(base + 0x1f94c80))(b2_tree, atoi(tok[1]), box);
        printf("ok\n");
    } else if (!strcmp(tok[0], "bh")) {
        uint64_t h = 0xcbf29ce484222325ull;
        unsigned char* nodes = b2_nodes();
        int cap = b2_i32(0x10);
        for (int off = 0x8; off < 0x1c; off++) h = (h ^ b2_tree[off]) * 0x100000001b3ull;
        for (long i = 0; i < (long)cap * 40; i++) h = (h ^ nodes[i]) * 0x100000001b3ull;
        printf("%016llx\n", (unsigned long long)h);
    } else if (!strcmp(tok[0], "bq")) {
        unsigned char* nodes = b2_nodes();
        int cap = b2_i32(0x10);
        printf("root %d count %d cap %d proxies %d free %d\n", b2_i32(0x8), b2_i32(0xc), cap, b2_i32(0x14), b2_i32(0x18));
        for (int i = 0; i < cap; i++) {
            unsigned char* p = nodes + 40 * i;
            uint32_t w[6]; int c[3]; unsigned short hf[2];
            memcpy(w, p, 24); memcpy(c, p + 24, 12); memcpy(hf, p + 36, 4);
            printf("%d %08x %08x %08x %08x %08x %08x %d %d %d %u %u\n", i, w[0], w[1], w[2], w[3], w[4], w[5], c[0], c[1], c[2], hf[0], hf[1]);
        }
        printf("end\n");
    } else {
        printf("? bad line\n");
    }
}
