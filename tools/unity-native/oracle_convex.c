// "cr q p scale origin dir length flags np {plane xyzw}*np": raycast_convexMesh (slot 4 of the raycast table
// 0x2249430) over a fake ConvexMesh whose hull data (+0x20) holds only mNbPolygons (+0x47) and mPolygons (+0x48).
// Answer: hit distance point normal face.
static void cr_line(char** tok, int n, char* base) {
    static unsigned char geom[0x30] __attribute__((aligned(16)));
    static unsigned char mesh[0x80] __attribute__((aligned(16)));
    static uint32_t polys[5 * 256] __attribute__((aligned(16)));
    static Pose pose __attribute__((aligned(16)));
    int np = n > 19 ? atoi(tok[19]) : 0;
    if (np < 4 || np > 255 || n < 20 + 4 * np) { printf("? bad line\n"); return; }
    float scale[7] = {f(tok[8]), f(tok[9]), f(tok[10]), 0, 0, 0, 1}, o[3], d[3];
    int type = 4;
    void *mp = mesh, *pp = polys;
    memset(geom, 0, sizeof geom); memset(mesh, 0, sizeof mesh);
    memcpy(geom, &type, 4); memcpy(geom + 4, scale, 28); memcpy(geom + 0x20, &mp, 8);
    mesh[0x47] = (unsigned char)np; memcpy(mesh + 0x48, &pp, 8);
    for (int i = 0; i < np; i++) for (int k = 0; k < 4; k++) polys[5 * i + k] = strtoul(tok[20 + 4 * i + k], 0, 16);
    for (int i = 0; i < 4; i++) pose.q[i] = f(tok[1 + i]);
    for (int i = 0; i < 3; i++) { pose.p[i] = f(tok[5 + i]); o[i] = f(tok[11 + i]); d[i] = f(tok[14 + i]); }
    SweepHit hit;
    unsigned short fl = strtoul(tok[18], 0, 16);
    unsigned face;
    memset(&hit, 0, sizeof hit);
    ray_hf_t ray = *(ray_hf_t*)(base + 0x2249430 + 4 * 8);
    unsigned r = ray((const uint32_t*)geom, &pose, o, d, f(tok[17]), &fl, 1, &hit);
    memcpy(&face, hit.head + 0x10, 4);
    printf("%u %08x %08x %08x %08x %08x %08x %08x %u\n", r, b(hit.dist), b(hit.pos[0]), b(hit.pos[1]), b(hit.pos[2]), b(hit.nrm[0]), b(hit.nrm[1]), b(hit.nrm[2]), face);
}
