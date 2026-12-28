using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.boatpiece <tag> <prefab> <x> <y> <z> <ex> <ey> <ez> [block tag]` spawns an unparented piece at a world pose; a
    /// building block gets a fresh building id, or joins `block tag`'s.
    /// `rsf.boatwhy <station>` logs `[rsf-tap] boatwhy <condition> <value>` for everything `FinishBuilding` and
    /// `ValidBoat` ask, and each block's building.
    /// </summary>
    internal static class ScenarioBoatPieces
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("boatpiece", "<tag> <prefab> <x> <y> <z> <ex> <ey> <ez> [block tag]", Piece));
            add(cmd("boatwhy", "<station>", Why));
        }

        private static void Piece(ConsoleSystem.Arg arg)
        {
            float F(int i) => float.Parse(arg.GetString(i), CultureInfo.InvariantCulture);
            var e = GameManager.server.CreateEntity(arg.GetString(1), new Vector3(F(2), F(3), F(4)), Quaternion.Euler(F(5), F(6), F(7)));
            if (e == null) { arg.ReplyWith("rsf.boatpiece: no prefab " + arg.GetString(1)); return; }
            e.Spawn();
            if (e is BuildingBlock b)
                b.AttachToBuilding(Scenario.Find(arg.GetString(8)) is BuildingBlock with ? with.buildingID : BuildingManager.server.NewBuildingID());
            Scenario.Tags[arg.GetString(0)] = e;
            arg.ReplyWith($"rsf.boatpiece {arg.GetString(0)} = {e.net.ID.Value}");
        }

        private static void Say(string what, object value) => Debug.Log($"[rsf-tap] boatwhy {what} {value}");

        private static void Why(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is BoatBuildingStation s)) { arg.ReplyWith("rsf.boatwhy: no station " + arg.GetString(0)); return; }
            object Ask(string name, params object[] args) => AccessTools.Method(typeof(BoatBuildingStation), name).Invoke(s, args);
            var blocks = BoatBuildingStation.GetEntitiesInBuildArea<BoatBuildingBlock>(s.BuildArea, 134217728, true);
            var ents = s.GetDeployedEntities(1.5f);
            Say("FinishEditingEnabled", PlayerBoat.FinishEditingEnabled);
            Say("IsOnEditFinishCooldown", s.IsOnEditFinishCooldown());
            Say("IsOn", s.IsOn());
            foreach (var b in blocks)
                Say("block", $"{b.net.ID.Value} {b.ShortPrefabName} buildingID {b.buildingID} building {b.GetBuilding()?.ID.ToString() ?? "null"} at {b.transform.position}");
            foreach (var e in ents) Say("deployed", $"{e.net.ID.Value} {e.ShortPrefabName}");
            Say("IsSingularBuilding", Ask("IsSingularBuilding", blocks));
            Say("ValidateBoatBlocks", Ask("ValidateBoatBlocks", blocks));
            Say("ValidateBoatDeployables", Ask("ValidateBoatDeployables", ents));
            Say("HasRequiredItems", Ask("HasRequiredItems", blocks, ents));
            Say("HasPropulsion", Ask("HasPropulsion", ents));
            Items("RequiredItems", s, ents);
            Items("PropulsionItems", s, ents);
            Say("ValidBoat", Ask("ValidBoat", blocks, ents));
        }

        private static void Items(string field, BoatBuildingStation s, List<BaseEntity> ents)
        {
            var items = (IEnumerable<ItemDefinition>)AccessTools.Field(typeof(BoatBuildingStation), field).GetValue(s);
            Say(field, string.Join(" ", items.Select(i => $"{i.shortname}={s.HasRequiredItem(i, ents)}")));
        }
    }
}
