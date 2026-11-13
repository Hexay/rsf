using System;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// Mirrors a storage entity's server container into `_inventory` (RsfHost/ContainerSync.cs).
        public static Action<StorageContainer> SyncContainer = _ => { };
    }
}

public partial class StorageContainer
{
    public ItemContainer inventory
    {
        get
        {
            RsfWorld.SyncContainer(this);
            return _inventory;
        }
    }
}
