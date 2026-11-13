using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using Rsf.Standin;

// UnityWebRequest, WWWForm and AsyncOperation over Oxide.Core's OutboundHttp sink (docs/server/PLUGINS.md
// § Outbound HTTP): a sent request completes on a later tick as a connection error.
namespace UnityEngine
{
    public partial class AsyncOperation
    {
        internal bool rsfDone;
        Action<AsyncOperation> rsfCompleted;

        public bool isDone => rsfDone;
        public float progress => rsfDone ? 1f : 0f;
        public int priority { get; set; }
        public bool allowSceneActivation { get; set; } = true;

        public event Action<AsyncOperation> completed
        {
            add { if (rsfDone) value?.Invoke(this); else rsfCompleted += value; }
            remove => rsfCompleted -= value;
        }

        internal void RsfComplete()
        {
            rsfDone = true;
            rsfCompleted?.Invoke(this);
            rsfCompleted = null;
        }
    }

    public partial class WWWForm
    {
        readonly List<(string Name, byte[] Data)> rsfFields = new();

        public WWWForm() : base() { }
        public static Encoding DefaultEncoding => Encoding.ASCII;
        public Dictionary<string, string> headers => new() { ["Content-Type"] = "application/x-www-form-urlencoded" };
        public byte[] data => Encoding.ASCII.GetBytes(string.Join("&", rsfFields.Select(f =>
            Uri.EscapeDataString(f.Name) + "=" + Uri.EscapeDataString(Encoding.UTF8.GetString(f.Data)))));

        public void AddField(string fieldName, string value) => AddField(fieldName, value, Encoding.UTF8);
        public void AddField(string fieldName, string value, Encoding e) => rsfFields.Add((fieldName, e.GetBytes(value ?? "")));
        public void AddField(string fieldName, int i) => AddField(fieldName, i.ToString());
        public void AddBinaryData(string fieldName, byte[] contents) => rsfFields.Add((fieldName, contents ?? Array.Empty<byte>()));
        public void AddBinaryData(string fieldName, byte[] contents, string fileName) => AddBinaryData(fieldName, contents);
        public void AddBinaryData(string fieldName, byte[] contents, string fileName, string mimeType) => AddBinaryData(fieldName, contents);
    }
}

namespace UnityEngine.Networking
{
    public partial class UnityWebRequestAsyncOperation
    {
        public UnityWebRequestAsyncOperation() : base(default(Chain)) { }
        public UnityWebRequest webRequest { get; internal set; }
    }

    public partial class DownloadHandler
    {
        public bool isDone => true;
        public string error => null;
        public byte[] data => Array.Empty<byte>();
        public string text => string.Empty;
        public void Dispose() { }
    }

    public partial class DownloadHandlerBuffer
    {
        public DownloadHandlerBuffer() : base(default(Chain)) { }
        public static string GetContent(UnityWebRequest www) => string.Empty;
    }

    public partial class UploadHandlerRaw
    {
        public UploadHandlerRaw(byte[] data) : base(default(Chain)) { }
    }

    public partial class UnityWebRequest
    {
        readonly Dictionary<string, string> rsfHeaders = new(StringComparer.OrdinalIgnoreCase);
        UnityWebRequestAsyncOperation rsfOp;
        bool rsfFailed;

        public UnityWebRequest() : this((string)null, "GET", null, null) { }
        public UnityWebRequest(string url) : this(url, "GET", null, null) { }
        public UnityWebRequest(Uri uri) : this(uri?.OriginalString, "GET", null, null) { }
        public UnityWebRequest(string url, string method) : this(url, method, null, null) { }
        public UnityWebRequest(Uri uri, string method) : this(uri?.OriginalString, method, null, null) { }
        public UnityWebRequest(Uri uri, string method, DownloadHandler downloadHandler, UploadHandler uploadHandler)
            : this(uri?.OriginalString, method, downloadHandler, uploadHandler) { }
        public UnityWebRequest(string url, string method, DownloadHandler downloadHandler, UploadHandler uploadHandler)
        {
            this.url = url;
            this.method = method;
            this.downloadHandler = downloadHandler;
            this.uploadHandler = uploadHandler;
        }

