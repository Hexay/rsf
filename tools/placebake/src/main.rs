//! placebake: the placement attributes of every construction prefab that the truth dump's
//! `building.json` does not carry — SocketMods per socket, DeployVolumes, BuildingProximity,
//! DeployShell, Deployable and the root entity's layer/grounded — read from a build's bundles, as
//! `out/building/<build>/placement.json`. Format and use: docs/server/BUILDING.md.
//!
//! ```text
//! placebake --bundles <install>/Bundles --building out/truth/<build>/building.json --out FILE
//!     [--combat-out FILE]
//! placebake --bundles <install>/Bundles --entities out/truth/<build>/entities.json
//!     --weapons-out FILE [--corpses-out FILE]
//! placebake --bundles <install>/Bundles --extra <prefab,prefab,…> --out FILE
//! placebake --bundles <install>/Bundles --climate --out FILE
//! ```

mod climate;
mod combat;
mod corpses;
mod extra;
mod json;
mod walk;
mod weapons;

use std::path::PathBuf;
use std::process::ExitCode;

use rsf_assets::localization::Phrases;
use rsf_assets::{Library, Resolver, catalog};
use serde_json::{Value as Json, json};

use json::Cx;
use walk::{Node, Pose, subtree, walk};

const SOCKETS: &[&str] = &[
    "ConstructionSocket",
    "ConstructionSocket_Elevator",
    "CornerSocket",
    "NeighbourSocket",
    "Socket_BoatBuildingNetting",
    "Socket_Free",
    "Socket_Free_Snappable",
    "Socket_Specific",
    "Socket_Specific_Female",
    "Socket_Terrain",
    "StabilitySocket",
];

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("placebake: {e}");
            ExitCode::from(2)
        }
    }
}

fn flag(args: &[String], name: &str) -> Result<String, String> {
    let i = args
        .iter()
        .position(|a| a == name)
        .ok_or(format!("{name} is required"))?;
    args.get(i + 1)
        .cloned()
        .ok_or(format!("{name} needs a value"))
}

