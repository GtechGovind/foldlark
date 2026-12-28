// Looks at windows from outside, in the same way for every program. Used by bench.ps1.
// Written for the C# 5 compiler that is part of Windows, so nothing has to be installed.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public class Seen
{
    public IntPtr Window;
    public int Process;
    /// Milliseconds from the start until the window was on screen, with anything in it.
    public double Shown;
    /// Milliseconds from the start until the last visible change.
    public double Ready;
    /// Longest time between two looks at the window. The times cannot be more exact than this.
    public double Gap;
    /// Empty, or why there is no result.
    public string Problem = "";
}

public static class Watch
{
    /// A change of fewer points than one in this many is not counted: a text cursor that blinks.
    const int Unseen = 5000;

    /// Starts a program and watches its new window. `path` is the program's file, `className`, `title` and
    /// `picture` may be empty.
    public static Seen Start(ProcessStartInfo start, string path, string className, string title, int quiet, int limit, string picture)
    {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        HashSet<IntPtr> before = new HashSet<IntPtr>(Windows());
        Dictionary<IntPtr, double> shown = new Dictionary<IntPtr, double>();
        Stopwatch clock = Stopwatch.StartNew();
        using (Process.Start(start)) { }
        while (clock.ElapsedMilliseconds < limit)
        {
            foreach (IntPtr window in Windows())
            {
                if (before.Contains(window)) continue;
                if (!shown.ContainsKey(window)) shown[window] = clock.Elapsed.TotalMilliseconds;
                if (!IsFrom(window, path, className, title)) continue;
                Seen seen = new Seen { Window = window, Process = ProcessOf(window), Shown = shown[window] };
                UntilStill(seen, clock, quiet, limit, picture);
                return seen;
            }
            Thread.Sleep(1);
        }
        return new Seen { Problem = "no window" };
    }

    /// Presses keys in a window and watches it. `keys` are virtual key codes held together, `text` is typed after them.
    public static Seen Type(IntPtr window, int[] keys, string text, bool enter, int quiet, int limit, string picture)
    {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        Seen seen = new Seen { Window = window, Process = ProcessOf(window) };
        if (!Press(window, keys)) { seen.Problem = "not in front"; return seen; }
        // The box for the text must be there first. Every program gets the same time, and it is not counted.
        Thread.Sleep(1000);
        Stopwatch clock = Stopwatch.StartNew();
        foreach (char letter in text)
        {
            if (!Send(window, new[] { Key(0, letter, 4), Key(0, letter, 6) })) { seen.Problem = "not in front"; return seen; }
        }
        if (enter && !Press(window, new[] { 0x0D })) { seen.Problem = "not in front"; return seen; }
        UntilStill(seen, clock, quiet, limit, picture);
        return seen;
    }

    /// Presses keys together, but only while `window` has the keyboard. They must never reach another program.
    public static bool Press(IntPtr window, int[] keys)
    {
        List<Input> inputs = new List<Input>();
        foreach (int key in keys) inputs.Add(Key(key, 0, 0));
        for (int i = keys.Length - 1; i >= 0; i--) inputs.Add(Key(keys[i], 0, 2));
        return Send(window, inputs.ToArray());
    }

    public static bool BringToFront(IntPtr window)
    {
        for (int i = 0; i < 20 && GetForegroundWindow() != window; i++) { SetForegroundWindow(window); Thread.Sleep(100); }
        return GetForegroundWindow() == window;
    }

    /// Behind all others, without the keyboard.
    public static void SendToBack(IntPtr window) { SetWindowPos(window, new IntPtr(1), 0, 0, 0, 0, 0x13); }

    public static void Minimise(IntPtr window) { ShowWindow(window, 7); }

