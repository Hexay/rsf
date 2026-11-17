using Network;
using Rsf.Standin;

/// Reject inside RsfHost's IOnUserApprove call hands the reason back to the server's
/// ConnectionAuth.OnNewConnection (RsfHost/Players.cs Approve); at any other time it kicks.
public partial class ConnectionAuth
{
    [System.ThreadStatic] public static Connection rsfApproving;
    [System.ThreadStatic] public static string rsfRejected;

    public static void Reject(Connection connection, string strReason, string strReasonPrivate = null)
    {
        if (connection == null) return;
        if (connection == rsfApproving)
        {
            rsfRejected ??= strReason ?? "";
            return;
        }
        Bridge.RunConsole(ConsoleSystem.BuildCommand("kick", connection.userid.ToString(), strReason));
    }
}
