using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// horse.json: RidableHorse's <c>breeds</c> in index order (the save's <c>horse.breedIndex</c>),
    /// each HorseBreed's fields; <c>MaxHealth = StartHealth × breed.maxHealth</c> (ApplyBreedInternal).
    /// </summary>
    internal static class HorseDump
    {
        private const string Prefab = "assets/content/vehicles/horse/ridablehorse.prefab";

        public static void Horse(Out o)
        {
            var horse = GameManager.server.FindPrefab(Prefab)?.GetComponent<RidableHorse>();
            if (horse == null)
            {
                o.Errors["horse"] = "no RidableHorse at " + Prefab;
                return;
            }
            var ser = new Ser(maxDepth: 2);
            var breeds = new List<object>();
            foreach (var b in horse.breeds) breeds.Add(b != null ? ser.Expand(b) : null);
            var root = Out.Obj();
            root["startHealth"] = horse.startHealth;
            root["breeds"] = breeds;
            o.Write("horse.json", root, breeds.Count);
        }
    }
}
