// A convex MeshCollider's hull cooked by PhysX 4.1.2 and read back raw (Gu::ConvexHullData + getMassInformation):
// what tools/truth ConvexHullDump reads from vanilla's cooked mesh, for `convex-cook` to compare bit for bit.
#include "shim.h"
#include <cstring>
#include "GuBigConvexData.h"
#include "GuConvexMesh.h"

using namespace physx;

extern "C" {

struct RsfConvexCfg {
    uint32_t convex_flags;  // PxConvexFlags; eCOMPUTE_CONVEX is always added
    uint32_t vertex_limit;
    uint32_t gauss_map_limit;
    uint32_t build_gpu_data;
    uint32_t cooking_type;  // PxConvexMeshCookingType
    float plane_tolerance;
    float area_test_epsilon;
};

struct RsfConvexInfo {
    uint32_t nb_verts;
    uint32_t nb_polys;
    uint32_t nb_edges;  // raw mNbEdges word (bit 15: GRB data)
    uint32_t nb_index;  // vertexData8 bytes: the polygons' vertex counts summed
    float aabb[6];      // CenterExtents
    float hull_com[3];  // mCenterOfMass
    float mass;         // getMassInformation
    float inertia[9];
    float mass_com[3];
    float internal[4];  // mInternal radius, extents
};

static void describe(PxConvexMesh* cm, RsfConvexInfo* info);

void* rsfpx_convex_cook(RsfWorld* w, const float* verts, uint32_t nverts, const RsfConvexCfg* cfg, RsfConvexInfo* info) {
    PxCookingParams p = w->cooking->getParams();
    p.planeTolerance = cfg->plane_tolerance;
    p.areaTestEpsilon = cfg->area_test_epsilon;
    p.gaussMapLimit = cfg->gauss_map_limit;
    p.buildGPUData = cfg->build_gpu_data != 0;
    p.convexMeshCookingType = PxConvexMeshCookingType::Enum(cfg->cooking_type);
    w->cooking->setParams(p);
    PxConvexMeshDesc d;
    d.points.count = nverts;
    d.points.stride = sizeof(float) * 3;
    d.points.data = verts;
    d.flags = PxConvexFlags(PxU16(cfg->convex_flags)) | PxConvexFlag::eCOMPUTE_CONVEX;
    d.vertexLimit = PxU16(cfg->vertex_limit);
    // PhysX 4.1.2 writes the result unchecked on a zero-area hull: a null pointer segfaults.
    PxConvexMeshCookingResult::Enum result;
    PxConvexMesh* cm = w->cooking->createConvexMesh(d, w->physics->getPhysicsInsertionCallback(), &result);
    if (cm) describe(cm, info);
    return cm;
}

// A cooked stream (Mesh.m_BakedConvexCollisionMesh), as Unity loads one.
void* rsfpx_convex_load(RsfWorld* w, const uint8_t* bytes, uint32_t n, RsfConvexInfo* info) {
    PxDefaultMemoryInputData in(const_cast<PxU8*>(bytes), n);
    PxConvexMesh* cm = w->physics->createConvexMesh(in);
    if (cm) describe(cm, info);
    return cm;
}

static void describe(PxConvexMesh* cm, RsfConvexInfo* info) {
    const Gu::ConvexHullData& h = static_cast<Gu::ConvexMesh*>(cm)->getHull();
    info->nb_verts = h.mNbHullVertices;
    info->nb_polys = h.mNbPolygons;
    info->nb_edges = PxU16(h.mNbEdges);
    info->nb_index = 0;
    for (PxU32 i = 0; i < h.mNbPolygons; i++) info->nb_index += h.mPolygons[i].mNbVerts;
    std::memcpy(info->aabb, &h.mAABB, 24);
    std::memcpy(info->hull_com, &h.mCenterOfMass, 12);
    std::memcpy(info->internal, &h.mInternal, 16);
    PxMat33 it;
    PxVec3 com;
    cm->getMassInformation(info->mass, it, com);
    std::memcpy(info->inertia, &it, 36);
    std::memcpy(info->mass_com, &com, 12);
}

// verts: nb_verts * 3; polys: nb_polys * 5 words (plane xyzw, then vref8 | nbVerts << 16 | minIndex << 24, as in
// memory); index: nb_index bytes.
void rsfpx_convex_copy(void* mesh, float* verts, uint32_t* polys, uint8_t* index) {
    const Gu::ConvexHullData& h = static_cast<Gu::ConvexMesh*>(static_cast<PxConvexMesh*>(mesh))->getHull();
    std::memcpy(verts, h.getHullVertices(), size_t(h.mNbHullVertices) * 12);
    std::memcpy(polys, h.mPolygons, size_t(h.mNbPolygons) * 20);
    PxU32 n = 0;
    for (PxU32 i = 0; i < h.mNbPolygons; i++) n += h.mPolygons[i].mNbVerts;
    std::memcpy(index, h.getVertexData8(), n);
}

// BigConvexRawData's sizes: subdiv, neighbours; 0 for a hull PhysX searches vertex by vertex.
uint32_t rsfpx_convex_tables(void* mesh, uint32_t* adjacent) {
    const Gu::BigConvexRawData* b = static_cast<Gu::ConvexMesh*>(static_cast<PxConvexMesh*>(mesh))->getHull().mBigConvexRawData;
    *adjacent = b ? b->mNbAdjVerts : 0;
    return b ? b->mSubdiv : 0;
}

// samples: 6 * subdiv^2 (the nearest half); valencies: nb_verts * (count, offset); adjacent: as rsfpx_convex_tables says.
void rsfpx_convex_copy_tables(void* mesh, uint8_t* samples, uint16_t* valencies, uint8_t* adjacent) {
    const Gu::BigConvexRawData& b = *static_cast<Gu::ConvexMesh*>(static_cast<PxConvexMesh*>(mesh))->getHull().mBigConvexRawData;
    std::memcpy(samples, b.mSamples, size_t(6) * b.mSubdiv * b.mSubdiv);
    std::memcpy(valencies, b.mValencies, size_t(b.mNbVerts) * 4);
    std::memcpy(adjacent, b.mAdjacentVerts, b.mNbAdjVerts);
}

void rsfpx_convex_release(void* mesh) {
    static_cast<PxConvexMesh*>(mesh)->release();
}

}  // extern "C"
