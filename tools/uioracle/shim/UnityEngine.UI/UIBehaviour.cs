namespace UnityEngine.EventSystems
{
    public abstract class UIBehaviour : MonoBehaviour
    {
        protected virtual void Awake() { }

        protected virtual void OnEnable() { }

        protected virtual void Start() { }

        protected virtual void OnDisable() { }

        protected virtual void OnDestroy() { }

        public virtual bool IsActive() => isActiveAndEnabled;

        protected virtual void OnRectTransformDimensionsChange() { }

        protected virtual void OnBeforeTransformParentChanged() { }

        protected virtual void OnTransformParentChanged() { }

        protected virtual void OnDidApplyAnimationProperties() { }

        protected virtual void OnCanvasGroupChanged() { }

        protected virtual void OnCanvasHierarchyChanged() { }
    }
}

namespace UnityEngine.UI
{
    public abstract class Graphic : EventSystems.UIBehaviour
    {
        public virtual void SetLayoutDirty() { }
    }
}
