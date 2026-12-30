"""Prueba la versión Rust de PunteroDidactico en un escritorio oculto.

Abre el .exe con --prueba y un APPDATA temporal en un escritorio de Windows
que no se ve, hace clic en Configuración, prueba las teclas y las ventanitas
de color y carpeta, y mide tiempos y memoria.

Uso: python prueba_rust_oculta.py EXE CARPETA_SALIDA [sin-dialogos]
"""
import ctypes
import json
import os
import shutil
import sys
import time
from ctypes import wintypes
from pathlib import Path

EXE = sys.argv[1]
SAL = Path(sys.argv[2])
SIN_DIALOGOS = len(sys.argv) > 3 and sys.argv[3] == "sin-dialogos"
shutil.rmtree(SAL, ignore_errors=True)
SAL.mkdir(parents=True)
APPDATA = SAL / "appdata"
APPDATA.mkdir()
AJ = APPDATA / "PunteroDidactico" / "ajustes.json"

u32 = ctypes.WinDLL("user32", use_last_error=True)
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
psapi = ctypes.WinDLL("psapi")
gdi = ctypes.WinDLL("gdi32")

H = ctypes.c_void_p
u32.CreateDesktopW.restype = H
u32.CreateDesktopW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR, H, wintypes.DWORD, wintypes.DWORD, H]
u32.SetThreadDesktop.argtypes = [H]
u32.CloseDesktop.argtypes = [H]
u32.FindWindowW.restype = H
u32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
u32.PostMessageW.argtypes = [H, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
u32.SendMessageW.argtypes = [H, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
u32.SendMessageW.restype = ctypes.c_ssize_t
u32.IsWindowVisible.argtypes = [H]
u32.IsWindow.argtypes = [H]
u32.GetClientRect.argtypes = [H, ctypes.POINTER(wintypes.RECT)]
u32.GetWindowTextW.argtypes = [H, wintypes.LPWSTR, ctypes.c_int]
u32.GetDlgItem.argtypes = [H, ctypes.c_int]
u32.GetDlgItem.restype = H
u32.GetGuiResources.argtypes = [H, wintypes.DWORD]
u32.GetGuiResources.restype = wintypes.DWORD
u32.PrintWindow.argtypes = [H, H, wintypes.UINT]
ENUM = ctypes.WINFUNCTYPE(wintypes.BOOL, H, ctypes.c_ssize_t)
u32.EnumWindows.argtypes = [ENUM, ctypes.c_ssize_t]
u32.GetClassNameW.argtypes = [H, wintypes.LPWSTR, ctypes.c_int]
k32.WaitForSingleObject.argtypes = [H, wintypes.DWORD]
k32.GetExitCodeProcess.argtypes = [H, ctypes.POINTER(wintypes.DWORD)]
k32.TerminateProcess.argtypes = [H, wintypes.UINT]
k32.CloseHandle.argtypes = [H]
k32.GetProcessTimes.argtypes = [H] + [ctypes.POINTER(wintypes.FILETIME)] * 4


class PMC(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [
        (n, ctypes.c_size_t) for n in (
            "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage", "QuotaPagedPoolUsage",
            "QuotaPeakNonPagedPoolUsage", "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage",
            "PrivateUsage")]


psapi.GetProcessMemoryInfo.argtypes = [H, ctypes.POINTER(PMC), wintypes.DWORD]


class SI(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("lpReserved", wintypes.LPWSTR), ("lpDesktop", wintypes.LPWSTR),
                ("lpTitle", wintypes.LPWSTR), ("dwX", wintypes.DWORD), ("dwY", wintypes.DWORD),
                ("dwXSize", wintypes.DWORD), ("dwYSize", wintypes.DWORD), ("dwXCountChars", wintypes.DWORD),
                ("dwYCountChars", wintypes.DWORD), ("dwFillAttribute", wintypes.DWORD),
                ("dwFlags", wintypes.DWORD), ("wShowWindow", wintypes.WORD), ("cbReserved2", wintypes.WORD),
                ("lpReserved2", H), ("hStdInput", H), ("hStdOutput", H), ("hStdError", H)]


class PI(ctypes.Structure):
    _fields_ = [("hProcess", H), ("hThread", H), ("dwProcessId", wintypes.DWORD), ("dwThreadId", wintypes.DWORD)]


k32.CreateProcessW.argtypes = [wintypes.LPCWSTR, wintypes.LPWSTR, H, H, wintypes.BOOL, wintypes.DWORD,
                               ctypes.c_wchar_p, wintypes.LPCWSTR, ctypes.POINTER(SI), ctypes.POINTER(PI)]

ESCRITORIO = "PunteroRustPrueba"
hd = u32.CreateDesktopW(ESCRITORIO, None, None, 0, 0x10000000, None)
assert hd, "no se pudo crear el escritorio oculto"
assert u32.SetThreadDesktop(hd), "no se pudo pasar al escritorio oculto"

WM_APP = 0x8000
WM_APP_ACCION = WM_APP + 3
WM_APP_PRUEBA_TECLA = WM_APP + 11
WM_CLOSE, WM_COMMAND, WM_KEYDOWN, WM_SETTEXT = 0x10, 0x111, 0x100, 0x0C
WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE = 0x201, 0x202, 0x200

informe = []
fallas = []


def nota(t):
    print(t)
    informe.append(t)


def ok(cond, t):
    nota(("ok     " if cond else "FALLA  ") + t)
    if not cond:
        fallas.append(t)


# ---------------------------------------------------------------- abrir
env = {k: v for k, v in os.environ.items()}
env["APPDATA"] = str(APPDATA)
bloque = "".join(f"{k}={v}\0" for k, v in sorted(env.items(), key=lambda kv: kv[0].upper())) + "\0"
si = SI()
si.cb = ctypes.sizeof(SI)
si.lpDesktop = ESCRITORIO
pi = PI()
cmd = ctypes.create_unicode_buffer(f'"{EXE}" --prueba')
t0 = time.perf_counter()
assert k32.CreateProcessW(None, cmd, None, None, False, 0x400, bloque, None, ctypes.byref(si), ctypes.byref(pi)), \
    f"CreateProcess falló {ctypes.get_last_error()}"
proc = pi.hProcess


def ventana(clase=None, titulo=None, espera=5.0, visible=True):
    fin = time.perf_counter() + espera
    while time.perf_counter() < fin:
        h = u32.FindWindowW(clase, titulo)
        if h and (not visible or u32.IsWindowVisible(h)):
            return h
        time.sleep(0.005)
    return None


def memoria():
    m = PMC()
    m.cb = ctypes.sizeof(PMC)
    psapi.GetProcessMemoryInfo(proc, ctypes.byref(m), m.cb)
    return m.WorkingSetSize / 2**20, m.PrivateUsage / 2**20, m.PeakWorkingSetSize / 2**20


def cpu():
    a, b, c, d = (wintypes.FILETIME() for _ in range(4))
    k32.GetProcessTimes(proc, ctypes.byref(a), ctypes.byref(b), ctypes.byref(c), ctypes.byref(d))
    v = lambda f: (f.dwHighDateTime << 32 | f.dwLowDateTime) / 1e7
    return v(c) + v(d)


def objetos():
    return u32.GetGuiResources(proc, 0), u32.GetGuiResources(proc, 1)


barra = ventana("PunteroDidacticoBarra", espera=10)
t_barra = time.perf_counter() - t0
ok(barra is not None, f"la barra aparece en {t_barra * 1000:.0f} ms (antes ~1000 ms)")
principal = ventana("PunteroDidacticoPrincipal", visible=False)
ok(principal is not None, "ventana principal")

time.sleep(2.0)
c0 = cpu()
time.sleep(10.0)
c1 = cpu()
ws, priv, pico = memoria()
nota(f"reposo (12 s): {ws:.1f} MB en uso, {priv:.1f} MB privada; CPU en 10 s quieto: {(c1 - c0) * 1000:.0f} ms;"
     f" objetos GDI/USER {objetos()}")
ok(ws < 15, f"RAM en reposo menor de 15 MB ({ws:.1f} MB; antes 40 MB)")
ok(c1 - c0 < 0.05, "en reposo casi no usa CPU (antes despertaba 66 veces por segundo)")


def json_aj():
    try:
        return json.loads(AJ.read_text(encoding="utf-8"))
    except Exception:
        return {}


def foto(h, nombre):
    r = wintypes.RECT()
    u32.GetClientRect(h, ctypes.byref(r))
    w, hh = r.right, r.bottom
    if w <= 0 or hh <= 0:
        nota(f"(sin foto {nombre}: la ventana no está)")
        return None
    try:
        from PIL import Image
    except ImportError:
        return
    dc = u32.GetDC(None)
    gdi.CreateCompatibleDC.restype = H
    gdi.CreateCompatibleBitmap.restype = H
    gdi.CreateCompatibleDC.argtypes = [H]
    gdi.CreateCompatibleBitmap.argtypes = [H, ctypes.c_int, ctypes.c_int]
    gdi.SelectObject.argtypes = [H, H]
    gdi.GetDIBits.argtypes = [H, H, wintypes.UINT, wintypes.UINT, H, H, wintypes.UINT]
    gdi.DeleteObject.argtypes = [H]
    gdi.DeleteDC.argtypes = [H]
    u32.ReleaseDC.argtypes = [H, H]
    mdc = gdi.CreateCompatibleDC(dc)
    bmp = gdi.CreateCompatibleBitmap(dc, w, hh)
    gdi.SelectObject(mdc, bmp)
    u32.PrintWindow(h, mdc, 1 | 2)

    class BIH(ctypes.Structure):
        _fields_ = [("biSize", wintypes.DWORD), ("biWidth", ctypes.c_long), ("biHeight", ctypes.c_long),
                    ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
                    ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", ctypes.c_long),
                    ("biYPelsPerMeter", ctypes.c_long), ("biClrUsed", wintypes.DWORD),
                    ("biClrImportant", wintypes.DWORD)]

    bi = BIH()
    bi.biSize = ctypes.sizeof(BIH)
    bi.biWidth, bi.biHeight, bi.biPlanes, bi.biBitCount = w, -hh, 1, 32
    buf = ctypes.create_string_buffer(w * hh * 4)
    gdi.GetDIBits(mdc, bmp, 0, hh, buf, ctypes.byref(bi), 0)
    gdi.DeleteObject(bmp)
    gdi.DeleteDC(mdc)
    u32.ReleaseDC(None, dc)
    im = Image.frombuffer("RGBA", (w, hh), buf.raw, "raw", "BGRA", 0, 1).convert("RGB")
    im.save(SAL / f"{nombre}.png")
    return im


def clic(h, x, y, espera=0.15):
    x, y = round(x * K / 1.75), round(y * K / 1.75)
    lp = (y << 16) | (x & 0xFFFF)
    u32.PostMessageW(h, WM_MOUSEMOVE, 0, lp)
    u32.PostMessageW(h, WM_LBUTTONDOWN, 1, lp)
    u32.PostMessageW(h, WM_LBUTTONUP, 0, lp)
    time.sleep(espera)


def arrastrar(h, x0, y, x1, espera=0.2):
    x0, y, x1 = round(x0 * K / 1.75), round(y * K / 1.75), round(x1 * K / 1.75)
    u32.PostMessageW(h, WM_LBUTTONDOWN, 1, (y << 16) | x0)
    time.sleep(0.05)
    u32.PostMessageW(h, WM_MOUSEMOVE, 1, (y << 16) | x1)
    time.sleep(0.05)
    u32.PostMessageW(h, WM_LBUTTONUP, 0, (y << 16) | x1)
    time.sleep(espera)


def dialogo(titulo, espera=5.0):
    if SIN_DIALOGOS:
        return None
    return ventana("#32770", titulo, espera=espera)


# ---------------------------------------------------------------- Configuración
t0 = time.perf_counter()
u32.PostMessageW(principal, WM_APP_ACCION, 8, 0)
cfg = ventana("PunteroDidacticoConfig")
t_cfg = time.perf_counter() - t0
ok(cfg is not None, f"Configuración abre en {t_cfg * 1000:.0f} ms")
if cfg is None:
    k32.TerminateProcess(proc, 1)
    sys.exit(1)
time.sleep(0.3)
r = wintypes.RECT()
u32.GetClientRect(cfg, ctypes.byref(r))
K = r.right / 900
ok(r.bottom == round(680 * K), f"área de dibujo {r.right}x{r.bottom}: 900x680 a escala {K:.2f}")
ws_c, priv_c, _ = memoria()
nota(f"con Configuración abierta: {ws_c:.1f} MB en uso, {priv_c:.1f} MB privada")
foto(cfg, "c1_general")

# General
clic(cfg, 1020, 487)
ok(json_aj().get("barra_lado") == "izquierda", "Dónde aparece: A la izquierda se guarda")
clic(cfg, 1078, 561)
ok(json_aj().get("barra_tam") == "grande", "Tamaño de los botones: Grande se guarda")
clic(cfg, 850, 636)
ok(json_aj().get("barra_transparente") is False, "Cuando no la uso: Se queda igual se guarda")
clic(cfg, 1461, 274)
ok(json_aj().get("mostrar_barra_al_abrir") is False, "Mostrar la barra al abrirlo: se apaga y se guarda")
clic(cfg, 1124, 838)
ok(json_aj().get("tema") == "oscuro", "Tema: Oscuro se guarda")
im = foto(cfg, "c2_general_oscuro")
if im:
    ok(sum(im.getpixel((round(800 * K / 1.75), round(1050 * K / 1.75)))) < 150, "la ventana se ve oscura tras elegir Oscuro")
if not SIN_DIALOGOS:
    clic(cfg, 1210, 912, espera=0.3)
d = dialogo("Dónde guardar las fotos anotadas")
ok(d is not None, "Cambiar... abre la ventanita para elegir carpeta")
if d:
    u32.PostMessageW(d, WM_COMMAND, 2, 0)
    time.sleep(0.4)
    ok(u32.IsWindow(cfg) and not u32.IsWindow(d), "al cancelarla vuelve a Configuración sin cambiar nada")

# Atajos
clic(cfg, 150, 132)
foto(cfg, "c3_atajos")
clic(cfg, 1436, 248)
foto(cfg, "c4_capturando")
u32.PostMessageW(cfg, WM_APP_PRUEBA_TECLA, 0x4B, 3)
time.sleep(0.2)
ok(json_aj().get("atajos", {}).get("laser") == "Ctrl+Alt+K", "Puntero láser pasa a Ctrl+Alt+K")
clic(cfg, 1436, 320)
u32.PostMessageW(cfg, WM_APP_PRUEBA_TECLA, 0x4D, 3)
time.sleep(0.2)
ok(json_aj().get("atajos", {}).get("pen") == "Ctrl+Alt+P", "Ctrl+Alt+M para Marcador se rechaza (ya es de la barra)")
foto(cfg, "c5_aviso_repetido")
u32.PostMessageW(cfg, WM_APP_PRUEBA_TECLA, 0x4B, 0)
time.sleep(0.2)
ok(json_aj().get("atajos", {}).get("pen") == "Ctrl+Alt+P", "una K sola se rechaza")
u32.PostMessageW(cfg, WM_KEYDOWN, 0x1B, 0)
time.sleep(0.2)
foto(cfg, "c6_tras_esc")
clic(cfg, 1418, 89)
ok(json_aj().get("atajos", {}).get("laser") == "Ctrl+Alt+L", "Volver a los de fábrica devuelve Ctrl+Alt+L")

# Herramientas
clic(cfg, 150, 203)
clic(cfg, 546, 364)
ok(json_aj().get("laser_color", "").upper() == "#22C55E", "color del láser verde")
clic(cfg, 1338, 553)
ok(json_aj().get("dibujo_en_vivo") is True, "Mientras dibujas, la pantalla: Sigue en vivo se guarda")
clic(cfg, 1132, 553)
ok(json_aj().get("dibujo_en_vivo") is False, "y Se queda quieta también")
clic(cfg, 1132, 844)
ok(json_aj().get("zoom_inicial") == 3, "lupa 3x")
antes = json_aj().get("estela", True)
clic(cfg, 886, 580)
ok(json_aj().get("estela") == (not antes), "estela se apaga y prende")
arrastrar(cfg, 448, 476, 960)
ok(json_aj().get("laser_tam") == 80, f"tamaño del punto al máximo arrastrando ({json_aj().get('laser_tam')})")
arrastrar(cfg, 906, 476, 380)
ok(json_aj().get("laser_tam") == 14, f"y al mínimo ({json_aj().get('laser_tam')})")
arrastrar(cfg, 1022, 434, 1540)
ok(json_aj().get("grosor") == 20, f"grosor al abrir al máximo ({json_aj().get('grosor')})")
foto(cfg, "c7_herramientas")
if not SIN_DIALOGOS:
    clic(cfg, 769, 365, espera=0.3)
d = dialogo("Color del láser")
ok(d is not None, "Otro... abre la ventanita de color con su título")
if d:
    leido = []
    for idc, v in ((706, "18"), (707, "52"), (708, "86")):
        e = u32.GetDlgItem(d, idc)
        buf = ctypes.create_unicode_buffer(v)
        u32.SendMessageW(e, WM_SETTEXT, 0, ctypes.addressof(buf))
        out = ctypes.create_unicode_buffer(32)
        u32.GetWindowTextW(e, out, 32)
        leido.append((idc, bool(e), out.value))
    tono = ctypes.create_unicode_buffer(32)
    u32.GetWindowTextW(u32.GetDlgItem(d, 703), tono, 32)
    nota(f"      casillas de la ventanita: {leido}, tono {tono.value}")
    u32.PostMessageW(d, WM_COMMAND, 1, 0)
    time.sleep(0.4)
    ok(json_aj().get("laser_color", "").upper() == "#123456", f"el color elegido se guarda ({json_aj().get('laser_color')})")
if not SIN_DIALOGOS:
    clic(cfg, 1049, 234, espera=0.3)
d = dialogo("Color 1")
ok(d is not None, "tocar el color 1 abre la ventanita 'Color 1'")
if d:
    u32.PostMessageW(d, WM_COMMAND, 2, 0)
    time.sleep(0.3)
if not SIN_DIALOGOS:
    clic(cfg, 1324, 330, espera=0.3)
d = dialogo("Color del resaltador")
ok(d is not None, "Cambiar del resaltador abre 'Color del resaltador'")
if d:
    u32.PostMessageW(d, WM_COMMAND, 2, 0)
    time.sleep(0.3)

# Guía y cerrar
clic(cfg, 150, 274)
foto(cfg, "c8_guia")
clic(cfg, 1481, 1140, espera=0.4)
ok(not u32.IsWindow(cfg), "Listo cierra Configuración")
time.sleep(2.5)
ws2, priv2, pico2 = memoria()
nota(f"tras cerrarla: {ws2:.1f} MB en uso, {priv2:.1f} MB privada (pico {pico2:.1f} MB)")

# Abrir y cerrar otra vez (con la X), para ver que no se acumula nada
for i in range(5):
    u32.PostMessageW(principal, WM_APP_ACCION, 8, 0)
    c = ventana("PunteroDidacticoConfig")
    u32.PostMessageW(c, WM_CLOSE, 0, 0)
    time.sleep(0.3)
time.sleep(2.5)
ws3, priv3, _ = memoria()
nota(f"tras abrirla y cerrarla 5 veces más: {ws3:.1f} MB en uso, {priv3:.1f} MB privada; objetos {objetos()}")
ok(priv3 < priv2 + 2, "abrir y cerrar no va dejando memoria")

# ---------------------------------------------------------------- salir
u32.PostMessageW(principal, WM_APP_ACCION, 9, 0)
k32.WaitForSingleObject(proc, 5000)
cod = wintypes.DWORD()
k32.GetExitCodeProcess(proc, ctypes.byref(cod))
ok(cod.value == 0, f"Cerrar el programa sale bien (código {cod.value})")
if cod.value == 259:
    k32.TerminateProcess(proc, 1)
log = APPDATA / "PunteroDidactico" / "errores.log"
ok(not log.exists(), "sin errores.log")
k32.CloseHandle(proc)
k32.CloseHandle(pi.hThread)

nota("")
nota("Todo bien" if not fallas else f"{len(fallas)} fallas")
(SAL / "resultado.txt").write_text("\n".join(informe), encoding="utf-8")
