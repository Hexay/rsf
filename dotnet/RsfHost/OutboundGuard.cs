using System.Net;

namespace RsfHost;

/// Backstop for plugins that use System.Net directly (WebClient, HttpClient) instead of the
/// OutboundHttp sink: proxy selection throws before any socket or DNS lookup. A request that sets
/// `Proxy = null` itself is not covered (docs/server/PLUGINS.md § Outbound HTTP).
static class OutboundGuard
{
    sealed class Refuse : IWebProxy
    {
        public ICredentials? Credentials { get; set; }
        public bool IsBypassed(Uri host) => false;
        public Uri GetProxy(Uri destination)
        {
            Host.Info($"outbound HTTP to {destination.Host} through System.Net: refused (outbound HTTP is off)");
            throw new WebException("outbound HTTP is off", WebExceptionStatus.ConnectFailure);
        }
    }

    public static void Install()
    {
        var refuse = new Refuse();
        System.Net.Http.HttpClient.DefaultProxy = refuse;
#pragma warning disable SYSLIB0014
        WebRequest.DefaultWebProxy = refuse;
#pragma warning restore SYSLIB0014
    }
}
