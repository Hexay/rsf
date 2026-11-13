using System;
using System.Linq;
using System.Reflection;
using Rsf.Standin;

namespace UnityEngine
{
    // Unity's SendMessage: every live component's instance method of that name, taking no argument or the one
    // given; a receiver's exception is logged and the rest still run. Children and parents are the object itself
    // (proxies have no child GameObjects).
    public partial class GameObject
    {
        public void SendMessage(string methodName) => RsfSend(methodName, null, false, SendMessageOptions.RequireReceiver);
        public void SendMessage(string methodName, object value) => RsfSend(methodName, value, true, SendMessageOptions.RequireReceiver);
        public void SendMessage(string methodName, SendMessageOptions options) => RsfSend(methodName, null, false, options);
        public void SendMessage(string methodName, object value, SendMessageOptions options) => RsfSend(methodName, value, true, options);
        public void BroadcastMessage(string methodName) => SendMessage(methodName);
        public void BroadcastMessage(string methodName, object parameter) => SendMessage(methodName, parameter);
        public void BroadcastMessage(string methodName, SendMessageOptions options) => SendMessage(methodName, options);
        public void BroadcastMessage(string methodName, object parameter, SendMessageOptions options) => SendMessage(methodName, parameter, options);
        public void SendMessageUpwards(string methodName) => SendMessage(methodName);
        public void SendMessageUpwards(string methodName, object value) => SendMessage(methodName, value);
        public void SendMessageUpwards(string methodName, SendMessageOptions options) => SendMessage(methodName, options);
        public void SendMessageUpwards(string methodName, object value, SendMessageOptions options) => SendMessage(methodName, value, options);

        void RsfSend(string name, object value, bool hasValue, SendMessageOptions options)
        {
            const BindingFlags flags = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.FlattenHierarchy;
            var received = false;
            foreach (var c in rsfComponents.Where(c => !c.rsfDestroyed && c is MonoBehaviour).ToList())
            {
                var m = c.GetType().GetMethods(flags).FirstOrDefault(x => x.Name == name && x.GetParameters().Length == (hasValue ? 1 : 0))
                    ?? c.GetType().GetMethods(flags).FirstOrDefault(x => x.Name == name && x.GetParameters().Length == 0);
                if (m == null) continue;
                received = true;
                try { m.Invoke(c, m.GetParameters().Length == 1 ? new[] { value } : Array.Empty<object>()); }
                catch (TargetInvocationException e) { Bridge.Log(3, $"SendMessage {name} on {c.GetType().Name}: {e.InnerException}"); }
            }
            if (!received && options == SendMessageOptions.RequireReceiver) Bridge.Log(3, $"SendMessage {name} has no receiver");
        }
    }

    public partial class Component
    {
        public void SendMessage(string methodName) => gameObject.SendMessage(methodName);
        public void SendMessage(string methodName, object value) => gameObject.SendMessage(methodName, value);
        public void SendMessage(string methodName, SendMessageOptions options) => gameObject.SendMessage(methodName, options);
        public void SendMessage(string methodName, object value, SendMessageOptions options) => gameObject.SendMessage(methodName, value, options);
        public void BroadcastMessage(string methodName) => gameObject.SendMessage(methodName);
        public void BroadcastMessage(string methodName, object parameter) => gameObject.SendMessage(methodName, parameter);
        public void BroadcastMessage(string methodName, SendMessageOptions options) => gameObject.SendMessage(methodName, options);
        public void BroadcastMessage(string methodName, object parameter, SendMessageOptions options) => gameObject.SendMessage(methodName, parameter, options);
        public void SendMessageUpwards(string methodName) => gameObject.SendMessage(methodName);
        public void SendMessageUpwards(string methodName, object value) => gameObject.SendMessage(methodName, value);
        public void SendMessageUpwards(string methodName, SendMessageOptions options) => gameObject.SendMessage(methodName, options);
        public void SendMessageUpwards(string methodName, object value, SendMessageOptions options) => gameObject.SendMessage(methodName, value, options);
    }
}