        public string url { get; set; }
        public Uri uri { get => Uri.TryCreate(url, UriKind.Absolute, out var u) ? u : null; set => url = value?.OriginalString; }
        public string method { get; set; }
        public DownloadHandler downloadHandler { get; set; }
        public UploadHandler uploadHandler { get; set; }
        public CertificateHandler certificateHandler { get; set; }
        public int timeout { get; set; }
        public int redirectLimit { get; set; } = 32;
        public bool chunkedTransfer { get; set; }
        public bool useHttpContinue { get; set; } = true;
        public bool disposeDownloadHandlerOnDispose { get; set; } = true;
        public bool disposeUploadHandlerOnDispose { get; set; } = true;
        public bool disposeCertificateHandlerOnDispose { get; set; } = true;
        public bool isModifiable => rsfOp == null;
        public bool isDone => rsfOp?.rsfDone == true;
        public bool isNetworkError => rsfFailed;
        public bool isHttpError => false;
        public Result result => rsfFailed ? Result.ConnectionError : Result.InProgress;
        public string error => rsfFailed ? "Cannot connect to destination host" : null;
        public long responseCode => 0;
        public float downloadProgress => isDone ? 1f : 0f;
        public float uploadProgress => isDone ? 1f : 0f;
        public ulong downloadedBytes => 0;
        public ulong uploadedBytes => 0;

        public void SetRequestHeader(string name, string value) => rsfHeaders[name] = value;
        public string GetRequestHeader(string name) => rsfHeaders.TryGetValue(name, out var v) ? v : null;
        public string GetResponseHeader(string name) => null;
        public Dictionary<string, string> GetResponseHeaders() => null;
        public void Abort() { }
        public void Dispose() { }

        public UnityWebRequestAsyncOperation SendWebRequest()
        {
            if (rsfOp != null) return rsfOp;
            rsfOp = new UnityWebRequestAsyncOperation { webRequest = this };
            var op = rsfOp;
            Oxide.Core.Libraries.OutboundHttp.Send(method, url, CallingPlugin(), (_, _) => { rsfFailed = true; op.RsfComplete(); });
            return rsfOp;
        }

        public static UnityWebRequest Get(string uri) => new(uri, "GET", new DownloadHandlerBuffer(), null);
        public static UnityWebRequest Get(Uri uri) => Get(uri?.OriginalString);
        public static UnityWebRequest Delete(string uri) => new(uri, "DELETE");
        public static UnityWebRequest Delete(Uri uri) => Delete(uri?.OriginalString);
        public static UnityWebRequest Head(string uri) => new(uri, "HEAD");
        public static UnityWebRequest Head(Uri uri) => Head(uri?.OriginalString);
        public static UnityWebRequest Put(string uri, byte[] bodyData) => new(uri, "PUT", new DownloadHandlerBuffer(), null);
        public static UnityWebRequest Put(Uri uri, byte[] bodyData) => Put(uri?.OriginalString, bodyData);
        public static UnityWebRequest Put(string uri, string bodyData) => Put(uri, (byte[])null);
        public static UnityWebRequest Put(Uri uri, string bodyData) => Put(uri?.OriginalString, bodyData);
        public static UnityWebRequest Post(string uri, string postData) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, string postData) => Posted(uri?.OriginalString);
        public static UnityWebRequest Post(string uri, string postData, string contentType) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, string postData, string contentType) => Posted(uri?.OriginalString);
        public static UnityWebRequest PostWwwForm(string uri, string form) => Posted(uri);
        public static UnityWebRequest PostWwwForm(Uri uri, string form) => Posted(uri?.OriginalString);
        public static UnityWebRequest Post(string uri, WWWForm formData) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, WWWForm formData) => Posted(uri?.OriginalString);
        public static UnityWebRequest Post(string uri, Dictionary<string, string> formFields) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, Dictionary<string, string> formFields) => Posted(uri?.OriginalString);
        public static UnityWebRequest Post(string uri, List<IMultipartFormSection> multipartFormSections) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, List<IMultipartFormSection> multipartFormSections) => Posted(uri?.OriginalString);
        public static UnityWebRequest Post(string uri, List<IMultipartFormSection> multipartFormSections, byte[] boundary) => Posted(uri);
        public static UnityWebRequest Post(Uri uri, List<IMultipartFormSection> multipartFormSections, byte[] boundary) => Posted(uri?.OriginalString);

        static UnityWebRequest Posted(string uri) => new(uri, "POST", new DownloadHandlerBuffer(), null);

        /// The outermost `Oxide.Plugins` type on the stack (a plugin's coroutine is nested in it).
        static string CallingPlugin()
        {
            foreach (var f in new System.Diagnostics.StackTrace().GetFrames())
            {
                var t = f.GetMethod()?.DeclaringType;
                while (t?.DeclaringType != null) t = t.DeclaringType;
                if (t?.Namespace == "Oxide.Plugins" && !t.Assembly.GetName().Name.StartsWith("Oxide.")) return t.Name;
            }
            return null;
        }
    }
}
