using System;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RidableHorse in the vehicle dump (docs/server/VEHICLES.md § Horses):
    /// ` r=currentGait:currentStamina:currentMaxStamina:throttleInput:steerInput:steerInputDownTime:sprintInputHoldTime:lastDuckTapTime:duckDoubleTapped:nextTerrainCheckTime:onIdealTerrain:nextGroundNormalCheckTime:nextAutoAvoidanceCheckTime:currentAvoidanceState:lastMovingTime:lastRoughTerrainTime:isStanding:nextStandTime:lastRiddenTime:wasSleeping:currentBreedIndex`
    /// then the body's side the world check pins:
    /// ` p=IsSleeping:|linearVelocity|:isGrounded:normalVariation:position.x:position.z:avoidanceSteeringInput:Dot(velocity, forward):|angularVelocity|:IsStandCollisionClear`.
    /// `rsf.breeds <horse>` logs `[rsf-tap] breed <i> <maxSpeed> <maxHealth> <maxStamina> <staminaDrain>`.
    /// </summary>
    internal static class ScenarioHorse
    {
        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => o == null ? null : AccessTools.Field(o.GetType(), name)?.GetValue(o);

        public static string State(RidableHorse r)
        {
            float G(string n) => F(r, n) is float x ? x : 0f;
            string Bo(string n) => (F(r, n) is bool x && x).ToString();
            int I(string n) => F(r, n) is Enum e ? Convert.ToInt32(e) : F(r, n) is int x ? x : 0;
            var rb = r.rigidBody;
            var v = rb == null ? Vector3.zero : rb.linearVelocity;
            var p = r.transform.position;
            return $"r={(int)r.currentGait}:{B(G("currentStamina"))}:{B(G("currentMaxStamina"))}:{B(G("throttleInput"))}:{B(G("steerInput"))}"
                + $":{B(G("steerInputDownTime"))}:{B(G("sprintInputHoldTime"))}:{B(G("lastDuckTapTime"))}:{Bo("duckDoubleTapped")}"
                + $":{B(G("nextTerrainCheckTime"))}:{Bo("onIdealTerrain")}:{B(G("nextGroundNormalCheckTime"))}:{B(G("nextAutoAvoidanceCheckTime"))}"
                + $":{I("currentAvoidanceState")}:{B(G("lastMovingTime"))}:{B(G("lastRoughTerrainTime"))}:{r.isStanding}:{B(G("nextStandTime"))}"
                + $":{B(G("lastRiddenTime"))}:{Bo("wasSleeping")}:{I("currentBreedIndex")}"
                + $" p={(rb != null && rb.IsSleeping())}:{B(v.magnitude)}:{r.isGrounded}:{B(r.normalVariation)}:{B(p.x)}:{B(p.z)}"
                + $":{I("avoidanceSteeringInput")}:{B(Vector3.Dot(v, r.transform.forward))}:{B(rb == null ? 0f : rb.angularVelocity.magnitude)}:{r.IsStandCollisionClear()}";
        }

        public static void Breeds(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is RidableHorse r)) { arg.ReplyWith("rsf.breeds: no horse " + arg.GetString(0)); return; }
            var breeds = F(r, "breeds") as HorseBreed[] ?? new HorseBreed[0];
            for (var i = 0; i < breeds.Length; i++)
                Debug.Log($"[rsf-tap] breed {i} {B(breeds[i].maxSpeed)} {B(breeds[i].maxHealth)} {B(breeds[i].maxStamina)} {B(breeds[i].staminaDrain)}");
            arg.ReplyWith($"rsf.breeds {breeds.Length}");
        }
    }
}
