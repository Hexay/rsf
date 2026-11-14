using System;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// Mirrors a storage entity's server container into its inventory (RsfHost/ContainerSync.cs):
        /// StorageContainer, ContainerIOEntity, DroppedItemContainer.
        public static Action<BaseEntity> SyncContainer = _ => { };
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

public partial class ContainerIOEntity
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
