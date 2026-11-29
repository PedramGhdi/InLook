// Finds the largest visible top-level window owned by any of the given processes.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class AppWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    delegate bool EnumProc(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out Rect r, int size);

    public static Rect Bounds(IntPtr h) {
        Rect r;
        DwmGetWindowAttribute(h, 9, out r, Marshal.SizeOf(typeof(Rect)));
        return r;
    }

    /// Returns IntPtr.Zero until a window of at least minW x minH is on screen.
    public static IntPtr Largest(int[] pids, int minW, int minH) {
        var wanted = new HashSet<uint>();
        foreach (var p in pids) wanted.Add((uint)p);
        IntPtr best = IntPtr.Zero; long bestArea = 0;
        EnumWindows((h, _) => {
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (!wanted.Contains(pid) || !IsWindowVisible(h)) return true;
            var r = Bounds(h);
            int w = r.Right - r.Left, ht = r.Bottom - r.Top;
            if (w >= minW && ht >= minH && (long)w * ht > bestArea) { best = h; bestArea = (long)w * ht; }
            return true;
        }, IntPtr.Zero);
        return best;
    }
}
