//! `+rsf.plugins`: real Oxide in the server, three top-50 uMod plugins from out/modscan/src/oxide
//! (`tools/modscan/fetch.sh`; Vanish for Harmony routing) plus ours: a timer, a console command and
//! chat; the entity hooks (spawn, damage scaled or cancelled, a cancelled kill). The only test in this
//! binary that boots CoreCLR (one runtime per process). Skips without .NET, the built host
//! (`task plugins:build`; `RSF_PLUGIN_HOST` overrides the directory) or the fetched plugins.

mod harmony;
mod loot;
mod hooks;
mod items;
mod members;
mod player;
mod spawn;
mod teams;
mod world;

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, Payload};

use super::craft_fixture::lines;
use super::damage_fixture::player;
use super::harness::Harness;
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::player::Player;
use crate::entity::{NetIndex, NetId, Networkable};
use crate::math::Vec3;
use crate::testing::synthetic::BARREL;

const REAL: [&str; 3] = ["NoGiveNotices", "BGrade", "Vanish"];

const OURS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfTimer", "rsf", "1.0.0")]
    class RsfTimer : RustPlugin
    {
        void OnPlayerConnected(BasePlayer player) =>
            timer.Once(4f, () => player.ChatMessage("tick " + player.displayName));

        [ConsoleCommand("rsf.plugincount")]
        void Count(ConsoleSystem.Arg arg) => arg.ReplyWith(plugins.GetAll().Length.ToString());

        [ChatCommand("echo")]
        void Echo(BasePlayer player, string command, string[] args) => player.ChatMessage(string.Join(" ", args));
    }
}
"#;

/// Players take half damage, other entities none; the entity named by `rsf.keep` survives Kill.
const ENTITIES: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfEntities", "rsf", "1.0.0")]
    class RsfEntities : RustPlugin
    {
        int barrels;
        ulong keep;

        void OnEntitySpawned(BaseNetworkable entity)
        {
            if (entity.prefabID == 966676416) barrels++;
        }

        object OnEntityTakeDamage(BaseCombatEntity entity, HitInfo info)
        {
            if (!(entity is BasePlayer)) return true;
            for (var i = 0; i < info.damageTypes.types.Length; i++) info.damageTypes.types[i] *= 0.5f;
            return null;
        }

        object OnEntityKill(BaseNetworkable entity) => entity.net.ID.Value == keep ? (object)false : null;

        [ConsoleCommand("rsf.keep")]
        void Keep(ConsoleSystem.Arg arg) { keep = ulong.Parse(arg.GetString(0)); arg.ReplyWith("ok"); }

        [ConsoleCommand("rsf.barrels")]
        void Barrels(ConsoleSystem.Arg arg) => arg.ReplyWith(barrels.ToString());

        [ConsoleCommand("rsf.write")]
        void Write(ConsoleSystem.Arg arg)
        {
            var id = ulong.Parse(arg.GetString(0));
            foreach (var e in UnityEngine.Object.FindObjectsOfType<BaseCombatEntity>())
            {
                if (e.net.ID.Value != id) continue;
                e.transform.position = new UnityEngine.Vector3(30f, 12f, 4f);
                e.SetHealth(7f);
            }
            arg.ReplyWith("ok");
        }

        [ConsoleCommand("rsf.give")]
        void Give(ConsoleSystem.Arg arg)
        {
            try
            {
                BasePlayer.FindByID(ulong.Parse(arg.GetString(0))).GiveItem(ItemManager.CreateByName("wood", 100));
                arg.ReplyWith("ok");
            }
            catch (System.Exception e) { arg.ReplyWith(e.ToString()); }
        }

        [ConsoleCommand("rsf.sun")]
        void Sun(ConsoleSystem.Arg arg) => arg.ReplyWith(TOD_Sky.Instance.SunriseTime.ToString("R") + " " + UnityEngine.Time.time.ToString("R"));
    }
}
"#;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn host_dir() -> PathBuf {
    std::env::var_os("RSF_PLUGIN_HOST").map_or_else(|| repo().join(crate::plugins::DEFAULT_PLUGIN_HOST), PathBuf::from)
}

