"""A Windows computer without a graphics card, as virtual machines and servers are: does the visitor see the other computer's screen? The released 0.1.2 and this version, one after the other."""
import urllib.request
from win32 import *

H = {}
MINE = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / "Orbitdesk" / "orbitdesk.exe"


def guid(s):
    import uuid
    return (C.c_byte * 16).from_buffer_copy(uuid.UUID(s).bytes_le)


@part
def begin():
    set_resolution(1920, 1080)
    tesseract()
    server()
    ps("Get-CimInstance Win32_VideoController | Format-List Name, VideoProcessor, DriverVersion, Status")
    d = C.c_void_p()
    # What Windows itself can do here: Direct3D 12 on the first adapter and on its software one, Direct3D 11 in hardware and software.
    r = {}
    try:
        d12, dxgi, d11 = C.WinDLL("d3d12"), C.WinDLL("dxgi"), C.WinDLL("d3d11")
        r["Direct3D 12, first adapter"] = hex(d12.D3D12CreateDevice(None, 0xB000, C.byref(guid("189819f1-1db6-4b57-be54-1821339b85f7")), C.byref(d)) & 0xFFFFFFFF)
        for n, t in (("hardware", 1), ("software (WARP)", 5)):
            r[f"Direct3D 11, {n}"] = hex(d11.D3D11CreateDevice(None, t, None, 0, None, 0, 7, C.byref(d), None, None) & 0xFFFFFFFF)
    except Exception as e:
        r["error"] = repr(e)
    note("what Windows can do on this machine (0x0 is yes)", r)
    H["p"], H["id"] = host("host")
    v = visitor("v", H["id"], "--wait", "1", "--snapshot", OUT / "nogpu-truth.png")
    v.done(40)
    check(mostly(OUT / "nogpu-truth.png")[1] > 3, "the picture that is sent isn't black", mostly(OUT / "nogpu-truth.png"))
    S = H["setup"] = WORK / "released-0.1.2-setup.exe"
    urllib.request.urlretrieve("https://github.com/FablePeak/orbitdesk/releases/download/v0.1.2/orbitdesk-0.1.2-windows-x86_64-setup.exe", S)
    subprocess.run([str(S), "/S", "/CURRENTUSER", "/NORUN"])


def session(exe, name):
    """A session in the program's window; gives the spread of colours where the other screen is shown."""
    quiet_config(name)
    p = Proc([exe], name, dict(env_of(name), RUST_LOG="info,nsh_engine=debug,wgpu_core=info,wgpu_hal=debug,naga=warn"))
    w = until(lambda: next((w for w in windows(p.pid) if w[3].startswith("Orbitdesk") and w[4][2] > 400), None), 30)
    if not w:
        check(False, f"{name}: a window", p.text()[-500:])
        return None
    time.sleep(3)
    u.SetWindowPos(w[0], W.HWND(0), 0, 0, 0, 0, 0x1)
    send(key_event(0x87), key_event(0x87, flags=2))
    u.SetForegroundWindow(w[0])
    time.sleep(1)
    r = W.RECT()
    u.GetWindowRect(w[0], C.byref(r))
    box = (max(r.left, 0), max(r.top, 0), r.right, r.bottom)
    a = until(lambda: where(shot("look"), "Enter Remote ID", box=box), 15, 0.5)
    shot(f"{name}-home")
    if not a:
        check(False, f"{name}: the box for the ID", text_of(shot("look"), box=box)[:300])
        return None
    click_at(*a)
    type_text(H["id"])
    since = len(p.text())
    keys("enter", 1.5)
    if until(lambda: where(shot("look"), "Password", box=box), 8, 0.5) and not re.search("connected to", p.text()[since:]):
        type_text(PW)
        keys("enter", 1)
    ok = until(lambda: re.search(r"connected to", p.text()[since:]), 20)
    check(ok, f"{name}: connected", p.text()[since:][-300:])
    time.sleep(5)
    f = shot(f"{name}-session")
    m = mostly(f, (box[0] + 100, box[1] + 230, box[2] - 40, box[3] - 40))
    say("\n".join(l for l in p.text().splitlines() if re.search(r"adapter|GPU|dx12|d3d|gles|Direct", l))[:6000])
    return m, p, box


@part
def the_released_one():
    r = session(MINE, "nogpu-012")
    if r:
        check(r[0][1] > 3, "0.1.2 shows the other computer's screen", r[0])
        r[1].kill()


@part
def this_one():
    r = session(app(), "nogpu-new")
    if r:
        check(r[0][1] > 3, "this version shows the other computer's screen", r[0])
        r[1].kill()


@part
def plate_without_it():
    """Home with computers on it, where the plate can't be drawn."""
    names = ["Office PC", "Studio Mac", "Reception", "Warehouse", "Accounts"]
    t = int(time.time())
    quiet_config("plate", recent=[str(100000001 + i) for i in range(5)], peers={str(100000001 + i): dict(alias=n, hostname=n, username="", os="windows", favorite=False, last=t - 60 * i) for i, n in enumerate(names)})
    w = Win("plate")
    time.sleep(2)
    f = shot("nogpu-plate")
    seen = [n for n in names if where(f, n, box=w.box())]
    check(len(seen) == 5, "every computer can be seen by name", seen)
    p = where(f, names[2], box=w.box())
    if p:
        click_at(*p, wait=2)
        shot("nogpu-plate-picked")
    w.p.stop()


if __name__ == "__main__":
    main()
