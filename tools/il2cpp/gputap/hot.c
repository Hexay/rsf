/* gputap hot path (Frida CModule, TinyCC): constant-buffer shadow copies (always on) and, for
 * the armed frame, one log record per draw/dispatch read back through the context's getters.
 * Log format: tools/il2cpp/gputap/README.md § Raw log. */
#include <gum/guminterceptor.h>
#include <string.h>

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long long u64;
typedef void (*Fn1)(void *);
typedef void (*FnGetU32)(void *, u32 *);

#define SH_CAP 65536
#define SEEN_CAP 32768
#define PENDING 64
#define NSRV 64
#define NCB 14
/* NO_OVERWRITE maps of buffers above this are copied only while armed (ring buffers). */
#define SMALL_CB 65536

enum { K_SRV = 1, K_RTV, K_DSV, K_BLEND, K_DEPTH, K_RASTER, K_CBUF };
enum { T_DRAW = 1, T_CONTENT = 2 };

typedef struct { void *key; u8 *data; u32 cap, size, version, em_frame, em_version, pad; } Shadow;
typedef struct { void *res; u8 *data; u32 type, size; } Pending;
typedef struct { void *res; u32 type; u32 pad; void *out; } MapCall;
typedef struct { void *desc; void *init; void *out; } CreateCall;

/* CModule data is read-only once linked: every writable byte is JS-allocated and passed in as a
 * symbol. Field order mirrors VARS in agent.js. */
typedef struct {
  u64 armed; void *ctx; u8 *arena; u64 arena_cap, arena_used; u8 *log; u64 log_cap, log_used;
  u64 frame, seq, log_full, overflow, keep_n, keep_dropped;
} Vars;
extern volatile Vars gt;
extern Shadow gt_shadow[];
extern void *gt_seen[];
extern Pending gt_pend[];
extern void *gt_keep[];
extern u32 gt_keep_kind[];

static void **vt(void *o) { return *(void ***) o; }
static void release(void *o) { ((Fn1) vt(o)[2])(o); }
static u32 slot_of(void *p, u32 cap) { return (u32) (((u64) p >> 4) * 0x9E3779B97F4A7C15ull >> 40) & (cap - 1); }

static Shadow *shadow(void *key, int create) {
  u32 i = slot_of(key, SH_CAP);
  for (u32 n = 0; n < SH_CAP; n++, i = (i + 1) & (SH_CAP - 1)) {
    if (gt_shadow[i].key == key) return &gt_shadow[i];
    if (gt_shadow[i].key == 0) {
      if (!create) return 0;
      gt_shadow[i].key = key;
      return &gt_shadow[i];
    }
  }
  gt.overflow++;
  return 0;
}

static int ensure(Shadow *e, u32 size) {
  if (e->cap < size) {
    u64 at = (gt.arena_used + 15) & ~15ull;
    if (at + size > gt.arena_cap) { gt.overflow++; return 0; }
    e->data = gt.arena + at;
    e->cap = size;
    gt.arena_used = at + size;
  }
  e->size = size;
  return 1;
}

/* ByteWidth of a constant buffer, 0 for any other resource. */
static u32 cb_size(void *res) {
  u32 dim = 0, desc[6];
  ((FnGetU32) vt(res)[7])(res, &dim);
  if (dim != 1) return 0;
  ((FnGetU32) vt(res)[10])(res, desc);
  return (desc[2] & 4) ? desc[0] : 0;
}

static void shadow_write(void *res, u32 size, const u8 *src, u32 off, u32 len) {
  Shadow *e = shadow(res, 1);
  if (!e || !ensure(e, size) || off >= size) return;
  if (len > size - off) len = size - off;
  memcpy(e->data + off, src, len);
  e->version++;
}

static int ours(GumInvocationContext *ic) {
  return gt.ctx == 0 || gum_invocation_context_get_nth_argument(ic, 0) == gt.ctx;
}

/* ID3D11Device::CreateBuffer: a new constant buffer (possibly at a recycled address) starts
 * from its initial data. */
void create_enter(GumInvocationContext *ic) {
  CreateCall *c = GUM_IC_GET_INVOCATION_DATA(ic, CreateCall);
  c->desc = gum_invocation_context_get_nth_argument(ic, 1);
  c->init = gum_invocation_context_get_nth_argument(ic, 2);
  c->out = gum_invocation_context_get_nth_argument(ic, 3);
}

void create_leave(GumInvocationContext *ic) {
  CreateCall *c = GUM_IC_GET_INVOCATION_DATA(ic, CreateCall);
  u32 *d = (u32 *) c->desc;
  if ((u32) (u64) gum_invocation_context_get_return_value(ic) != 0 || !c->out || !d || !(d[2] & 4)) return;
  void *buf = *(void **) c->out;
  Shadow *e = buf ? shadow(buf, 1) : 0;
  if (!e || !ensure(e, d[0])) return;
  if (c->init) memcpy(e->data, *(void **) c->init, d[0]);
  else memset(e->data, 0, d[0]);
  e->version++;
}

