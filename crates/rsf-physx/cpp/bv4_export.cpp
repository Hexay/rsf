// A triangle mesh cooked as Unity cooks a MeshCollider, its BV4 midphase exported: the tree's raw
// quantized nodes, dequantization coefficients, and the cooked (tree-ordered) triangles with their
// remap to input triangles. rsf-physics replays BV4's traversal order from this (`bv4-bake`).
#include "shim.h"
#include <cstring>
#define private public
#define protected public
#include "GuTriangleMeshBV4.h"
#undef private
#undef protected

using namespace physx;

extern "C" {

struct RsfBv4Info {
    uint32_t nb_nodes;   // BVDataPackedQ entries (16 bytes each)
    uint32_t init_data;
    float min_coeff[3];
    float max_coeff[3];
    uint32_t quantized;
    uint32_t nb_tris;
    uint32_t nb_verts;
};

// nullptr when cooking fails or the mesh is not BV4.
void* rsfpx_bv4_cook(RsfWorld* w, const float* verts, uint32_t nverts, const uint32_t* tris, uint32_t ntris, uint32_t cook_flags, RsfBv4Info* info) {
    PxTriangleMeshDesc d;
    d.points.count = nverts;
    d.points.stride = sizeof(float) * 3;
    d.points.data = verts;
    d.triangles.count = ntris;
    d.triangles.stride = sizeof(uint32_t) * 3;
    d.triangles.data = tris;
    w->cooking->setParams(rsfpx_cooking_params(cook_flags));
    PxTriangleMesh* tm = w->cooking->createTriangleMesh(d, w->physics->getPhysicsInsertionCallback());
    if (!tm) return nullptr;
    if (tm->getConcreteType() != PxConcreteType::eTRIANGLE_MESH_BVH34) {
        tm->release();
        return nullptr;
    }
    const Gu::BV4TriangleMesh* m = static_cast<const Gu::BV4TriangleMesh*>(static_cast<Gu::TriangleMesh*>(tm));
    const Gu::BV4Tree& t = m->mBV4Tree;
    info->nb_nodes = t.mNodes ? t.mNbNodes : 0;
    info->init_data = t.mInitData;
    for (int i = 0; i < 3; i++) {
        info->min_coeff[i] = (&t.mCenterOrMinCoeff.x)[i];
        info->max_coeff[i] = (&t.mExtentsOrMaxCoeff.x)[i];
    }
    info->quantized = t.mQuantized ? 1 : 0;
    info->nb_tris = m->mMeshInterface.mNbTris;
    info->nb_verts = m->mMeshInterface.mNbVerts;
    return tm;
}

// nodes: nb_nodes * 16 bytes; tris: nb_tris * 3; verts: nb_verts * 3; remap: nb_tris.
void rsfpx_bv4_copy(void* mesh, uint8_t* nodes, uint32_t* tris, float* verts, uint32_t* remap) {
    const Gu::BV4TriangleMesh* m = static_cast<const Gu::BV4TriangleMesh*>(static_cast<Gu::TriangleMesh*>(static_cast<PxTriangleMesh*>(mesh)));
    const Gu::BV4Tree& t = m->mBV4Tree;
    const Gu::SourceMesh& s = m->mMeshInterface;
    if (t.mNodes) std::memcpy(nodes, t.mNodes, size_t(t.mNbNodes) * 16);
    for (uint32_t i = 0; i < s.mNbTris; i++) {
        uint32_t a, b, c;
        Gu::getVertexReferences(a, b, c, i, s.mTriangles32, s.mTriangles16);
        tris[i * 3] = a; tris[i * 3 + 1] = b; tris[i * 3 + 2] = c;
    }
    std::memcpy(verts, s.mVerts, size_t(s.mNbVerts) * 12);
    const PxU32* r = m->getTrianglesRemap();
    for (uint32_t i = 0; i < s.mNbTris; i++) remap[i] = r ? r[i] : i;
}

void rsfpx_bv4_release(void* mesh) {
    static_cast<PxTriangleMesh*>(mesh)->release();
}

}  // extern "C"