    /// Turns the wheel over a window without touching the mouse. Gives the longest time, in milliseconds, in which the
    /// screen showed no new picture, or -1 when nothing moved.
    public static double Scroll(IntPtr window, int milliseconds)
    {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        Rect place;
        if (!Inside(window, out place) || !IsInFront(window, place)) return -1;
        int x = (place.Left + place.Right) / 2, y = (place.Top + place.Bottom) / 2;
        // A small part of the window, because a look must take much less time than one picture of the screen.
        Rect part = new Rect { Left = x - 120, Right = x + 120, Top = y - 120, Bottom = y + 120 };
        DwmFlush();
        Stopwatch clock = Stopwatch.StartNew();
        for (int i = 0; i < 60; i++) DwmFlush();
        double refresh = clock.Elapsed.TotalMilliseconds / 60;
        // The same way in the same time on every screen.
        int turn = -Math.Max(1, (int)(120 * refresh / 16.7));
        IntPtr where = new IntPtr((y << 16) | (x & 0xFFFF));
        double longest = -1, change = 0;
        int[] last = null, before = null;
        using (Eye eye = new Eye(new Size(240, 240)))
        {
            clock.Restart();
            while (clock.ElapsedMilliseconds < milliseconds)
            {
                PostMessage(window, 0x20A, new IntPtr((long)turn << 16), where);
                // Returns when the screen gets its next picture.
                DwmFlush();
                int[] now = eye.Look(part, before);
                double time = clock.Elapsed.TotalMilliseconds;
                // The first half second is for the wheel to begin.
                if (Differs(last, now))
                {
                    if (time > 500 && change > 0) longest = Math.Max(longest, Math.Round((time - change) / refresh) * refresh);
                    change = time;
                }
                before = last;
                last = now;
            }
            // Standing still at the end counts too.
            if (longest >= 0) longest = Math.Max(longest, Math.Round((clock.Elapsed.TotalMilliseconds - change) / refresh) * refresh);
        }
        return IsInFront(window, place) ? longest : -1;
    }

    /// Small photos that all look different.
    public static void MakePictures(string folder, int count)
    {
        for (int i = 0; i < count; i++)
        {
            using (Bitmap bitmap = new Bitmap(320, 240))
            using (Graphics graphics = Graphics.FromImage(bitmap))
            using (Font font = new Font("Segoe UI", 60))
            {
                graphics.Clear(Color.FromArgb(i * 37 % 256, i * 59 % 256, i * 83 % 256));
                graphics.DrawString(i.ToString(), font, Brushes.White, 10, 60);
                bitmap.Save(System.IO.Path.Combine(folder, string.Format("photo {0:d6}.jpg", i)), ImageFormat.Jpeg);
            }
        }
    }

    /// Asks one window to close, as its X does.
    public static void Close(IntPtr window) { PostMessage(window, 0x10, IntPtr.Zero, IntPtr.Zero); }

    public static bool Exists(IntPtr window) { return IsWindow(window); }

    /// Looks at the screen again and again until nothing changes and the program has nothing left to do.
    static void UntilStill(Seen seen, Stopwatch clock, int quiet, int limit, string picture)
    {
        int[] last = null, before = null;
        Size size = Size.Empty;
        Eye eye = null;
        // The last change, since when we wait for the program to rest, and when the window was last uncovered.
        double look = clock.Elapsed.TotalMilliseconds, change = look, rest = look, clear = look;
        TimeSpan work = Work(seen.Process);
        try
        {
            while (true)
            {
                Rect place;
                if (!Inside(seen.Window, out place)) { seen.Problem = "the window closed"; return; }
                bool covered = !IsInFront(seen.Window, place);
                // In front of all others, without the keyboard. Does not wait for the program to do it. Windows
                // refuses when a person works in another program.
                if (covered) SetWindowPos(seen.Window, new IntPtr(-1), 0, 0, 0, 0, 0x4013);
                Size newSize = new Size(place.Right - place.Left, place.Bottom - place.Top);
                bool resized = newSize != size;
                if (resized)
                {
                    if (eye != null) eye.Dispose();
                    eye = new Eye(newSize);
                    size = newSize;
                    last = before = null;
                }
                int[] now = eye.Look(place, before);
                double time = clock.Elapsed.TotalMilliseconds;
                seen.Gap = Math.Max(seen.Gap, time - look);
                look = time;
                // What covers the window is not its picture, so that look counts as a change.
                if (!covered) clear = time;
                if (time - clear > 5000) { seen.Problem = "was covered by another window"; return; }
                if (resized || covered || Differs(last, now)) { change = rest = time; work = Work(seen.Process); }
                before = last;
                last = now;
                if (time - rest > quiet)
                {
                    // Some programs show nothing while they still read the folder. Then a change is still to come.
                    TimeSpan newWork = Work(seen.Process);
                    bool rests = (newWork - work).TotalMilliseconds < 0.1 * (time - rest);
                    // Work that shows nothing for so long is something else, such as an index in the background.
                    if ((rests || time - change > 10000) && !IsHungAppWindow(seen.Window)) break;
                    if (time > limit) { seen.Problem = "never came to rest"; return; }
                    work = newWork;
                    rest = time;
                }
                else if (time > limit + quiet) { seen.Problem = "never came to rest"; return; }
            }
        }
        finally { if (eye != null) eye.Dispose(); }
        seen.Ready = change;
        if (!string.IsNullOrEmpty(picture)) Save(last, size, picture);
    }