/// The Oxide root with the plugins, or why the test skips.
fn setup() -> Result<PathBuf, String> {
    let host = host_dir();
    if !rsf_plugins::available(&host) {
        return Err(format!("no .NET or no host in {}", host.display()));
    }
    let src = repo().join("out/modscan/src/oxide");
    // `<server>/oxide`, as vanilla's layout: HarmonyMods/ is its sibling.
    let root = std::env::temp_dir().join(format!("rsf-server-plugins-{}", std::process::id())).join("oxide");
    world::install_harmony_mod(&host, &root)?;
    let dir = root.join("plugins");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in REAL {
        let from = src.join(format!("{name}.cs"));
        std::fs::copy(&from, dir.join(format!("{name}.cs"))).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    std::fs::write(dir.join("RsfTimer.cs"), OURS).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfEntities.cs"), ENTITIES).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfHooks.cs"), hooks::HOOKS).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfHarmony.cs"), harmony::HARMONY).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfPlayer.cs"), player::PLAYER).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfTeams.cs"), teams::TEAMS).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfWorld.cs"), world::WORLD).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfMembers.cs"), members::MEMBERS).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfLoot.cs"), loot::LOOT).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfSpawn.cs"), spawn::SPAWN).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("RsfItems.cs"), items::ITEMS).map_err(|e| e.to_string())?;
    Ok(root)
}

fn chat(h: &mut Harness, line: &str) -> Vec<String> {
    lines(&h.send(1, ConsoleCommandC2S(format!("chat.say \"{line}\"")).encode().unwrap()))
}

fn run(h: &mut Harness, line: &str) -> Option<String> {
    crate::console::run_server(h.sim.world_mut(), line)
}

/// A loot barrel (`LootContainer`, 35 hp) spawned and initialised; its net id.
fn barrel(h: &mut Harness, x: f32) -> u64 {
    let w = h.sim.world_mut();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let e = crate::entity::spawn::spawn_prefab(w, BARREL, Vec3::new(x, 10.0, 0.0), Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, e);
    w.get::<Networkable>(e).unwrap().id.0
}

