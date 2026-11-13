namespace UnityEngine
{
    /// Unity's "fake null": a destroyed object compares equal to null. Proxies are destroyed by RsfHost
    /// when the server entity goes away (rsfDestroyed).
    public partial class Object
    {
        public bool rsfDestroyed;
        internal string rsfName;

        // A component's name is its GameObject's, once it has one.
        public string name
        {
            get => this is Component { rsfGameObject: { } go } ? go.rsfName : rsfName;
            set
            {
                if (this is Component { rsfGameObject: { } go }) go.rsfName = value;
                else rsfName = value;
            }
        }
        int rsfId = System.Threading.Interlocked.Increment(ref rsfNextId);
        static int rsfNextId;

        static bool Alive(Object o) => o is not null && !o.rsfDestroyed;

        public int GetInstanceID() => rsfId;
        public override int GetHashCode() => rsfId;
        public override bool Equals(object other) => other is Object o ? this == o : other == null && !Alive(this);
        public override string ToString() => Alive(this) ? (name ?? GetType().Name) : "null";
        public static implicit operator bool(Object exists) => Alive(exists);

        public static bool operator ==(Object x, Object y)
        {
            bool ax = Alive(x), ay = Alive(y);
            return !ax && !ay || ax && ay && ReferenceEquals(x, y);
        }

        public static bool operator !=(Object x, Object y) => !(x == y);

        // No scene loads on the server: every object already outlives one.
        public static void DontDestroyOnLoad(Object target) { }
    }
}