    /// The part of a window that is surely its own: without its shadow and its round corners.
    static bool Inside(IntPtr window, out Rect place)
    {
        if (DwmGetWindowAttribute(window, 9, out place, 16) != 0) return false;
        place.Left += 12; place.Top += 12; place.Right -= 12; place.Bottom -= 12;
        return place.Right > place.Left && place.Bottom > place.Top;
    }

    /// Whether the window itself is seen in its middle and near its corners.
    static bool IsInFront(IntPtr window, Rect place)
    {
        int middle = (place.Left + place.Right) / 2, centre = (place.Top + place.Bottom) / 2;
        Spot[] spots = { new Spot(middle, centre), new Spot(place.Left, place.Top), new Spot(place.Right - 1, place.Top),
            new Spot(place.Left, place.Bottom - 1), new Spot(place.Right - 1, place.Bottom - 1) };
        foreach (Spot spot in spots) if (GetAncestor(WindowFromPoint(spot), 2) != window) return false;
        return true;
    }

    static bool Differs(int[] last, int[] now)
    {
        if (last == null) return true;
        int changed = 0;
        for (int i = 0; i < now.Length; i++) if (last[i] != now[i]) changed++;
        return changed > now.Length / Unseen;
    }

    /// Copies one place of the screen again and again. Asks Windows for memory only once, to be quick.
    sealed class Eye : IDisposable
    {
        readonly IntPtr screen = GetDC(IntPtr.Zero), memory, bitmap, bits;
        readonly Size size;
        int[] spare;

        public Eye(Size size)
        {
            this.size = size;
            spare = new int[size.Width * size.Height];
            memory = CreateCompatibleDC(screen);
            BitmapInfo info = new BitmapInfo { Size = 40, Width = size.Width, Height = -size.Height, Planes = 1, Bits = 32 };
            bitmap = CreateDIBSection(memory, ref info, 0, out bits, IntPtr.Zero, 0);
            if (bitmap == IntPtr.Zero) throw new InvalidOperationException("Windows gave no memory for the picture.");
            SelectObject(memory, bitmap);
        }

        /// What is there now. `old` is used for the next look.
        public int[] Look(Rect place, int[] old)
        {
            int[] points = spare;
            spare = old ?? new int[points.Length];
            BitBlt(memory, 0, 0, size.Width, size.Height, screen, place.Left, place.Top, 0x00CC0020);
            Marshal.Copy(bits, points, 0, points.Length);
            return points;
        }

        public void Dispose() { DeleteDC(memory); DeleteObject(bitmap); ReleaseDC(IntPtr.Zero, screen); }
    }

    static void Save(int[] points, Size size, string file)
    {
        using (Bitmap bitmap = new Bitmap(size.Width, size.Height, PixelFormat.Format32bppRgb))
        {
            BitmapData data = bitmap.LockBits(new Rectangle(Point.Empty, size), ImageLockMode.WriteOnly, bitmap.PixelFormat);
            Marshal.Copy(points, 0, data.Scan0, points.Length);
            bitmap.UnlockBits(data);
            bitmap.Save(file, ImageFormat.Png);
        }
    }

    static bool IsFrom(IntPtr window, string path, string className, string title)
    {
        StringBuilder text = new StringBuilder(512);
        if (!string.IsNullOrEmpty(className) && (GetClassName(window, text, 512) == 0 || text.ToString() != className)) return false;
        text.Length = 0;
        if (!string.IsNullOrEmpty(title) && (GetWindowText(window, text, 512) == 0 || text.ToString().IndexOf(title) < 0)) return false;
        return string.Equals(PathOf(ProcessOf(window)), path, StringComparison.OrdinalIgnoreCase);
    }