fn entity(h: &Harness, id: u64) -> Option<Entity> {
    h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn generic(amount: f32) -> HitInfo {
    let mut info = HitInfo { use_protection: false, ..Default::default() };
    info.damage_types.0[damage::GENERIC] = amount;
    info
}

#[test]
fn oxide_plugins_load_and_answer_console_chat_timers_and_entity_hooks() {
    let _ = tracing_subscriber::fmt().with_env_filter("warn,rsf_server::plugins=info").with_test_writer().try_init();
    let root = match setup() {
        Ok(r) => r,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let host = host_dir();
    // The building fixture's content: campfire, bags, locks, deployer, hemp, chair for spawn.rs.
    let content = super::building_fixture::content(&[]);
    let mut h = Harness::with_content(
        |c| {
            c.plugins.dir = Some(root.clone());
            c.plugins.host = host;
            c.truth = repo().join("out/truth/26139947");
        },
        content,
    );
    h.advance(Duration::from_millis(50));
    // out/ is shared between worktrees: a host of another branch's ABI is not ours to test.
    if let Some(e) = crate::plugins::boot_error(h.sim.world()).filter(|e| e.contains("ABI")) {
        return eprintln!("skipped: {e} (rebuild: task plugins:build)");
    }
    let join = h.join(1, 7);
    let mut p = super::gather::holding_rock(h);
    hooks::community_snapshot_on_join(&p, &join);

    // RustCore + the fourteen of the directory.
    assert_eq!(run(&mut p.h, "rsf.plugincount").as_deref(), Some("15"), "every plugin loaded (see the [plugins] log)");
    // Swings right after the rock is held, as tests/gather.rs does.
    hooks::gather_and_pickup(&mut p);
    let h = &mut p.h;

    assert_eq!(chat(h, "/echo a b"), [r#"chat.add "2" "0" "a b""#]);

    let mut ticks = Vec::new();
    for _ in 0..60 {
        ticks.extend(lines(&h.advance(Duration::from_millis(50))));
    }
    assert!(ticks.contains(&r#"chat.add "2" "0" "tick player7""#.to_owned()), "{ticks:?}");

    entity_hooks(h);
    write_back(h);
    hooks::cui(&mut p);
    hooks::group_rpc(&mut p);
    hooks::build(&mut p);
    harmony::vanish_teleport(&mut p.h);
    harmony::gates_and_query(&mut p.h);
    player::sync(&mut p.h);
    let me = player(&p.h, 1);
    teams::team_and_move(&mut p.h, me);
    world::physics(&mut p.h);
    let id = barrel(&mut p.h, 31.0);
    world::realm(&mut p.h, id);
    world::spawn(&mut p.h);
    world::outbound(&mut p.h);
    world::harmony_mod(&mut p.h);
    members::spawn_override(&mut p.h);
    members::calls(&mut p.h, me);
    let user = p.h.sim.world().get::<Player>(me).unwrap().userid;
    members::held_and_input(&mut p.h, user);
    loot::fill(&mut p.h);
    spawn::calls(&mut p.h);
    spawn::hooks(&mut p.h);
    items::hooks(&mut p.h);
    spawn::die_and_respawn(&mut p.h);
    let _ = std::fs::remove_dir_all(root.parent().unwrap_or(Path::new(&root)));
}

/// Plugin writes to proxies reach the server; TOD sunrise and Time.time come from it.
fn write_back(h: &mut Harness) {
    let id = barrel(h, 28.0);
    assert_eq!(run(h, &format!("rsf.write {id}")).as_deref(), Some("ok"));
    let e = entity(h, id).unwrap();
    let w = h.sim.world();
    assert_eq!(w.get::<crate::entity::Transform>(e).unwrap().position, Vec3::new(30.0, 12.0, 4.0));
    assert_eq!(crate::combat::state::health(w, e), 7.0);

    let user = h.sim.world().get::<Player>(player(h, 1)).unwrap().userid;
    assert_eq!(run(h, &format!("rsf.give {user}")).as_deref(), Some("ok"));
    let out = lines(&h.advance(Duration::from_millis(50)));
    assert!(out.iter().any(|l| l.starts_with(r#"note.inv "-151838493" "100""#)), "{out:?}");

    let reply = run(h, "rsf.sun").unwrap();
    let Some((sunrise, time)) = reply.split_once(' ') else { panic!("rsf.sun: {reply}") };
    let w = h.sim.world();
    // The harness has no sky clock: the proxy keeps 7 (with one, the server's `sun_times`).
    let want = match (w.get_resource::<crate::metabolism::tod::TodClock>(), w.get_resource::<crate::metabolism::sun::Sky>()) {
        (Some(c), Some(sky)) => crate::metabolism::sun::sun_times(sky, c.cycle.date(), c.cycle.hour).0,
        _ => 7.0,
    };
    assert!((sunrise.parse::<f32>().unwrap() - want).abs() < 0.01, "{reply} vs {want}");
    assert!(time.parse::<f32>().unwrap() > 0.0, "{reply}");
}

fn entity_hooks(h: &mut Harness) {
    let before: u32 = run(h, "rsf.barrels").unwrap().parse().unwrap();
    let (kept, killed) = (barrel(h, 20.0), barrel(h, 24.0));
    assert_eq!(run(h, "rsf.barrels"), Some((before + 2).to_string()), "OnEntitySpawned per barrel");

    let e = entity(h, kept).unwrap();
    let w = h.sim.world_mut();
    let hp = crate::combat::state::health(w, e);
    crate::combat::structure::hurt(w, e, &mut generic(10.0));
    assert_eq!(crate::combat::state::health(w, e), hp, "OnEntityTakeDamage cancelled the barrel's");

    let p = player(h, 1);
    let w = h.sim.world_mut();
    let hp = w.get::<Player>(p).unwrap().health;
    let mut info = generic(10.0);
    crate::combat::player::hurt(w, p, &mut info);
    assert_eq!(info.damage_types.0[damage::GENERIC], 5.0, "the plugin's scaled damage is what Hurt used");
    assert_eq!(w.get::<Player>(p).unwrap().health, hp - 5.0, "OnEntityTakeDamage halved the player's");

    assert_eq!(run(h, &format!("rsf.keep {kept}")).as_deref(), Some("ok"));
    for id in [kept, killed] {
        let e = entity(h, id).unwrap();
        crate::entity::kill::kill(h.sim.world_mut(), e);
    }
    assert!(entity(h, kept).is_some(), "OnEntityKill cancelled its kill");
    assert!(entity(h, killed).is_none());
    h.advance(Duration::from_millis(50));
}