void map_enter(GumInvocationContext *ic) {
  MapCall *m = GUM_IC_GET_INVOCATION_DATA(ic, MapCall);
  m->res = ours(ic) ? gum_invocation_context_get_nth_argument(ic, 1) : 0;
  m->type = (u32) (u64) gum_invocation_context_get_nth_argument(ic, 3);
  m->out = gum_invocation_context_get_nth_argument(ic, 5);
}

void map_leave(GumInvocationContext *ic) {
  MapCall *m = GUM_IC_GET_INVOCATION_DATA(ic, MapCall);
  /* D3D11_MAP_WRITE = 2, WRITE_DISCARD = 4, WRITE_NO_OVERWRITE = 5 */
  if (!m->res || !m->out || (m->type != 2 && m->type != 4 && m->type != 5)) return;
  if ((u32) (u64) gum_invocation_context_get_return_value(ic) != 0) return;
  u32 size = cb_size(m->res);
  if (!size || (m->type == 5 && size > SMALL_CB && !gt.armed)) return;
  for (int i = 0; i < PENDING; i++) {
    if (gt_pend[i].res == 0 || gt_pend[i].res == m->res) {
      gt_pend[i].res = m->res;
      gt_pend[i].data = *(u8 **) m->out;
      gt_pend[i].type = m->type;
      gt_pend[i].size = size;
      return;
    }
  }
  gt.overflow++;
}

void unmap_enter(GumInvocationContext *ic) {
  if (!ours(ic)) return;
  void *res = gum_invocation_context_get_nth_argument(ic, 1);
  for (int i = 0; i < PENDING; i++) {
    if (gt_pend[i].res == res) {
      if (gt_pend[i].data) shadow_write(res, gt_pend[i].size, gt_pend[i].data, 0, gt_pend[i].size);
      gt_pend[i].res = 0;
      return;
    }
  }
}

/* UpdateSubresource(ctx, dst, sub, box, src, ...); UpdateSubresource1 adds copy flags. */
void update_enter(GumInvocationContext *ic) {
  if (!ours(ic)) return;
  void *res = gum_invocation_context_get_nth_argument(ic, 1);
  u32 *box = (u32 *) gum_invocation_context_get_nth_argument(ic, 3);
  u8 *src = (u8 *) gum_invocation_context_get_nth_argument(ic, 4);
  u32 size = src ? cb_size(res) : 0;
  if (!size) return;
  if (box) shadow_write(res, size, src, box[0], box[3] - box[0]);
  else shadow_write(res, size, src, 0, size);
}

static void put(const void *p, u32 n) {
  if (gt.log_full || gt.log_used + n > gt.log_cap) { gt.log_full = 1; return; }
  memcpy(gt.log + gt.log_used, p, n);
  gt.log_used += n;
}
static void put32(u32 v) { put(&v, 4); }
static void put64(u64 v) { put(&v, 8); }

/* Keeps the getter's reference of an object first seen this frame (JS describes and releases
 * it at Present); later sightings release theirs. */
static void keep(void *o, u32 kind) {
  u32 i = slot_of(o, SEEN_CAP);
  for (u32 n = 0; n < SEEN_CAP; n++, i = (i + 1) & (SEEN_CAP - 1)) {
    if (gt_seen[i] == o) { release(o); return; }
    if (gt_seen[i] == 0) {
      gt_seen[i] = o;
      gt_keep[gt.keep_n] = o;
      gt_keep_kind[gt.keep_n++] = kind;
      return;
    }
  }
  gt.keep_dropped++;
  release(o);
}

/* Returns the version recorded for the draw's reference; ~0 = contents unknown (never written
 * since attach: JS reads it back at Present). */
static u32 emit_cb(void *buf, u32 first, u32 num) {
  Shadow *e = shadow(buf, 0);
  if (!e || !e->version) { keep(buf, K_CBUF); return 0xffffffffu; }
  u32 off = first * 16, len = num * 16;
  if (off >= e->size) off = len = 0;
  if (len > e->size - off) len = e->size - off;
  int whole = off == 0 && len == e->size;
  if (whole && e->em_frame == (u32) gt.frame && e->em_version == e->version) return e->version;
  if (whole) { e->em_frame = (u32) gt.frame; e->em_version = e->version; }
  put32(T_CONTENT); put32(len); put64((u64) buf); put32(e->version); put32(off);
  put(e->data + off, (len + 3) & ~3u);
  return e->version;
}

/* Getter vtable slots of ID3D11DeviceContext(1), per stage vs hs ds gs ps cs. */
static const int GET_SHADER[6] = {76, 98, 102, 82, 74, 107};
static const int GET_CB1[6] = {125, 126, 127, 128, 129, 130};
static const int GET_SRV[6] = {84, 97, 101, 87, 73, 105};

