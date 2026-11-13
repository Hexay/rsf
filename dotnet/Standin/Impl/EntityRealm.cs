using System;
using System.Collections.Generic;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// Refills a realm's list with every live entity proxy (RsfHost: once per managed call).
        public static Action<ListDictionary<NetworkableId, BaseNetworkable>> SyncEntities = _ => { };
        /// One entity proxy by net id, or null.
        public static Func<ulong, BaseNetworkable> FindEntity = _ => null;
    }
}

/// `BaseNetworkable.serverEntities` lists the server's entities: lookups by id ask the server, enumeration
/// and Count refresh the whole list first.
public partial class BaseNetworkable
{
    public abstract partial class EntityRealm
    {
        ListDictionary<NetworkableId, BaseNetworkable> Synced()
        {
            var list = entityList.Get();
            RsfWorld.SyncEntities(list);
            return list;
        }

        public int Count => Synced().Count;
        public bool Contains(NetworkableId uid) => Find(uid) != null;
        public BaseNetworkable Find(NetworkableId uid) => RsfWorld.FindEntity(uid.Value);
        public BufferList<BaseNetworkable>.Enumerator GetEnumerator() => Synced().Values.GetEnumerator();
    }
}