/// `--weapons-out FILE --entities <truth>/entities.json` alone: only the explosives bake.
fn run_weapons(args: &[String], bundles: &std::path::Path) -> Result<(), String> {
    let out = PathBuf::from(flag(args, "--weapons-out")?);
    let entities = flag(args, "--entities")?;
    let text = std::fs::read_to_string(&entities).map_err(|e| format!("{entities}: {e}"))?;
    let truth: Json = serde_json::from_str(&text).map_err(|e| format!("{entities}: {e}"))?;
    let lib = Library::open_dir(bundles).map_err(|e| format!("{}: {e}", bundles.display()))?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let phrases = Phrases::load_english(&res).map_err(|e| format!("English phrases: {e}"))?;
    let cx = Cx {
        res: &res,
        cat: &cat,
        phrases: &phrases,
    };
    let (prefabs, missing) = weapons::bake(&cx, &truth);
    let n = prefabs.as_array().map_or(0, Vec::len);
    let doc = json!({ "bundles": bundles.display().to_string(), "prefabs": prefabs });
    write(&out, &doc)?;
    if let Ok(path) = flag(args, "--corpses-out") {
        let corpses = corpses::bake(&cx, &truth);
        write(std::path::Path::new(&path), &json!({ "prefabs": corpses }))?;
        println!("placebake: {} corpse prefabs -> {path}", corpses.len());
    }
    println!(
        "placebake: {n} explosive prefabs, {} not in the bundles {missing:?} -> {}",
        missing.len(),
        out.display()
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bundles = PathBuf::from(flag(&args, "--bundles")?);
    if flag(&args, "--weapons-out").is_ok() {
        return run_weapons(&args, &bundles);
    }
    let out = PathBuf::from(flag(&args, "--out")?);
    let lib = Library::open_dir(&bundles).map_err(|e| format!("{}: {e}", bundles.display()))?;
    let res = Resolver::new(&lib);
    let cat = catalog::build(&res);
    let phrases = Phrases::load_english(&res).map_err(|e| format!("English phrases: {e}"))?;
    let cx = Cx {
        res: &res,
        cat: &cat,
        phrases: &phrases,
    };
    if args.iter().any(|a| a == "--climate") {
        write(&out, &climate::bake(&res)?)?;
        println!("placebake: climate -> {}", out.display());
        return Ok(());
    }
    if let Ok(list) = flag(&args, "--extra") {
        let doc = extra::run(&cx, &list);
        write(&out, &doc)?;
        println!("placebake: extra {} -> {}", doc["missing"], out.display());
        return Ok(());
    }
    let building = flag(&args, "--building")?;
    let text = std::fs::read_to_string(&building).map_err(|e| format!("{building}: {e}"))?;
    let truth: Json = serde_json::from_str(&text).map_err(|e| format!("{building}: {e}"))?;
    let combat_out = flag(&args, "--combat-out").ok().map(PathBuf::from);
    let mut prefabs = Vec::new();
    let mut combat_prefabs = Vec::new();
    let mut missing = Vec::new();
    let mut failed = Vec::new();
    for c in truth["constructions"].as_array().into_iter().flatten() {
        let path = c["$prefab"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let id = c["$prefabID"].as_u64().unwrap_or_default();
        let Some(root) = cat.find(&path) else {
            missing.push(path);
            continue;
        };
        match walk(&res, root) {
            Ok(nodes) => {
                if combat_out.is_some() {
                    combat_prefabs.extend(combat::prefab(&res, &path, id, &nodes));
                }
                prefabs.push(prefab(&cx, &path, id, &nodes));
            }
            // RectTransform-rooted UI prefabs (signs, frames) do not decode as a Transform.
            Err(e) => failed.push(format!("{path}: {e}")),
        }
    }
    let ground = ground_prefabs(&cx);
    let doc = json!({ "bundles": bundles.display().to_string(), "prefabs": prefabs, "ground": ground });
    write(&out, &doc)?;
    if let Some(path) = &combat_out {
        let (skeletons, armor, damage) = combat::assets(&res);
        let doc = json!({ "bundles": bundles.display().to_string(), "skeletons": skeletons,
                          "armor": armor, "damageProperties": damage, "prefabs": combat_prefabs });
        write(path, &doc)?;
        println!("placebake: {} combat prefabs -> {}", combat_prefabs.len(), path.display());
    }
    println!(
        "placebake: {} prefabs, {} not in the bundles {:?}, {} unreadable {:?} -> {}",
        prefabs.len(),
        missing.len(),
        missing,
        failed.len(),
        failed,
        out.display()
    );
    Ok(())
}

fn write(out: &std::path::Path, doc: &Json) -> Result<(), String> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let body = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    std::fs::write(out, body).map_err(|e| format!("{}: {e}", out.display()))
}

fn pose(p: &Pose) -> Json {
    json!({ "pos": p.pos, "rot": p.rot })
}

fn attr(cx: &Cx<'_, '_>, ty: &str, node: &Node<'_>, at: rsf_assets::Located<'_>) -> Json {
    let mut j = pose(&node.pose);
    j["local"] = pose(&node.local);
    j["type"] = json!(ty);
    j["fields"] = cx.fields(at);
    j
}

/// Non-construction prefabs whose `GroundWatch` the server runs (debris on a dead block's edge).
const GROUND_PREFIXES: &[&str] = &["assets/prefabs/debris/", "assets/prefabs/misc/item drop/"];

/// A prefab's `GroundWatch` components (root-space pose, fields, node scale) and whether it has
/// `DestroyOnGroundMissing`.
fn ground_watch(cx: &Cx<'_, '_>, nodes: &[Node<'_>]) -> (Vec<Json>, bool) {
    let mut watches = Vec::new();
    let mut destroy = false;
    for n in nodes {
        for (ty, at) in &n.behaviours {
            if ty == "GroundWatch" {
                let mut g = attr(cx, ty, n, *at);
                g["scale"] = json!(n.pose.scale);
                watches.push(g);
            }
            destroy |= ty == "DestroyOnGroundMissing";
        }
    }
    (watches, destroy)
}

/// `{path, groundWatch, destroyOnGroundMissing}` of every `GROUND_PREFIXES` prefab with a watch.
fn ground_prefabs(cx: &Cx<'_, '_>) -> Vec<Json> {
    let mut out = Vec::new();
    for (path, root) in &cx.cat.entries {
        if !GROUND_PREFIXES.iter().any(|p| path.starts_with(p)) {
            continue;
        }
        let Ok(nodes) = walk(cx.res, *root) else { continue };
        let (watches, destroy) = ground_watch(cx, &nodes);
        if !watches.is_empty() {
            out.push(json!({ "path": path, "groundWatch": watches, "destroyOnGroundMissing": destroy }));
        }
    }
    out
}

fn prefab(cx: &Cx<'_, '_>, path: &str, id: u64, nodes: &[Node<'_>]) -> Json {
    let mut sockets = Vec::new();
    let mut volumes = Vec::new();
    let mut proximities = Vec::new();
    let mut shell = Json::Null;
    let mut deployable = Json::Null;
    let mut entity = Json::Null;
    let (ground_watch, destroy_on_ground_missing) = ground_watch(cx, nodes);
    for (i, n) in nodes.iter().enumerate() {
        for (ty, at) in &n.behaviours {
            let ty = ty.as_str();
            if SOCKETS.contains(&ty) {
                let mut s = attr(cx, ty, n, *at);
                s["mods"] = json!(socket_mods(cx, nodes, i));
                sockets.push(s);
            } else if ty.starts_with("DeployVolume") {
                let mut v = attr(cx, ty, n, *at);
                if ty == "DeployVolumeRequireBoatBuildingVolume" {
                    v["fields"]["PointPositions"] = json!(walk::positions(nodes, &cx.transforms(*at, "Points")));
                }
                volumes.push(v);
            } else if ty == "BuildingProximity" {
                proximities.push(pose(&n.pose));
            } else if ty == "DeployShell" {
                shell = cx.fields(*at);
            } else if ty == "Deployable" {
                deployable = cx.fields(*at);
            } else if i == 0 && entity.is_null() {
                let f = cx.fields(*at);
                if f.get("prefabID").is_some() {
                    entity = json!({
                        "type": ty, "layer": n.layer, "grounded": f["grounded"], "bounds": f["bounds"],
                        "canBeDemolished": f["canBeDemolished"], "canNpcOpen": f["canNpcOpen"],
                        "canHandOpen": f["canHandOpen"], "isSecurityDoor": f["isSecurityDoor"],
                    });
                }
            }
        }
    }
    json!({
        "path": path, "prefabID": id, "entity": entity, "sockets": sockets, "volumes": volumes,
        "proximities": proximities, "shell": shell, "deployable": deployable,
        "groundWatch": ground_watch, "destroyOnGroundMissing": destroy_on_ground_missing,
    })
}

/// `Socket_Base.socketMods` (`GetComponentsInChildren<SocketMod>`), each with the index of the
/// `SocketMod_Grouping` on its parent GameObject (`SocketMod.SocketGrouping`), if any.
fn socket_mods(cx: &Cx<'_, '_>, nodes: &[Node<'_>], socket: usize) -> Vec<Json> {
    let mut mods: Vec<Json> = Vec::new();
    let mut grouping_at: Vec<(usize, usize)> = Vec::new();
    for j in subtree(nodes, socket) {
        let n = &nodes[j];
        for (ty, at) in &n.behaviours {
            if !ty.starts_with("SocketMod") {
                continue;
            }
            let mut m = attr(cx, ty, n, *at);
            let group = n
                .parent
                .and_then(|p| grouping_at.iter().find(|(node, _)| *node == p))
                .map(|(_, index)| *index);
            m["grouping"] = json!(group);
            if ty == "SocketMod_Grouping" {
                grouping_at.push((j, mods.len()));
            }
            mods.push(m);
        }
    }
    mods
}
