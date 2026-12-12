using System.Runtime.InteropServices;
using UnityEngine;

namespace UiNative;

public static unsafe partial class Icalls
{
    public static IntPtr UnityEngine_RectOffset__InternalCreate()
    {
        var p = Marshal.AllocHGlobal(16);
        new Span<int>((void*)p, 4).Clear();
        return p;
    }

    public static void UnityEngine_RectOffset__InternalDestroy(IntPtr ptr) => Marshal.FreeHGlobal(ptr);

    static ref int Side(IntPtr self, int i) => ref ((int*)self)[i];

    public static int UnityEngine_RectOffset__get_left_Injected(IntPtr self) => Side(self, 0);

    public static void UnityEngine_RectOffset__set_left_Injected(IntPtr self, int value) => Side(self, 0) = value;

    public static int UnityEngine_RectOffset__get_right_Injected(IntPtr self) => Side(self, 1);

    public static void UnityEngine_RectOffset__set_right_Injected(IntPtr self, int value) => Side(self, 1) = value;

    public static int UnityEngine_RectOffset__get_top_Injected(IntPtr self) => Side(self, 2);

    public static void UnityEngine_RectOffset__set_top_Injected(IntPtr self, int value) => Side(self, 2) = value;

    public static int UnityEngine_RectOffset__get_bottom_Injected(IntPtr self) => Side(self, 3);

    public static void UnityEngine_RectOffset__set_bottom_Injected(IntPtr self, int value) => Side(self, 3) = value;

    public static int UnityEngine_RectOffset__get_horizontal_Injected(IntPtr self) => Side(self, 0) + Side(self, 1);

    public static int UnityEngine_RectOffset__get_vertical_Injected(IntPtr self) => Side(self, 2) + Side(self, 3);

    public static float UnityEngine_Screen__get_dpi() => World.Dpi;

    static NCanvas C(IntPtr self) => World.Get<NCanvas>(self);

    public static RenderMode UnityEngine_Canvas__get_renderMode_Injected(IntPtr self) => C(self).RenderMode;

    public static void UnityEngine_Canvas__set_renderMode_Injected(IntPtr self, RenderMode value) => C(self).RenderMode = value;

    /// Root = no Canvas on any ancestor.
    public static bool UnityEngine_Canvas__get_isRootCanvas_Injected(IntPtr self)
    {
        for (var t = C(self).Go.Transform.Parent; t is not null; t = t.Parent)
            if (t.Go.Components.Any(c => c is NCanvas)) return false;
        return true;
    }

    public static float UnityEngine_Canvas__get_scaleFactor_Injected(IntPtr self) => C(self).ScaleFactor;

    public static void UnityEngine_Canvas__set_scaleFactor_Injected(IntPtr self, float value) => C(self).ScaleFactor = value;

    public static float UnityEngine_Canvas__get_referencePixelsPerUnit_Injected(IntPtr self) => C(self).ReferencePixelsPerUnit;

    public static void UnityEngine_Canvas__set_referencePixelsPerUnit_Injected(IntPtr self, float value) => C(self).ReferencePixelsPerUnit = value;

    public static int UnityEngine_Canvas__get_targetDisplay_Injected(IntPtr self) => C(self).TargetDisplay;

    public static void UnityEngine_Canvas__get_renderingDisplaySize_Injected(IntPtr self, out Vector2 ret) => ret = World.ScreenSize;

    public static void UnityEngine_UISystemProfilerApi__BeginSample(UISystemProfilerApi.SampleType type) { }

    public static void UnityEngine_UISystemProfilerApi__EndSample(UISystemProfilerApi.SampleType type) { }

    public static void UnityEngine_UISystemProfilerApi__AddMarker_Injected(IntPtr obj) { }
}