    /// The windows a person can see. Small ones are start pictures and tips.
    static List<IntPtr> Windows()
    {
        List<IntPtr> windows = new List<IntPtr>();
        EnumWindows((window, _) =>
        {
            Rect place;
            int hidden = 0;
            if (IsWindowVisible(window) && GetWindowRect(window, out place) && place.Right - place.Left > 400
                && place.Bottom - place.Top > 300 && DwmGetWindowAttribute(window, 14, out hidden, 4) == 0 && hidden == 0)
                windows.Add(window);
            return true;
        }, IntPtr.Zero);
        return windows;
    }

    static int ProcessOf(IntPtr window) { int id; GetWindowThreadProcessId(window, out id); return id; }

    static string PathOf(int id)
    {
        IntPtr process = OpenProcess(0x1000, false, id);
        if (process == IntPtr.Zero) return "";
        StringBuilder path = new StringBuilder(1024);
        int length = path.Capacity;
        bool found = QueryFullProcessImageName(process, 0, path, ref length);
        CloseHandle(process);
        return found ? path.ToString() : "";
    }

    static TimeSpan Work(int id)
    {
        try { using (Process process = Process.GetProcessById(id)) return process.TotalProcessorTime; }
        catch (Exception) { return TimeSpan.Zero; }
    }

    static Input Key(int key, int letter, int flags)
    {
        return new Input { Type = 1, Key = (short)key, Scan = (short)letter, Flags = flags };
    }

    static bool Send(IntPtr window, Input[] inputs)
    {
        return GetForegroundWindow() == window
            && SendInput(inputs.Length, inputs, Marshal.SizeOf(typeof(Input))) == inputs.Length;
    }

    struct Spot { public int X, Y; public Spot(int x, int y) { X = x; Y = y; } }
    struct Rect { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    struct BitmapInfo
    {
        public int Size, Width, Height;
        public short Planes, Bits;
        public int Compression, ImageSize, X, Y, Used, Important, Colour;
    }

    /// The keyboard part of INPUT, on 64-bit Windows.
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    struct Input
    {
        [FieldOffset(0)] public int Type;
        [FieldOffset(8)] public short Key;
        [FieldOffset(10)] public short Scan;
        [FieldOffset(12)] public int Flags;
    }

    delegate bool Visit(IntPtr window, IntPtr extra);

    [DllImport("user32")] static extern bool EnumWindows(Visit visit, IntPtr extra);
    [DllImport("user32")] static extern bool IsWindow(IntPtr window);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] static extern bool IsHungAppWindow(IntPtr window);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr window, out Rect place);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder text, int length);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, int flags);
    [DllImport("user32")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern bool ShowWindow(IntPtr window, int how);
    [DllImport("user32")] static extern bool PostMessage(IntPtr window, int message, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern int SendInput(int count, Input[] inputs, int size);
    [DllImport("user32")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32")] static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32")] static extern IntPtr SelectObject(IntPtr dc, IntPtr thing);
    [DllImport("gdi32")] static extern bool DeleteObject(IntPtr thing);
    [DllImport("gdi32")] static extern IntPtr CreateDIBSection(IntPtr dc, ref BitmapInfo info, int use, out IntPtr bits, IntPtr section, int offset);
    [DllImport("gdi32")] static extern bool BitBlt(IntPtr to, int x, int y, int width, int height, IntPtr from, int fromX, int fromY, int how);
    [DllImport("user32")] static extern IntPtr WindowFromPoint(Spot spot);
    [DllImport("user32")] static extern IntPtr GetAncestor(IntPtr window, int which);
    [DllImport("dwmapi")] static extern int DwmFlush();
    [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr window, int which, out Rect value, int size);
    [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr window, int which, out int value, int size);
    [DllImport("kernel32")] static extern IntPtr OpenProcess(int access, bool inherit, int id);
    [DllImport("kernel32")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr process, int flags, StringBuilder path, ref int length);
}
