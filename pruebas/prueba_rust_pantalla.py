"""Prueba en la pantalla real las capas con transparencia de la versión Rust.

Abre una copia con --prueba y un APPDATA temporal (barra a la izquierda),
mira con fotos de la pantalla la barra, el globo, el menú de color, el punto
láser y la barra después de esconderla y mostrarla, y la cierra.

Uso: python prueba_rust_pantalla.py EXE CARPETA_SALIDA

Ojo: sale unos segundos en la pantalla de verdad (barra a la izquierda).
Avisar antes a quien esté usando el computador.
"""
import ctypes
import json
import os
import shutil
import subprocess
import sys
import time
from ctypes import wintypes
from pathlib import Path

from PIL import Image, ImageChops, ImageGrab, ImageStat

ctypes.windll.shcore.SetProcessDpiAwareness(2)
EXE, SAL = sys.argv[1], Path(sys.argv[2])
shutil.rmtree(SAL, ignore_errors=True)
(SAL / "appdata" / "PunteroDidactico").mkdir(parents=True)
(SAL / "appdata" / "PunteroDidactico" / "ajustes.json").write_text(
    json.dumps({"barra_lado": "izquierda"}), encoding="utf-8")

u32 = ctypes.WinDLL("user32")
H = ctypes.c_void_p
u32.FindWindowW.restype = H
u32.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
u32.FindWindowExW.restype = H
u32.FindWindowExW.argtypes = [H, H, wintypes.LPCWSTR, wintypes.LPCWSTR]
u32.PostMessageW.argtypes = [H, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
u32.IsWindowVisible.argtypes = [H]
u32.GetWindowRect.argtypes = [H, ctypes.POINTER(wintypes.RECT)]
u32.GetWindowThreadProcessId.argtypes = [H, ctypes.POINTER(wintypes.DWORD)]

WM_APP_ACCION = 0x8000 + 3
WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_KEYDOWN = 0x200, 0x201, 0x202, 0x100
informe, fallas = [], []


def ok(c, t):
    linea = ("ok     " if c else "FALLA  ") + t
    print(linea)
    informe.append(linea)
    if not c:
        fallas.append(t)


def ventanas(clase, pid):
    """Las ventanas visibles de esa clase que son de nuestra copia."""
    out, h = [], None
    while True:
        h = u32.FindWindowExW(None, h, clase, None)
        if not h:
            return out
        p = wintypes.DWORD()
        u32.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and u32.IsWindowVisible(h):
            out.append(h)


def esperar(clase, pid, s=3.0):
    fin = time.time() + s
    while time.time() < fin:
        v = ventanas(clase, pid)
        if v:
            return v[0]
        time.sleep(0.01)
    return None


def caja(h):
    r = wintypes.RECT()
    u32.GetWindowRect(h, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def foto(c, nombre):
    im = ImageGrab.grab(bbox=c, include_layered_windows=True)
    im.save(SAL / f"{nombre}.png")
    return im


def mirar(h, nombre, antes):
    """Foto de la capa y si de verdad se ve (no es transparente ni gris).

    Devuelve la caja, qué parte de los pixeles claros del fondo quedaron
    tapados (una capa oscura sobre un fondo oscuro casi no cambia nada; sobre
    lo claro sí) y la variación de la foto (una caja gris lisa da casi 0)."""
    c = caja(h)
    im = foto(c, nombre)
    return (c,) + medir_capa(im, antes.crop(c))


def medir_capa(im, fondo):
    dif = list(ImageChops.difference(im.convert("RGB"), fondo.convert("RGB")).convert("L").getdata())
    claros = [i for i, v in enumerate(fondo.convert("L").getdata()) if v > 80]
    if len(claros) < 50:  # fondo casi todo oscuro: se miran todos los pixeles
        cambiados = sum(1 for v in dif if v > 20) / max(1, len(dif))
    else:
        cambiados = sum(1 for i in claros if dif[i] > 20) / len(claros)
    return cambiados, ImageStat.Stat(im.convert("L")).stddev[0]


env = dict(os.environ, APPDATA=str(SAL / "appdata"))
antes = ImageGrab.grab(include_layered_windows=True)
antes.save(SAL / "r0_antes.png")
t0 = time.time()
p = subprocess.Popen([EXE, "--prueba"], env=env)
try:
    barra = esperar("PunteroDidacticoBarra", p.pid, 5)
    ok(barra is not None, f"la barra aparece ({(time.time() - t0) * 1000:.0f} ms)")
    time.sleep(0.4)
    c, cam, var = mirar(barra, "r1_barra", antes)
    ok(c[0] < 300, f"está a la izquierda {c}")
    ok(cam > 0.5 and var > 10, f"se ve de verdad: tapa el {cam:.0%} de lo claro de atrás, variación {var:.0f}")
    im = foto(c, "r1_barra")
    esquina = im.getpixel((1, 1))[:3]
    ok(sum(abs(a - b) for a, b in zip(esquina, antes.getpixel((c[0] + 1, c[1] + 1))[:3])) < 30,
       "la esquina de afuera deja ver lo de atrás (transparencia por pixel)")

    # Globo: el mouse "sobre" el marcador
    u32.PostMessageW(barra, WM_MOUSEMOVE, 0, (200 << 16) | 76)
    globo = esperar("PunteroDidacticoCapa", p.pid, 1.5)
    if globo:
        c2, cam, var = mirar(globo, "r2_globo", antes)
        ok(cam > 0.3 and var > 10, f"globo visible en {c2} ({cam:.0%} cambiados)")
    else:
        # No es falla de la app: Windows le avisa a la barra dónde está el
        # mouse real y el globo solo sale si de verdad está encima. Esta
        # prueba no mueve el mouse de quien está usando el computador.
        linea = "nota   globo: no se puede provocar sin mover el mouse real (se mira en --fotos)"
        print(linea)
        informe.append(linea)

    # Menú de color
    lp = (728 << 16) | 76
    u32.PostMessageW(barra, WM_LBUTTONDOWN, 1, lp)
    u32.PostMessageW(barra, WM_LBUTTONUP, 0, lp)
    menu = esperar("PunteroDidacticoMenu", p.pid, 1.5)
    if menu:
        c3, cam, var = mirar(menu, "r3_menu", antes)
        ok(cam > 0.3 and var > 10, f"menú de color visible en {c3} ({cam:.0%} cambiados)")
        u32.PostMessageW(barra, WM_LBUTTONDOWN, 1, lp)
        u32.PostMessageW(barra, WM_LBUTTONUP, 0, lp)
        time.sleep(0.3)
    else:
        ok(False, "el menú de color no abrió con el clic")

    # Láser
    capas_antes = set(ventanas("PunteroDidacticoCapa", p.pid))
    principal = u32.FindWindowW("PunteroDidacticoPrincipal", None)
    u32.PostMessageW(principal, WM_APP_ACCION, 1, 0)
    time.sleep(0.4)
    nuevas = [h for h in ventanas("PunteroDidacticoCapa", p.pid) if h not in capas_antes]
    if nuevas:
        c4, cam, var = mirar(nuevas[0], "r4_laser", antes)
        ok(cam > 0.1 and var > 10, f"punto láser visible en {c4} ({cam:.0%} cambiados)")
    else:
        ok(False, "no apareció la capa del punto láser")
    u32.PostMessageW(principal, WM_APP_ACCION, 1, 0)
    time.sleep(0.3)

    # Esconder y volver a mostrar la barra (lo que antes la dejaba gris)
    u32.PostMessageW(principal, WM_APP_ACCION, 0, 0)
    time.sleep(0.4)
    ok(not ventanas("PunteroDidacticoBarra", p.pid), "la barra se esconde")
    u32.PostMessageW(principal, WM_APP_ACCION, 0, 0)
    barra = esperar("PunteroDidacticoBarra", p.pid, 2)
    time.sleep(0.4)
    if barra:
        c5, cam, var = mirar(barra, "r5_barra_otra_vez", antes)
        ok(cam > 0.5 and var > 10, f"al mostrarla otra vez se ve ({cam:.0%} de lo claro tapado, variación {var:.0f})")
        dif = ImageChops.difference(Image.open(SAL / "r1_barra.png").convert("RGB"),
                                    Image.open(SAL / "r5_barra_otra_vez.png").convert("RGB")).convert("L")
        ok(c5 == c and max(dif.getdata()) <= 20, "y queda igual que antes de esconderla")
    else:
        ok(False, "la barra no volvió")

    u32.PostMessageW(principal, WM_APP_ACCION, 9, 0)
    cod = p.wait(5)
    ok(cod == 0, f"sale bien (código {cod})")
finally:
    if p.poll() is None:
        p.kill()
ok(not (SAL / "appdata" / "PunteroDidactico" / "errores.log").exists(), "sin errores.log")
print("Todo bien" if not fallas else f"{len(fallas)} fallas")
(SAL / "resultado.txt").write_text("\n".join(informe), encoding="utf-8")
