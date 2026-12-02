//! Team hooks with the server's team as a `PlayerTeam` (FindPlayersTeam reads it too), the
//! disband pair, and CanMoveItem refusing a move of the player's item and of a loot item.

use bevy_ecs::entity::Entity;

use super::super::harness::Harness;
use crate::entity::Transform;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::item::moves::MAIN;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;

pub(super) const TEAMS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfTeams", "rsf", "1.0.0")]
    class RsfTeams : RustPlugin
    {
        string seen = "";
        bool blockLeave, blockMove;

        void OnTeamCreated(BasePlayer player, RelationshipManager.PlayerTeam team) =>
            seen += $"created {team.teamLeader == player.userID} {team.members.Count};";

        object OnTeamLeave(RelationshipManager.PlayerTeam team, BasePlayer player) => blockLeave ? (object)false : null;

        void OnTeamDisband(RelationshipManager.PlayerTeam team) => seen += $"disband {team.members.Count};";

        void OnTeamDisbanded(RelationshipManager.PlayerTeam team) => seen += $"disbanded {team.teamID != 0};";

        object CanMoveItem(Item item, PlayerInventory inventory, ItemContainerId container, int slot, int amount, ItemMoveModifier modifier)
        {
            seen += $"move {item.info.shortname} {slot};";
            return blockMove ? (object)false : null;
        }

        [ConsoleCommand("rsf.teams")]
        void Teams(ConsoleSystem.Arg arg)
        {
            blockLeave = arg.GetString(0) == "1";
            blockMove = arg.GetString(1) == "1";
            var team = RelationshipManager.ServerInstance.FindPlayersTeam(ulong.Parse(arg.GetString(2)));
            arg.ReplyWith($"{team?.members.Count ?? 0};{seen}");
            seen = "";
        }
    }
}
"#;

fn teams(h: &mut Harness, args: &str) -> String {
    crate::console::run_server(h.sim.world_mut(), &format!("rsf.teams {args}")).unwrap_or_default()
}

pub(super) fn team_and_move(h: &mut Harness, p: Entity) {
    let user = h.sim.world().get::<Player>(p).unwrap().userid;
    assert_eq!(teams(h, &format!("1 1 {user}")), "0;");
    crate::teams::console::run(h.sim.world_mut(), p, "trycreateteam", "", true);
    assert_eq!(teams(h, &format!("1 1 {user}")), "1;created True 1;", "OnTeamCreated, then FindPlayersTeam");
    crate::teams::console::run(h.sim.world_mut(), p, "leaveteam", "", false);
    assert_ne!(crate::teams::current_team(h.sim.world(), p), 0, "OnTeamLeave kept the player in");

    let inv = h.sim.world().get::<PlayerInventory>(p).unwrap();
    let places = |inv: &PlayerInventory| -> Vec<(u64, i32)> {
        inv.containers.0.iter().flat_map(|c| c.items.iter().map(move |i| (c.uid, i.position))).collect()
    };
    let before = places(inv);
    let uid = inv.containers.0.iter().flat_map(|c| &c.items).next().expect("an item").uid;
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(inv.containers.0[MAIN].uid.to_le_bytes());
    args.push(5);
    args.extend(1u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    crate::entity::rpc_inventory::move_item(h.sim.world_mut(), p, &args).unwrap();
    assert_eq!(places(h.sim.world().get::<PlayerInventory>(p).unwrap()), before, "CanMoveItem refused the move");
    let reply = teams(h, &format!("0 1 {user}"));
    assert!(reply.starts_with("1;move ") && reply.ends_with(" 5;"), "{reply}");
    loot_move_refused(h, p);
    let reply = teams(h, &format!("0 0 {user}"));
    assert!(reply.starts_with("1;move ") && reply.ends_with(" 2;"), "CanMoveItem on a loot item: {reply}");
    crate::teams::console::run(h.sim.world_mut(), p, "leaveteam", "", false);
    assert_eq!(crate::teams::current_team(h.sim.world(), p), 0);
    assert_eq!(teams(h, &format!("0 0 {user}")), "0;disband 0;disbanded True;", "the last member out disbands");
}

/// A box (a copy of the player's main container under new uids) open in the loot panel: moving
/// its item out fires CanMoveItem, which refuses it.
fn loot_move_refused(h: &mut Harness, p: Entity) {
    let w = h.sim.world_mut();
    let mut c = w.get::<PlayerInventory>(p).unwrap().containers.0[MAIN].clone();
    c.uid += 1 << 40;
    for i in &mut c.items {
        i.uid += 1 << 40;
    }
    let (uid, to) = (c.items[0].uid, w.get::<PlayerInventory>(p).unwrap().containers.0[MAIN].uid);
    let at = *w.get::<Transform>(p).unwrap();
    let src = w.spawn((at, LootInventory(c.clone()))).id();
    w.entity_mut(p).insert(Looting { source: Some(src), send_at: None, containers: vec![rsf_server::loot::player_loot::LootRef::Inventory(src)] });
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(to.to_le_bytes());
    args.push(2);
    args.extend(0u32.to_le_bytes());
    args.extend(0i32.to_le_bytes());
    assert!(crate::loot::panel::move_from_loot(w, p, &args).unwrap());
    assert_eq!(w.get::<LootInventory>(src).unwrap().0, c, "the item stayed in the box");
    w.entity_mut(p).remove::<Looting>();
    w.despawn(src);
}
