// Headless stand-ins for the WinForms/Docs types the upstream OpjData/Patching sources reference.
// Only the members those sources touch exist; none of them is reachable without a GUI.
using Oxide.Patcher.Fields;
using Oxide.Patcher.Hooks;
using Oxide.Patcher.Modifiers;

namespace System.Windows.Forms
{
    public enum MessageBoxButtons { OK }
    public enum MessageBoxIcon { Error }

    public static class MessageBox
    {
        public static void Show(string text, string caption, MessageBoxButtons buttons, MessageBoxIcon icon) =>
            Console.WriteLine($"{caption}: {text}");
    }
}

namespace Oxide.Patcher
{
    public sealed class PatcherForm
    {
        public static PatcherForm MainForm => null;
        public Project CurrentProject => null;
    }
}

namespace Oxide.Patcher.Docs
{
    internal static class DocsGenerator
    {
        internal static string TargetDirectory;
    }
}

namespace Oxide.Patcher.Views
{
    public interface IHookSettingsControl { }

    public abstract class HookSettingsControl<T> : IHookSettingsControl where T : Hook
    {
        public T Hook { get; set; }
    }

    public sealed class SimpleHookSettingsControl : HookSettingsControl<Simple> { }
    public sealed class ModifyHookSettingsControl : HookSettingsControl<Modify> { }
    public sealed class InitOxideHookSettingsControl : HookSettingsControl<InitOxide> { }

    public sealed class FieldSettingsControl
    {
        public Field Field { get; set; }
    }

    public sealed class ModifierSettingsControl
    {
        public Modifier Modifier { get; set; }
    }
}
