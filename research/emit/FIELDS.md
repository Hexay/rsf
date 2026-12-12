# Emitted fields: registry entries

An emitted body reads or writes a vanilla field through `cx.<Type>__<field>()` (traits.rs). The bind
answers it from the `watch::Field` registry (`field_bind.rs`). This page says how each field gets its
entry, and who writes it.

## Sheets

`tools/emit-fields.py` (usage in its docstring) writes:

- `out/emit/fields/sheet.tsv`: one row per field the emitted set uses. The columns are `group`, `Type`,
  `field`, `rust type`, `kind`, `status`, `fns` (emitted fns using the field), `access` (r/w).
- `out/emit/fields/<group>/<Type>.md`: one file per type with `todo` fields. For each field it lists
  the emitted fns that use it and its vanilla writers. Beside each writer it gives our `/// port:` site
  and whether its body is emitted.

Rerun the tool after a registry change. A group is done when it has no `todo` rows and its emitted
fns log no `emit-unbound: field` skips.

## Kind: where the value comes from

| kind | meaning | entry |
|---|---|---|
| saved | a `Save` reads it | generated: `emit::fields::saved(w, e, "<Type>", &[proto path])` |
| constant | written only in ctor/cctor, and its value is in truth (entities/components.json) | generated: `emit::fields::constant(w, e, "<Type>", "<field>")` |
| convar | a `[ServerVar]` (`ConVar.*`, or written by ConsoleGen) | Core: our convar registry |
| cctor | a static initializer's value, not in truth | hand (the emitted `.cctor` holds the value) |
| ctor | a field initializer's value, not in truth | hand |
| asset | serialized, never written, missing from truth | an extractor gap: fix truth, then it is `constant` |
| runtime | written outside ctor/cctor | hand |

Generated entries live in `crates/rsf-server/src/emit/generated/field_paths.rs`. They are read-only
and type-guarded.

## Status

- `gen`: covered by field_paths.rs.
- `core`: covered by the Core binding.
- `bound`: an `emit/bind` fn answers it.
- `hand`: a registry entry for it exists already: a Field path of that name or
  `_components.<i>.<field>` (a `concat!` path), or a Static's full `Type.field`. Check that it reads
  this type.
- `obj`: an instance field of a plain class (not a `UnityEngine.Component` subclass). Its `this` is
  `H::Obj`, so reads come from the vector's `pre` (`bind/obj.rs`) and no registry entry serves it.
  Writes to it are Core's (`bind/obj.rs`), not a group's.
- `todo`: no entry yet. The sheet's `entry` column says where it goes (§ Entry).

## Owner group: who writes a hand entry

- A field used by exactly one agent group belongs to that group: `electricity`, `vehicles`, `ai`,
  `turrets_traps`, `doors_vending_signs`.
- A field used by two or more groups belongs to `shared`, and so does any field declared on a base
  type (BaseNetworkable, BaseEntity, BaseCombatEntity, BaseMountable, BasePlayer, BaseVehicle, Item,
  ItemContainer, PlayerInventory).
- A field no agent group uses belongs to `other`.

Each group writes only `crates/rsf-server/src/emit/fields/<group>.rs`.

## Entry

The `entry` column picks the home:

- `watch::Field`: an entity's or component's instance field, in the format below.
- `watch::Static`: a static, keyed by its full `Type.field`.
- `brain::vector`: state of a Gen2 brain part (Gen2 components, plus vector.rs `PARTS`). It lives
  behind `Excl`, which is `&mut`-only, so a `fn(&World)` reader can't reach it. Extend the owners'
  accessors instead: `animal/brain/vector.rs` `read`/`set` (a new part type goes in `PARTS`), and a
  same-shaped `npc/brain` accessor for sci2. The emit bind's `part_get`/`part_set` fall back to
  them by part type.

The `watch::Field` format:

```rust
/// field: <Type>.<field>
inventory::submit! {
    crate::watch::Field { path: "<field>", read: …, set: … }
}
```

- `path` is the bare vanilla field name.
- `read` returns `None` unless `e` is a `<Type>`, because lookup takes the first registration that
  reads `e`.
- Give a `set` when the sheet's access column has `w`.
- `shared.rs` lists unclaimed shared fields as `/// field:` markers. Move a field's marker onto its
  entry when you write it.
