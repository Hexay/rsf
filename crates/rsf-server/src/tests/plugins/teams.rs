//! Team hooks with the server's team as a `PlayerTeam` (FindPlayersTeam reads it too), and
//! CanMoveItem refusing a move with the proxy's item.

use bevy_ecs::entity::Entity;

use super::super::harness::Harness;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::item::moves::MAIN;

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
    let reply = teams(h, &format!("0 0 {user}"));
    assert!(reply.starts_with("1;move ") && reply.ends_with(" 5;"), "{reply}");
    crate::teams::console::run(h.sim.world_mut(), p, "leaveteam", "", false);
    assert_eq!(crate::teams::current_team(h.sim.world(), p), 0);
}
