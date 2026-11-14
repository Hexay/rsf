using System;
using Rsf.Standin;

namespace UnityEngine
{
    public partial class Debug
    {
        public static void Log(object message) => Emit(LogType.Log, message);
        public static void LogWarning(object message) => Emit(LogType.Warning, message);
        public static void LogError(object message) => Emit(LogType.Error, message);
        public static void Log(object message, Object context) => Emit(LogType.Log, message);
        public static void LogWarning(object message, Object context) => Emit(LogType.Warning, message);
        public static void LogError(object message, Object context) => Emit(LogType.Error, message);
        public static void LogFormat(Object context, string format, params object[] args) => Emit(LogType.Log, string.Format(format, args));
        public static void LogFormat(LogType logType, LogOption logOptions, Object context, string format, params object[] args) =>
            Emit(logType, string.Format(format, args));
        public static void LogException(Exception exception) => Emit(LogType.Exception, exception);
        public static void LogAssertion(object message) => Emit(LogType.Assert, "Assertion failed: " + message);
        public static void Assert(bool condition) { if (!condition) LogAssertion("Assertion failed"); }
        public static void Assert(bool condition, string message) { if (!condition) LogAssertion(message); }
        public static void Assert(bool condition, object message) { if (!condition) LogAssertion(message); }

        [ThreadStatic] static bool emitting;

        /// The server log, then Application.logMessageReceived(Threaded) as Unity's player loop does.
        static void Emit(LogType type, object message)
        {
            var text = message?.ToString() ?? "Null";
            Bridge.Log(type switch { LogType.Log => 1, LogType.Warning => 2, _ => 3 }, text);
            // A handler that logs would recurse.
            if (emitting) return;
            emitting = true;
            try { Application.Received(text, type); }
            finally { emitting = false; }
        }
    }

    public partial class Application
    {
        static readonly StackTraceLogType[] stackTraceLogTypes = new StackTraceLogType[5];
        static LogCallback received, receivedThreaded;

        public static StackTraceLogType GetStackTraceLogType(LogType logType) => stackTraceLogTypes[(int)logType];
        public static void SetStackTraceLogType(LogType logType, StackTraceLogType stackTraceType) => stackTraceLogTypes[(int)logType] = stackTraceType;

        public static event LogCallback logMessageReceived { add => received += value; remove => received -= value; }
        public static event LogCallback logMessageReceivedThreaded { add => receivedThreaded += value; remove => receivedThreaded -= value; }

        internal static void Received(string text, LogType type)
        {
            receivedThreaded?.Invoke(text, "", type);
            received?.Invoke(text, "", type);
        }
    }
}

public partial class SaveRestore
{
    // TODO: the loaded save's creation time once persist/ reports it.
    public static DateTime SaveCreatedTime { get; set; } = DateTime.UtcNow;
}

public partial class BaseEntity
{
    public virtual bool IsNpc => false;
}
