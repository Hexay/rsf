// "hr p origin dir length flags": raycast_heightField (0x2037300, registered at runtime by 0x2038860 into
// slot 6 of the raycast table 0x2249430) over load_hf's field, unrotated at p, one hit.
// Answer: hit distance point normal face.
typedef unsigned (*ray_hf_t)(const uint32_t*, const Pose*, const float*, const float*, float, const unsigned short*, unsigned, void*);

static void hr_line(char** tok, char* base) {
    Pose hp = {{0, 0, 0, 1}, {f(tok[1]), f(tok[2]), f(tok[3])}};
    float o[3], d[3];
    SweepHit hit;
    unsigned short fl = strtoul(tok[11], 0, 16);
    unsigned face;
    memset(&hit, 0, sizeof hit);
    for (int i = 0; i < 3; i++) { o[i] = f(tok[4 + i]); d[i] = f(tok[7 + i]); }
    unsigned r = ((ray_hf_t)(base + 0x2037300))(hf_geom, &hp, o, d, f(tok[10]), &fl, 1, &hit);
    memcpy(&face, hit.head + 0x10, 4);
    printf("%u %08x %08x %08x %08x %08x %08x %08x %u\n", r, b(hit.dist), b(hit.pos[0]), b(hit.pos[1]), b(hit.pos[2]), b(hit.nrm[0]), b(hit.nrm[1]), b(hit.nrm[2]), face);
}
