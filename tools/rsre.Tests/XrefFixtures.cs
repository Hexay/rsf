// Global-namespace stand-ins with the same full names as Facepunch's attributes, so Convars/Rpcs match them.
#pragma warning disable CS0414, CS0169, CS0649

public class ConsoleVar : System.Attribute
{
    public string? Name;
    public string? Help;
    public bool Saved;
}

public class ServerVar : ConsoleVar;

public class ClientVar : ConsoleVar;

public class Factory(string systemName) : System.Attribute
{
    public string Name = systemName;
}

public class BaseEntity
{
    public class RPC_Server : System.Attribute
    {
        public abstract class Conditional : System.Attribute;

        public class MaxDistance(float maxDist) : Conditional
        {
            public float Max = maxDist;
            public bool CheckParent { get; set; }
        }

        public class FromOwner : Conditional;
    }

    protected float _health;

    public float Health
    {
        get => _health;
        set => _health = value;
    }

    public void Hurt(float amount) => System.Array.ForEach(new[] { amount }, a => _health -= a);

    public void Hurt(float amount, bool silent) => _health -= amount;

    [RPC_Server, RPC_Server.MaxDistance(3f, CheckParent = true), RPC_Server.FromOwner]
    public void RPC_Pickup() => Hurt(1f);

    [RPC_Server]
    public void RPC_Unguarded() => Log("hello rsre");

    [RPC_Server, RPC_Server.FromOwner]
    public void ClientKeepConnectionAlive() { }

    // BasePlayer's dispatch constant for ClientKeepConnectionAlive in build 25902425.
    public bool OnRpcMessage(uint rpc) => rpc == 935768323u;

    public static void Log(string s) => System.Console.WriteLine(s);
}

public class BaseCombatEntity : BaseEntity
{
    public void Heal() => Health = 100f;
}

public class BasePlayer : BaseCombatEntity;

[Factory("server")]
public class ServerConvars
{
    [ServerVar(Help = "max players")]
    public static int maxplayers = 500;

    [ServerVar(Saved = true)]
    public static bool PvE = true;

    [ServerVar, ClientVar(Name = "Hostname")]
    public static string hostname = "rsre";

    [ServerVar]
    public static void Restart() { }
}