typedef void (*GetShaderFn)(void *, void **, void *, void *);
typedef void (*GetCb1Fn)(void *, u32, u32, void **, u32 *, u32 *);
typedef void (*GetViewsFn)(void *, u32, u32, void **);

static void record_stage(void *ctx, int st, u64 *shader) {
  void *s = 0;
  ((GetShaderFn) vt(ctx)[GET_SHADER[st]])(ctx, &s, 0, 0);
  *shader = (u64) s;
  if (!s) return;
  release(s);
  void *cb[NCB]; u32 first[NCB], num[NCB];
  void *srv[NSRV];
  memset(cb, 0, sizeof cb);
  memset(srv, 0, sizeof srv);
  ((GetCb1Fn) vt(ctx)[GET_CB1[st]])(ctx, 0, NCB, cb, first, num);
  ((GetViewsFn) vt(ctx)[GET_SRV[st]])(ctx, 0, NSRV, srv);
  for (u32 i = 0; i < NCB; i++) {
    if (!cb[i]) continue;
    u32 v = emit_cb(cb[i], first[i], num[i]);
    put32(0xC0 | st); put32(i); put64((u64) cb[i]); put32(v); put32(first[i]); put32(num[i]); put32(0);
    if (v != 0xffffffffu) release(cb[i]);
  }
  for (u32 i = 0; i < NSRV; i++) {
    if (!srv[i]) continue;
    put32(0x50 | st); put32(i); put64((u64) srv[i]);
    keep(srv[i], K_SRV);
  }
}

typedef void (*GetRtsFn)(void *, u32, void **, void **);
typedef void (*GetBlendFn)(void *, void **, float *, u32 *);
typedef void (*GetDepthFn)(void *, void **, u32 *);
typedef void (*GetRsFn)(void *, void **);

/* Draw/dispatch hook; listener data = call kind (0..6 draws, 7.. dispatches). */
void draw_enter(GumInvocationContext *ic) {
  if (!gt.armed || !ours(ic) || gt.log_full) return;
  void *ctx = gum_invocation_context_get_nth_argument(ic, 0);
  u32 kind = (u32) (u64) gum_invocation_context_get_listener_function_data(ic);
  u64 shaders[6] = {0, 0, 0, 0, 0, 0};
  u64 at = gt.log_used;
  put32(0); /* T_DRAW patched in last: a draw cut short by a full log reads as the end */
  put32((u32) gt.seq++); put32(kind);
  for (u32 i = 1; i <= 5; i++) put32((u32) (u64) gum_invocation_context_get_nth_argument(ic, i));
  u64 head = gt.log_used;
  for (int i = 0; i < 6 * 8 + 12 * 8 + 32; i += 4) put32(0);
  int first = kind >= 7 ? 5 : 0, last = kind >= 7 ? 5 : 4;
  for (int st = first; st <= last; st++) record_stage(ctx, st, &shaders[st]);
  void *rtv[8], *dsv = 0, *blend = 0, *depth = 0, *rs = 0;
  float factor[4] = {0, 0, 0, 0};
  u32 mask = 0, sref = 0;
  memset(rtv, 0, sizeof rtv);
  if (kind < 7) {
    ((GetRtsFn) vt(ctx)[89])(ctx, 8, rtv, &dsv);
    ((GetBlendFn) vt(ctx)[91])(ctx, &blend, factor, &mask);
    ((GetDepthFn) vt(ctx)[92])(ctx, &depth, &sref);
    ((GetRsFn) vt(ctx)[94])(ctx, &rs);
    for (int i = 0; i < 8; i++) if (rtv[i]) keep(rtv[i], K_RTV);
    if (dsv) keep(dsv, K_DSV);
    if (blend) keep(blend, K_BLEND);
    if (depth) keep(depth, K_DEPTH);
    if (rs) keep(rs, K_RASTER);
  }
  put32(0xE0); /* end of the draw's stage records */
  if (gt.log_full) return;
  u64 *p = (u64 *) (gt.log + head);
  for (int i = 0; i < 6; i++) p[i] = shaders[i];
  for (int i = 0; i < 8; i++) p[6 + i] = (u64) rtv[i];
  p[14] = (u64) dsv; p[15] = (u64) blend; p[16] = (u64) depth; p[17] = (u64) rs;
  u32 *q = (u32 *) (p + 18);
  memcpy(q, factor, 16); q[4] = mask; q[5] = sref;
  *(u32 *) (gt.log + at) = T_DRAW;
}

/* Starts an armed frame: clears the per-frame sets (JS sets gt.armed after). */
void gt_begin(void) {
  memset(gt_seen, 0, SEEN_CAP * sizeof(void *));
  gt.keep_n = gt.keep_dropped = 0;
  gt.log_used = 0;
  gt.log_full = 0;
  gt.seq = 0;
  gt.frame++;
}
