// bridge.exe [CABLE_INPUT_GUID] - play what apps send to VB-Audio "CABLE Input" (the virtual 7.1 speakers) on the default
// playback device (the headphones), ~30 ms later. Replaces Windows "Listen to this device".
//
// It reads the *playback* side of the cable (WASAPI loopback) and never opens a recording device. The recording side,
// "CABLE Output", counts as a microphone for Windows and for security tools, so reading that made them report microphone use.
//
// Equalizer APO turns the 7.1 mix into headphone sound on channels 1 and 2 of CABLE Input and leaves the others silent. Loopback
// is taken after the SFX and MFX effect slots but before EFX, so on this device Equalizer APO has to sit in MFX (attach.ps1 does
// that). If it does not run, the other channels still carry sound and are mixed down to plain stereo, so nothing goes missing.
// Nothing is sent to the headphones while no app plays to the cable. Windows (no console) app; messages go to bridge.log.
//   bridge.exe                      find CABLE Input by name (an unknown GUID, e.g. from an older logon task, does the same)
//   bridge.exe --probe SEC FILE [GUID]  only listen for SEC seconds and write the level of every channel to FILE (nothing is played)
// Build: build.cmd (Windows' own csc, no downloads). Runs until killed.
using System;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Microsoft.Win32;

[assembly: AssemblyTitle("7.1 surround playback (reads CABLE Input, no microphone)")]

