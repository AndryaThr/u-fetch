# Lance un programme sur un bureau Windows à part : ses fenêtres ne s'affichent pas
# et ne prennent pas le focus. Usage : hidden.ps1 "<ligne de commande>"
param([Parameter(Mandatory)][string]$CommandLine)
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class HiddenDesktop {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo {
        public int size; string reserved; public string desktop; string title;
        int x, y, width, height, columns, rows, fill; public int flags;
        short show, reservedSize; IntPtr reservedBytes;
        public IntPtr input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInformation { public IntPtr process, thread; int id, threadId; }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcess(string application, string command, IntPtr process, IntPtr thread,
        bool inherit, uint flags, IntPtr environment, string directory, ref StartupInfo startup, out ProcessInformation created);
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int which);
    [DllImport("kernel32.dll")] static extern bool SetHandleInformation(IntPtr handle, int mask, int flags);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out int code);

    static IntPtr Inherited(int which) {
        IntPtr handle = GetStdHandle(which);
        SetHandleInformation(handle, 1, 1);
        return handle;
    }

    public static int Run(string command) {
        const uint GenericAll = 0x10000000, NoWindow = 0x08000000;
        string name = "u-fetch-" + Guid.NewGuid().ToString("N");
        // Le bureau disparaît avec le dernier programme qui l'utilise.
        if (CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, GenericAll, IntPtr.Zero) == IntPtr.Zero)
            throw new Win32Exception();
        StartupInfo startup = new StartupInfo();
        startup.size = Marshal.SizeOf(typeof(StartupInfo));
        startup.desktop = name;
        startup.flags = 0x100;
        startup.input = Inherited(-10);
        startup.output = Inherited(-11);
        startup.error = Inherited(-12);
        ProcessInformation created;
        if (!CreateProcess(null, command, IntPtr.Zero, IntPtr.Zero, true, NoWindow, IntPtr.Zero, null, ref startup, out created))
            throw new Win32Exception();
        WaitForSingleObject(created.process, uint.MaxValue);
        int code;
        GetExitCodeProcess(created.process, out code);
        return code;
    }
}
'@
exit [HiddenDesktop]::Run($CommandLine)
