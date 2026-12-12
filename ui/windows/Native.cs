global using System;
global using System.IO;
global using System.Linq;
global using System.Windows;
global using System.Windows.Media;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Windows.Threading;

namespace TokenPet;

internal static class Native
{
    const string Library = "tokencat_ffi";
    const string FileName = Library + ".dll";
    const CallingConvention C = CallingConvention.Cdecl;
    internal static string DirectoryPath => Path.Combine(
        Environment.GetEnvironmentVariable("LOCALAPPDATA")
        ?? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "TokenCat");
    internal static string Executable => Environment.ProcessPath!;
    internal static string Version => Marshal.PtrToStringUTF8(tokencat_version())!;

    internal static void Load()
    {
        var assembly = typeof(Native).Assembly;
        using var resource = assembly.GetManifestResourceStream(FileName);
        var path = Path.Combine(AppContext.BaseDirectory, FileName);
        if (resource != null)
        {
            var version = assembly.GetName().Version!.ToString(3);
            var folder = Directory.CreateDirectory(Path.Combine(DirectoryPath, "native", version));
            path = Path.Combine(folder.FullName, FileName);
            var digest = SHA256.HashData(resource);
            if (!File.Exists(path) || !Matches(path, digest))
            {
                var temp = path + "." + Guid.NewGuid() + ".tmp";
                try
                {
                    resource.Position = 0;
                    using (var output = File.Create(temp)) resource.CopyTo(output);
                    try { File.Move(temp, path, true); }
                    catch (IOException) when (File.Exists(path) && Matches(path, digest)) { }
                }
                finally { File.Delete(temp); }
            }
        }
        var module = NativeLibrary.Load(path);
        NativeLibrary.SetDllImportResolver(assembly, (name, _, _) => name == Library ? module : 0);
    }

    static bool Matches(string path, byte[] digest)
    {
        using var file = File.OpenRead(path);
        return SHA256.HashData(file).SequenceEqual(digest);
    }

    [UnmanagedFunctionPointer(C)]
    internal delegate void SnapshotCallback(nint json, nint data);

    [DllImport(Library, CallingConvention = C)]
    internal static extern nint tokencat_start(out nint error);
    [DllImport(Library, CallingConvention = C)]
    internal static extern void tokencat_set_snapshot_callback(nint handle, SnapshotCallback? callback, nint data);
    [DllImport(Library, CallingConvention = C)]
    internal static extern nint tokencat_snapshot_json(nint handle);
    [DllImport(Library, CallingConvention = C)]
    internal static extern nint tokencat_metrics_json(nint handle);
    [DllImport(Library, CallingConvention = C)]
    internal static extern nint tokencat_config_json(nint handle);
    [DllImport(Library, CallingConvention = C)]
    internal static extern int tokencat_save_config_json(nint handle, [MarshalAs(UnmanagedType.LPUTF8Str)] string json, out nint error);
    [DllImport(Library, CallingConvention = C)]
    internal static extern nint tokencat_check_update_json(nint handle, out nint error);
    [DllImport(Library, CallingConvention = C)]
    internal static extern int tokencat_apply_update(nint handle, [MarshalAs(UnmanagedType.LPUTF8Str)] string target,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string version, out nint error);
    [DllImport(Library, CallingConvention = C)]
    internal static extern int tokencat_run_self_test(out nint report);
    [DllImport(Library, CallingConvention = C)]
    static extern void tokencat_handle_startup_args(int argc, [In] nint[] argv,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string target);
    [DllImport(Library, CallingConvention = C)]
    static extern nint tokencat_version();
    [DllImport(Library, CallingConvention = C)]
    static extern void tokencat_string_free(nint text);
    [DllImport(Library, CallingConvention = C)]
    internal static extern void tokencat_shutdown(nint handle);

    internal static void Startup(string[] args)
    {
        var strings = Array.ConvertAll(args, Marshal.StringToCoTaskMemUTF8);
        try { tokencat_handle_startup_args(strings.Length, strings, Executable); }
        finally { Array.ForEach(strings, Marshal.FreeCoTaskMem); }
    }

    internal static string Take(nint ptr)
    {
        if (ptr == 0) throw new InvalidOperationException("TokenCat FFI returned null.");
        try { return Marshal.PtrToStringUTF8(ptr)!; }
        finally { tokencat_string_free(ptr); }
    }
}

internal sealed class Core : IDisposable
{
    readonly Native.SnapshotCallback callback;
    nint handle;

    internal Core(Dispatcher dispatcher, Action<Snapshot> receive)
    {
        callback = (ptr, _) =>
        {
            // Rust owns the buffer only for this call. Never wait on the dispatcher here.
            try
            {
                var json = Marshal.PtrToStringUTF8(ptr)!;
                dispatcher.InvokeAsync(() =>
                {
                    if (handle != 0) receive(Wire.Read<Snapshot>(json));
                }, DispatcherPriority.Background);
            }
            catch (Exception ex) { System.Diagnostics.Debug.WriteLine(ex); }
        };
        handle = Native.tokencat_start(out var error);
        if (handle == 0) throw new InvalidOperationException(Native.Take(error));
        Native.tokencat_set_snapshot_callback(handle, callback, 0);
    }

    internal Snapshot Snapshot => Wire.Read<Snapshot>(Native.Take(Native.tokencat_snapshot_json(handle)));
    internal Metrics Metrics => Wire.Read<Metrics>(Native.Take(Native.tokencat_metrics_json(handle)));
    internal JsonObject Config => JsonNode.Parse(Native.Take(Native.tokencat_config_json(handle)))!.AsObject();

    internal void Save(string key, JsonNode value)
    {
        var config = Config;
        config[key] = value;
        if (Native.tokencat_save_config_json(handle, config.ToJsonString(), out var error) != 0)
            throw new InvalidOperationException(Native.Take(error));
    }

    internal UpdateInfo Check()
    {
        var json = Native.tokencat_check_update_json(handle, out var error);
        if (json == 0) throw new InvalidOperationException(Native.Take(error));
        return Wire.Read<UpdateInfo>(Native.Take(json));
    }

    internal void Apply()
    {
        if (Native.tokencat_apply_update(handle, Native.Executable, Native.Version, out var error) != 0)
            throw new InvalidOperationException(Native.Take(error));
    }

    public void Dispose()
    {
        if (handle == 0) return;
        Native.tokencat_set_snapshot_callback(handle, null, 0);
        Native.tokencat_shutdown(handle);
        GC.KeepAlive(callback);
        handle = 0;
    }
}
