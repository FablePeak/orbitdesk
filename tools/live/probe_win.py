"""What a Windows machine at GitHub can do: session, screen, input, sound, printer."""
import ctypes as C, os, pathlib, subprocess, sys
subprocess.run([sys.executable, "-m", "pip", "install", "-q", "pillow"], check=True)
from PIL import ImageGrab
out = pathlib.Path("out"); out.mkdir(exist_ok=True)
u, k, w = C.windll.user32, C.windll.kernel32, C.windll.wtsapi32
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
sid = C.c_uint(); k.ProcessIdToSessionId(k.GetCurrentProcessId(), C.byref(sid))
print("session", sid.value, "console session", k.WTSGetActiveConsoleSessionId())
def ps(s, t=120):
    try:
        r = subprocess.run(["powershell", "-NoProfile", "-Command", s], capture_output=True, text=True, timeout=t)
        print(f"--- {s}\n{r.stdout.strip()}\n{r.stderr.strip()[:600]}")
    except Exception as e: print("---", s, e)
ps("whoami /all | Select-String 'Label|Administrators|S-1-5-4|S-1-5-6|Name'")
ps("query user; query session; [Environment]::OSVersion.Version.ToString()")
ps("Get-CimInstance Win32_VideoController | fl Name,CurrentHorizontalResolution,CurrentVerticalResolution,DriverVersion")
ps("Get-CimInstance Win32_DesktopMonitor | fl Name,ScreenWidth")
class DM(C.Structure):
    _fields_ = [("n", C.c_wchar*32), ("v", C.c_ushort), ("dv", C.c_ushort), ("sz", C.c_ushort), ("ex", C.c_ushort), ("f", C.c_uint), ("x", C.c_int), ("y", C.c_int), ("o", C.c_uint), ("fo", C.c_uint),
                ("c", C.c_short), ("d", C.c_short), ("yr", C.c_short), ("tt", C.c_short), ("col", C.c_short), ("fn", C.c_wchar*32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("df", C.c_uint), ("hz", C.c_uint)] + [(f"r{i}", C.c_uint) for i in range(8)]
m = DM(); m.sz = C.sizeof(DM); i = 0; modes = set()
while u.EnumDisplaySettingsW(None, i, C.byref(m)): modes.add((m.w, m.h)); i += 1
print("modes", sorted(modes))
im = ImageGrab.grab(all_screens=True); im.save(out / "before.png"); print("grab", im.size, im.convert("L").getextrema())
m = DM(); m.sz = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(m)); print("now", m.w, m.h, m.bpp)
for want in ((1920, 1080), (1600, 900), (1280, 800)):
    if want in modes:
        m.w, m.h = want; m.f = 0x180000; print("change to", want, u.ChangeDisplaySettingsExW(None, C.byref(m), None, 0, None)); break
p = C.wintypes.POINT() if hasattr(C, "wintypes") else None
import ctypes.wintypes as W
p = W.POINT(); print("SetCursorPos", u.SetCursorPos(200, 200), u.GetCursorPos(C.byref(p)), p.x, p.y)
np = subprocess.Popen(["notepad.exe"]); import time; time.sleep(3)
u.keybd_event(0x48, 0, 0, 0); u.keybd_event(0x48, 0, 2, 0); time.sleep(1)
im = ImageGrab.grab(all_screens=True); im.save(out / "after.png"); print("grab", im.size, im.convert("L").getextrema())
ps("Get-Printer | ft Name,DriverName,PortName -auto; Get-PrinterDriver | ft Name; Get-Service Spooler,Audiosrv,AudioEndpointBuilder,TermService | ft Name,Status,StartType; Get-PnpDevice -Class AudioEndpoint,MEDIA -ErrorAction SilentlyContinue | ft FriendlyName,Status,Class")
ps("Get-CimInstance Win32_SoundDevice | ft Name,Status; Test-Path C:\\Windows\\System32\\mstsc.exe; (Get-ItemProperty HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System | fl EnableLUA,ConsentPromptBehaviorAdmin,SoftwareSASGeneration,PromptOnSecureDesktop)")
ps("Get-Command choco,wix,dotnet,node,cargo,pwsh -ErrorAction SilentlyContinue | ft Name,Version; Get-PSDrive -PSProvider FileSystem | ft Name,Free; (Get-CimInstance Win32_Processor).NumberOfLogicalProcessors")
ps("Get-ItemProperty 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon' | fl AutoAdminLogon,DefaultUserName,DefaultDomainName; Get-MpComputerStatus | fl RealTimeProtectionEnabled,AntivirusEnabled; Get-CimInstance Win32_Process | ? SessionId -eq 1 | ft Name,ProcessId -auto")
ps("Get-AppxPackage Microsoft.MicrosoftEdge.Stable | fl Version; cmd /c assoc .pdf; Get-WindowsOptionalFeature -Online | ? FeatureName -match 'print' | ft FeatureName,State")
np.kill()
