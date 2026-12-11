using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace TokenCat;

/// True file identity on NTFS (`dwVolumeSerialNumber`, `nFileIndexHigh`, `nFileIndexLow`) via `GetFileInformationByHandle`,
/// immune to NTFS's 15-second creation-time tunneling when a file is replaced in place. Falls back to `CreationTimeUtc.Ticks`
/// on non-Windows platforms or when the handle query is unavailable (such as some virtual/network filesystems).
internal readonly record struct FileIdentity(uint VolumeSerial, ulong FileIndex, long CreationTicks)
{
    public static FileIdentity FromHandle(SafeFileHandle handle, long creationTicks)
    {
        if (OperatingSystem.IsWindows() && GetFileInformationByHandle(handle, out var info))
        {
            var index = ((ulong)info.FileIndexHigh << 32) | info.FileIndexLow;
            if (index != 0) return new(info.VolumeSerialNumber, index, 0);
        }
        return new(0, 0, creationTicks);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ByHandleFileInformation
    {
        public uint FileAttributes;
        public uint CreationTimeLow, CreationTimeHigh;
        public uint LastAccessTimeLow, LastAccessTimeHigh;
        public uint LastWriteTimeLow, LastWriteTimeHigh;
        public uint VolumeSerialNumber;
        public uint FileSizeHigh, FileSizeLow;
        public uint NumberOfLinks;
        public uint FileIndexHigh, FileIndexLow;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    static extern bool GetFileInformationByHandle(SafeFileHandle hFile, out ByHandleFileInformation lpFileInformation);
}