[StructLayout(LayoutKind.Sequential, Pack = 2)]
struct WFX {
    public ushort wFormatTag, nChannels; public uint nSamplesPerSec, nAvgBytesPerSec;
    public ushort nBlockAlign, wBitsPerSample, cbSize, wValidBitsPerSample; public uint dwChannelMask; public Guid SubFormat;
}
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator { int NotImpl1(); [PreserveSig] int GetDefaultAudioEndpoint(int flow, int role, out IMMDevice d); [PreserveSig] int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IMMDevice d); }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
    [PreserveSig] int Activate(ref Guid iid, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    int NotImpl1();
    [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
}
[ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioClient {
    [PreserveSig] int Initialize(int shareMode, uint flags, long bufferDuration, long periodicity, IntPtr fmt, IntPtr session);
    [PreserveSig] int GetBufferSize(out uint frames);
    [PreserveSig] int GetStreamLatency(out long lat);
    [PreserveSig] int GetCurrentPadding(out uint frames);
    [PreserveSig] int IsFormatSupported(int mode, IntPtr fmt, IntPtr closest);
    [PreserveSig] int GetMixFormat(out IntPtr fmt);
    [PreserveSig] int GetDevicePeriod(out long def, out long min);
    [PreserveSig] int Start();
    [PreserveSig] int Stop();
    [PreserveSig] int Reset();
    [PreserveSig] int SetEventHandle(IntPtr h);
    [PreserveSig] int GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object o);
}
[ComImport, Guid("F294ACFC-3146-4483-A7BF-ADDCA7C260E2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioRenderClient { [PreserveSig] int GetBuffer(uint frames, out IntPtr data); [PreserveSig] int ReleaseBuffer(uint frames, uint flags); }
[ComImport, Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioCaptureClient {
    [PreserveSig] int GetBuffer(out IntPtr data, out uint frames, out uint flags, out ulong pos, out ulong qpc);
    [PreserveSig] int ReleaseBuffer(uint frames);
    [PreserveSig] int GetNextPacketSize(out uint frames);
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumerator { }

static class Bridge {
    const string RENDER = @"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render";
    const string NAME = "{a45c254e-df1c-4efd-8020-67d146a850e0},2", IFACE = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6", BUS = "{a45c254e-df1c-4efd-8020-67d146a850e0},24";
    const uint LOOPBACK = 0x00020000, EVENT = 0x00040000, AUTOCONVERT = 0x80000000 | 0x08000000;
    const float QUIET = 1e-5f;      // -100 dBFS: below this counts as silence
    // plain stereo mix-down of the channels Equalizer APO silences when it runs: L R C LFE BL BR SL SR
    static readonly float[] MIX_L = { 1, 0, .707f, 0, .707f, 0, .707f, 0 }, MIX_R = { 0, 1, .707f, 0, 0, .707f, 0, .707f };
    const int IDLE_MS = 5000;       // stop the headphone stream after this much silence

    static readonly string LogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "bridge.log");
    static string lastLog;
    static void Log(string m) {
        if (m == lastLog) return;   // a retry loop must not fill the disk
        lastLog = m;
        try { var fi = new FileInfo(LogPath); if (fi.Exists && fi.Length > 200000) fi.Delete(); File.AppendAllText(LogPath, DateTime.Now.ToString("s") + " " + m + Environment.NewLine); } catch { }
    }
    static void Check(int hr, string what) { if (hr != 0) throw new Exception(what + " failed 0x" + hr.ToString("X8")); }
    static void Free(object o) { if (o != null) try { Marshal.ReleaseComObject(o); } catch { } }

    // ---- endpoints: names come from the registry, so no device is opened just to look at it
    static string Prop(string guid, string prop) {
        using (var k = Registry.LocalMachine.OpenSubKey(RENDER + "\\{" + guid + "}\\Properties")) return k == null ? null : k.GetValue(prop) as string;
    }
    static string FindCable(string wanted) {
        if (wanted != null) { wanted = wanted.Trim('{', '}').ToLowerInvariant(); if (Prop(wanted, NAME) != null) return wanted; }
        using (var root = Registry.LocalMachine.OpenSubKey(RENDER)) {
            if (root != null) foreach (var sub in root.GetSubKeyNames()) { string g = sub.Trim('{', '}'); if (Prop(g, NAME) == "CABLE Input") return g.ToLowerInvariant(); }
        }
        throw new Exception("no CABLE Input device (VB-CABLE is not installed)");
    }
    static string DefaultOutput(IMMDeviceEnumerator en) {
        IMMDevice d; Check(en.GetDefaultAudioEndpoint(0, 1, out d), "GetDefaultAudioEndpoint");
        string id; try { Check(d.GetId(out id), "GetId"); } finally { Free(d); }
        return id.Substring(id.LastIndexOf('{')).Trim('{', '}').ToLowerInvariant();
    }
    static bool HandsFree(string guid) {   // opening one switches the headset to call quality (same rule as soundmode\detect.py)
        string name = Prop(guid, NAME) ?? "", iface = Prop(guid, IFACE) ?? "", bus = (Prop(guid, BUS) ?? "").ToUpperInvariant();
        return (name + " " + iface).IndexOf("Hands-Free", StringComparison.OrdinalIgnoreCase) >= 0
            || (bus.Contains("BTH") && name.Equals("Headset", StringComparison.OrdinalIgnoreCase));
    }
    static IAudioClient Open(IMMDeviceEnumerator en, string guid) {
        IMMDevice d; Check(en.GetDevice("{0.0.0.00000000}.{" + guid + "}", out d), "GetDevice");
        try { Guid iid = typeof(IAudioClient).GUID; object o; Check(d.Activate(ref iid, 0x17, IntPtr.Zero, out o), "Activate"); return (IAudioClient)o; }
        finally { Free(d); }
    }

    // ---- the cable: everything apps play to it, as float32 frames
    sealed class Source : IDisposable {
        public readonly int Channels; public readonly uint Rate;
        readonly IAudioClient client; readonly IAudioCaptureClient cap; readonly AutoResetEvent ready = new AutoResetEvent(false);
        public float[] Buf = new float[0]; public int Frames; public bool Silent;

        public Source(IMMDeviceEnumerator en, string guid) {
            client = Open(en, guid);
            IntPtr pf; Check(client.GetMixFormat(out pf), "GetMixFormat");
            try {
                Channels = (ushort)Marshal.ReadInt16(pf, 2); Rate = (uint)Marshal.ReadInt32(pf, 4);
                if (Marshal.ReadInt16(pf, 14) != 32) throw new Exception("unexpected mix format (not float32)");
                // 500 ms buffer, so nothing is lost if this process is held up; it does not add latency
                Check(client.Initialize(0, LOOPBACK | EVENT, 5000000, 0, pf, IntPtr.Zero), "loopback Initialize");
            } finally { Marshal.FreeCoTaskMem(pf); }
            Check(client.SetEventHandle(ready.SafeWaitHandle.DangerousGetHandle()), "SetEventHandle");
            Guid ic = typeof(IAudioCaptureClient).GUID; object o; Check(client.GetService(ref ic, out o), "loopback GetService"); cap = (IAudioCaptureClient)o;
            Check(client.Start(), "loopback Start");
        }
        // events need Windows 10 1703; the timeout keeps older versions working
        public void Wait(int ms) { ready.WaitOne(ms); }
        public bool Read() {
            uint n; Check(cap.GetNextPacketSize(out n), "GetNextPacketSize"); if (n == 0) return false;
            IntPtr data; uint frames, flags; ulong p1, p2;
            Check(cap.GetBuffer(out data, out frames, out flags, out p1, out p2), "loopback GetBuffer");
            int count = (int)frames * Channels; if (Buf.Length < count) Buf = new float[count];
            Silent = (flags & 2) != 0;
            if (Silent) Array.Clear(Buf, 0, count); else Marshal.Copy(data, Buf, 0, count);
            Frames = (int)frames;
            Check(cap.ReleaseBuffer(frames), "loopback ReleaseBuffer");
            return true;
        }
        public void Dispose() { try { client.Stop(); } catch { } Free(cap); Free(client); ready.Dispose(); }
    }

    // ---- the headphones: opened at the first sound, stopped when the cable goes quiet
    sealed class Sink : IDisposable {
        readonly IAudioClient client; readonly IAudioRenderClient ren; readonly uint size, lead; bool running;
        public Sink(IMMDeviceEnumerator en, string guid, uint rate) {
            client = Open(en, guid);
            var f = new WFX { wFormatTag = 0xFFFE, nChannels = 2, nSamplesPerSec = rate, nBlockAlign = 8, nAvgBytesPerSec = rate * 8, wBitsPerSample = 32,
                              cbSize = 22, wValidBitsPerSample = 32, dwChannelMask = 3, SubFormat = new Guid("00000003-0000-0010-8000-00aa00389b71") };
            IntPtr pf = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(WFX)));
            try { Marshal.StructureToPtr(f, pf, false); Check(client.Initialize(0, AUTOCONVERT, 500000, 0, pf, IntPtr.Zero), "render Initialize"); }   // 50 ms
            finally { Marshal.FreeHGlobal(pf); }
            Check(client.GetBufferSize(out size), "GetBufferSize"); lead = Math.Min(size / 2, rate / 50);   // 20 ms ahead
            Guid ir = typeof(IAudioRenderClient).GUID; object o; Check(client.GetService(ref ir, out o), "render GetService"); ren = (IAudioRenderClient)o;
        }
        void Put(float[] st, int frames) {
            IntPtr p; Check(ren.GetBuffer((uint)frames, out p), "render GetBuffer");
            if (st != null) Marshal.Copy(st, 0, p, frames * 2);
            Check(ren.ReleaseBuffer((uint)frames, st == null ? 2u : 0u), "render ReleaseBuffer");
        }
        public void Write(float[] st, int frames) {
            uint pad; Check(client.GetCurrentPadding(out pad), "GetCurrentPadding");
            if (pad == 0) { Put(null, (int)lead); pad = lead; }                       // first packet or ran dry: build the lead up again
            int w = (int)Math.Min((uint)frames, size - pad); if (w > 0) Put(st, w);   // drop what does not fit (the two clocks drift)
            if (!running) { Check(client.Start(), "render Start"); running = true; }
        }
        public void Pause() { if (!running) return; client.Stop(); client.Reset(); running = false; }
        public void Dispose() { try { client.Stop(); } catch { } Free(ren); Free(client); }
    }

    static int Main(string[] args) {
        var en = (IMMDeviceEnumerator)new MMDeviceEnumerator();
        if (args.Length >= 3 && args[0] == "--probe") return Probe(en, int.Parse(args[1], CultureInfo.InvariantCulture), args[2], args.Length > 3 ? args[3] : null);
        bool first; using (var one = new Mutex(true, @"Local\DolbyAccessCustomBridge", out first)) {
            if (!first) return 0;   // two bridges would play everything twice
            while (true) {
                try { Run(en, FindCable(args.Length > 0 ? args[0] : null)); }
                catch (Exception e) { Log(e.Message + " - retrying every 3 s"); }
                Thread.Sleep(3000);   // device lost (Bluetooth reconnect, driver restart): open again
            }
        }
    }

    static void Run(IMMDeviceEnumerator en, string cable) {
        Sink sink = null; string outGuid = null; float[] st = new float[0];
        using (var src = new Source(en, cable)) {
            try {
                Log("listening to CABLE Input, " + src.Channels + " ch " + src.Rate + " Hz");
                int lastSound = Environment.TickCount - IDLE_MS, lastCheck = 0; bool active = false;
                while (true) {
                    src.Wait(active ? 10 : 200);
                    int now = Environment.TickCount;
                    while (src.Read()) {
                        int n = src.Frames, ch = src.Channels; if (st.Length < n * 2) st = new float[n * 2];
                        float peak = 0;
                        for (int i = 0; i < n; i++) {
                            float l = src.Buf[i * ch], r = ch > 1 ? src.Buf[i * ch + 1] : l;
                            for (int c = 2; c < ch && c < 8; c++) { float v = src.Buf[i * ch + c]; l += v * MIX_L[c]; r += v * MIX_R[c]; }
                            st[2 * i] = l; st[2 * i + 1] = r; peak = Math.Max(peak, Math.Max(Math.Abs(l), Math.Abs(r)));
                        }
                        if (peak > QUIET) { lastSound = now; active = true; }
                        if (!active) continue;
                        if (outGuid == null || now - lastCheck > 1000) {   // follow the default device
                            lastCheck = now; string d = DefaultOutput(en);
                            if (d != outGuid) { if (sink != null) { sink.Dispose(); sink = null; } outGuid = d; }
                        }
                        if (sink == null) {
                            // playing the cable into itself would feed back; a Hands-Free device must never be opened
                            if (outGuid == cable) { Log("CABLE Input is the default device: make the headphones the default"); continue; }
                            if (HandsFree(outGuid)) { Log("the default device is a Hands-Free (call) device: not used"); continue; }
                            sink = new Sink(en, outGuid, src.Rate); Log("playing to " + (Prop(outGuid, IFACE) ?? outGuid));
                        }
                        sink.Write(st, n);
                    }
                    if (active && now - lastSound > IDLE_MS) { active = false; if (sink != null) sink.Pause(); }
                }
            } finally { if (sink != null) sink.Dispose(); }
        }
    }

    // Level of every channel as read from CABLE Input. With the virtualiser working, a 7.1 test signal
    // arrives on channels 1-2 only.
    static int Probe(IMMDeviceEnumerator en, int seconds, string file, string guid) {
        var sb = new StringBuilder(); int code = 0;
        try {
            using (var src = new Source(en, FindCable(guid))) {
                var sum = new double[src.Channels]; long frames = 0, wakes = 0; int t0 = Environment.TickCount;
                while (Environment.TickCount - t0 < seconds * 1000) {
                    src.Wait(200); wakes++;
                    while (src.Read()) { frames += src.Frames; for (int i = 0, k = src.Frames * src.Channels; i < k; i++) { double v = src.Buf[i]; sum[i % src.Channels] += v * v; } }
                }
                sb.AppendLine("channels=" + src.Channels); sb.AppendLine("rate=" + src.Rate); sb.AppendLine("frames=" + frames); sb.AppendLine("wakes=" + wakes);
                for (int c = 0; c < src.Channels; c++)
                    sb.AppendLine("ch" + (c + 1) + "_dB=" + (frames == 0 || sum[c] <= 0 ? "-999" : (10 * Math.Log10(sum[c] / frames)).ToString("0.0", CultureInfo.InvariantCulture)));
            }
        } catch (Exception e) { sb.AppendLine("error=" + e.Message); code = 1; }
        File.WriteAllText(file, sb.ToString());
        return code;
    }
}
