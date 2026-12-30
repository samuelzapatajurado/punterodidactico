"""Prueba en la pantalla real los dos modos de dibujar: quieta y en vivo.

Pone una ventanita con un cuadro que se mueve, abre una copia de la app con
--prueba y un APPDATA temporal, dibuja encima y mira con fotos de la pantalla
si lo de abajo se sigue moviendo, si se ven los trazos y qué se guarda con
Ctrl+S. Después mueve la rueda y hace clics de verdad, para ver que en vivo
llegan a la ventanita, y cambia de modo con el botón de la barra.

Uso: python prueba_rust_en_vivo.py EXE CARPETA_SALIDA [SEGUNDOS_SIN_USO]

Ojo: ocupa la pantalla de verdad unos 20 segundos. Solo arranca si nadie ha
tocado el mouse ni el teclado en los últimos SEGUNDOS_SIN_USO (20); si no,
espera hasta 45 segundos y se va sin hacer nada (código 3).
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

ctypes.windll.shcore.SetProcessDpiAwareness(2)

if sys.argv[1] == "--fondo":
    import tkinter as tk

    x, y, w, h = map(int, sys.argv[2:6])
    cuenta = {"rueda": 0, "b1": 0, "b2": 0, "b3": 0, "menu": 0}

    def contar(que):
        cuenta[que] += 1
        Path(sys.argv[6]).write_text(json.dumps(cuenta), encoding="utf-8")

    v = tk.Tk()
    v.overrideredirect(True)
    v.attributes("-topmost", True)
    v.geometry(f"{w}x{h}+{x}+{y}")
    c = tk.Canvas(v, bg="white", highlightthickness=0)
    c.pack(fill="both", expand=True)
    c.create_text(w // 2, h * 3 // 4, text="Texto para resaltar", font=("Segoe UI", 28), fill="black")
    cuadro = c.create_rectangle(0, 10, 60, 70, fill="#0000FF", width=0)
    v.bind_all("<MouseWheel>", lambda ev: contar("rueda"))
    for b in (1, 2, 3):
        v.bind_all(f"<ButtonRelease-{b}>", lambda ev, b=b: contar(f"b{b}"))
    menu = tk.Menu(v, tearoff=0)
    menu.add_command(label="Opción del menú de prueba", command=lambda: contar("menu"))
    v.bind_all("<ButtonRelease-3>", lambda ev: (contar("b3"), menu.post(ev.x_root, ev.y_root)))
    n = 0

    def mover():
        global n
        n = (n + 7) % (w - 60)
        c.coords(cuadro, n, 10, n + 60, 70)
        v.after(30, mover)

    mover()
    v.after(40000, v.destroy)
    v.mainloop()
    sys.exit()

from PIL import Image, ImageChops, ImageGrab

EXE, SAL = sys.argv[1], Path(sys.argv[2]).resolve()
SIN_USO = float(sys.argv[3]) if len(sys.argv) > 3 else 20
shutil.rmtree(SAL, ignore_errors=True)
SAL.mkdir(parents=True)

u32 = ctypes.WinDLL("user32")
k32 = ctypes.WinDLL("kernel32")
H = ctypes.c_void_p
u32.FindWindowExW.restype = H
u32.FindWindowExW.argtypes = [H, H, wintypes.LPCWSTR, wintypes.LPCWSTR]
u32.PostMessageW.argtypes = [H, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
u32.SendMessageW.argtypes = [H, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
u32.GetWindowThreadProcessId.argtypes = [H, ctypes.POINTER(wintypes.DWORD)]
u32.WindowFromPoint.restype = H
u32.WindowFromPoint.argtypes = [wintypes.POINT]
u32.GetForegroundWindow.restype = H
u32.IsWindow.argtypes = [H]

WM_APP_ACCION = 0x8000 + 3
MOVER, ABAJO, ARRIBA, TECLA, LETRA = 0x200, 0x201, 0x202, 0x100, 0x102
informe, fallas = [], []


def nota(t):
    print(t)
    informe.append(t)


def ok(c, t):
    nota(("ok     " if c else "FALLA  ") + t)
    if not c:
        fallas.append(t)


class ULTIMO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.UINT), ("dwTime", wintypes.DWORD)]


def sin_uso():
    u = ULTIMO(ctypes.sizeof(ULTIMO), 0)
    u32.GetLastInputInfo(ctypes.byref(u))
    return ((k32.GetTickCount() - u.dwTime) & 0xFFFFFFFF) / 1000


fin = time.time() + 45
while sin_uso() < SIN_USO:
    if time.time() > fin:
        print("Alguien está usando el computador: no se hizo la prueba.")
        sys.exit(3)
    time.sleep(1)


def ventana(clase, pid, s=4.0):
    fin = time.time() + s
    while time.time() < fin:
        h = None
        while True:
            h = u32.FindWindowExW(None, h, clase, None)
            if not h:
                break
            p = wintypes.DWORD()
            u32.GetWindowThreadProcessId(h, ctypes.byref(p))
            if p.value == pid:
                return h
        time.sleep(0.01)
    return None


sw, sh = u32.GetSystemMetrics(0), u32.GetSystemMetrics(1)
FW, FH = 900, 400
FX, FY = (sw - FW) // 2, (sh - FH) // 2
CAJA = (FX, FY, FX + FW, FY + FH)
FRANJA = (0, 0, FW, 80)  # por donde pasa el cuadro azul
YP = FY + 150            # altura del trazo del marcador
YR = FY + FH * 3 // 4    # altura del texto, para el resaltador


def foto(nombre):
    im = ImageGrab.grab(bbox=CAJA, include_layered_windows=True).convert("RGB")
    im.save(SAL / f"{nombre}.png")
    return im


def se_mueve(nombre):
    a = foto(nombre + "_a").crop(FRANJA)
    time.sleep(0.35)
    b = foto(nombre + "_b").crop(FRANJA)
    return ImageChops.difference(a, b).getbbox() is not None


CUENTA = SAL / "cuenta.json"


def lp(x, y):
    return (y << 16) | (x & 0xFFFF)


def abajo(h, x, y):
    """Al apretar, la app captura el mouse y Windows le avisa dónde está el de
    verdad: si está en otra parte, el trazo salta hasta allá."""
    u32.SetCursorPos(x, y)
    time.sleep(0.05)
    u32.SendMessageW(h, ABAJO, 1, lp(x, y))


def trazo(h, y, x0, x1, n=60):
    """Un trazo horizontal. Devuelve cuánto tarda cada movimiento, en ms."""
    abajo(h, x0, y)
    t = time.perf_counter()
    for i in range(1, n + 1):
        u32.SendMessageW(h, MOVER, 1, lp(x0 + (x1 - x0) * i // n, y))
    ms = (time.perf_counter() - t) * 1000 / n
    u32.SendMessageW(h, ARRIBA, 0, lp(x1, y))
    return ms


def ctrl_s(h):
    """Ctrl+S de verdad, solo si el teclado le va a llegar a nuestra copia."""
    if u32.GetForegroundWindow() != h:
        return False
    for tecla, suelta in ((0x11, 0), (0x53, 0), (0x53, 2), (0x11, 2)):
        u32.keybd_event(tecla, 0, suelta, 0)
        time.sleep(0.03)
    return True


def rojo(p):
    return p[0] > 200 and p[1] < 110 and p[2] < 110


def probar(vivo):
    modo = "vivo" if vivo else "quieta"
    nota(f"--- {'En vivo' if vivo else 'Pantalla quieta'}")
    datos, fotos = SAL / f"appdata_{modo}", SAL / f"guardadas_{modo}"
    (datos / "PunteroDidactico").mkdir(parents=True)
    (datos / "PunteroDidactico" / "ajustes.json").write_text(json.dumps({
        "barra_lado": "izquierda", "dibujo_en_vivo": vivo, "carpeta_fotos": str(fotos)}), encoding="utf-8")
    sin_app = ImageGrab.grab(include_layered_windows=True).convert("RGB")
    p = subprocess.Popen([EXE, "--prueba"], env=dict(os.environ, APPDATA=str(datos)))
    try:
        principal = ventana("PunteroDidacticoPrincipal", p.pid)
        time.sleep(0.4)
        u32.PostMessageW(principal, WM_APP_ACCION, 2, 0)
        h = ventana("PunteroDidacticoDibujo", p.pid)
        ok(h is not None, "el marcador abre")
        time.sleep(0.4)
        mueve = se_mueve(f"{modo}_1_abierto")
        ok(mueve == vivo, "lo de abajo " + ("se sigue moviendo" if mueve else "queda quieto"))
        ok(u32.WindowFromPoint(wintypes.POINT(FX + 450, FY + 250)) == h, "un clic donde no hay trazos es para dibujar")

        ms = trazo(h, YP, FX + 100, FX + 800)
        ok(ms < 8, f"cada movimiento del marcador tarda {ms:.2f} ms")
        time.sleep(0.15)
        im = foto(f"{modo}_2_marcador")
        ok(all(rojo(im.getpixel((x, YP - FY))) for x in range(110, 790, 20)), "el trazo rojo se ve completo")
        ok(se_mueve(f"{modo}_3_con_trazo") == vivo, "con el trazo puesto, lo de abajo sigue igual que antes")

        u32.SendMessageW(h, LETRA, ord("h"), 0)
        ms = trazo(h, YR, FX + 150, FX + 750)
        ok(ms < 8, f"cada movimiento del resaltador tarda {ms:.2f} ms")
        time.sleep(0.15)
        im = foto(f"{modo}_4_resaltador")
        zona = im.crop((200, YR - FY - 12, 700, YR - FY + 12))
        colores = [c for _, c in zona.getcolors(1 << 20)]
        claro, oscuro = max(colores, key=sum), min(colores, key=sum)
        ok(claro[0] > 240 and claro[2] < 200, f"el fondo queda amarillo {claro}")
        ok(sum(claro) - sum(oscuro) > 300, f"el texto resaltado se lee (letra {oscuro})")

        if ctrl_s(h):
            time.sleep(0.9)
            pngs = list(fotos.glob("*.png"))
            ok(len(pngs) == 1, "Ctrl+S guarda una foto")
            if pngs:
                g = Image.open(pngs[0]).convert("RGB")
                ok(g.size == (sw, sh), f"del tamaño de la pantalla {g.size}")
                fuera = ImageChops.difference(g, sin_app).crop((0, 0, 200, sh)).point(lambda v: 255 if v > 24 else 0)
                ok(fuera.getbbox() is None, f"sin la barra ({fuera.getbbox()})")
                arriba = (sw // 2 - 600, 0, sw // 2 + 600, 110)
                fuera = ImageChops.difference(g, sin_app).crop(arriba).point(lambda v: 255 if v > 24 else 0)
                ok(fuera.getbbox() is None, f"sin la pastilla de arriba ({fuera.getbbox()})")
                r = g.crop(CAJA)
                r.save(SAL / f"{modo}_5_guardada.png")
                ok(all(rojo(r.getpixel((x, YP - FY))) for x in range(110, 790, 20)), "con el trazo del marcador")
                z = r.crop((200, YR - FY - 12, 700, YR - FY + 12)).getcolors(1 << 20)
                claro = max((c for _, c in z), key=sum)
                oscuro = min((c for _, c in z), key=sum)
                ok(abs(claro[2] - 74) < 12 and sum(oscuro) < 60, f"con el resaltador tiñendo una sola vez {claro}, letra {oscuro}")
        else:
            ok(False, "la ventana de dibujo no quedó al frente: no se probó Ctrl+S")

        u32.SendMessageW(h, LETRA, ord("b"), 0)
        abajo(h, FX + 450, YP)
        u32.SendMessageW(h, ARRIBA, 0, lp(FX + 450, YP))
        time.sleep(0.15)
        im = foto(f"{modo}_6_borrador")
        ok(im.getpixel((450, YP - FY))[1] > 245, "el borrador quita el trazo")
        ok(im.getpixel((160, YR - FY))[2] < 200, "y deja el resaltado")
        u32.SendMessageW(h, TECLA, 0x2E, 0)
        time.sleep(0.15)
        im = foto(f"{modo}_7_borrar_todo")
        ok(im.getpixel((160, YR - FY))[2] > 245, "Supr borra todo")
        u32.PostMessageW(h, TECLA, 0x1B, 0)
        time.sleep(0.3)
        ok(not u32.IsWindow(h) and se_mueve(f"{modo}_8_cerrado"), "Esc vuelve a la pantalla de siempre")
        u32.PostMessageW(principal, WM_APP_ACCION, 9, 0)
        ok(p.wait(5) == 0, "cierra bien")
    finally:
        if p.poll() is None:
            p.kill()
    ok(not (datos / "PunteroDidactico" / "errores.log").exists(), "sin errores.log")


IZQ, DER, MEDIO, RUEDA = (2, 4), (8, 16), (32, 64), 0x800


def cuenta():
    try:
        return json.loads(CUENTA.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {"rueda": 0, "b1": 0, "b2": 0, "b3": 0, "menu": 0}


def raton_a(x, y, espera=0.05):
    # Primero al lado: así Windows avisa que se movió aunque ya estuviera ahí.
    u32.SetCursorPos(x + 1, y)
    u32.mouse_event(1, ctypes.c_ulong(-1 & 0xFFFFFFFF), 0, 0, 0)
    time.sleep(espera)
    u32.SetCursorPos(x, y)


def clic(boton):
    u32.mouse_event(boton[0], 0, 0, 0, 0)
    time.sleep(0.04)
    u32.mouse_event(boton[1], 0, 0, 0, 0)


def rueda(veces):
    for _ in range(veces):
        u32.mouse_event(RUEDA, 0, 0, 120, 0)
        time.sleep(0.03)


def atravesable(h):
    return bool(u32.GetWindowLongW(H(h), -20) & 0x20)


def teclas(h, *cuales):
    """Aprieta juntas las teclas, solo si le van a llegar a nuestra copia."""
    if u32.GetForegroundWindow() != h:
        ok(False, "el teclado no está en el dibujo")
        return
    for t in cuales:
        u32.keybd_event(t, 0, 0, 0)
        time.sleep(0.02)
    for t in reversed(cuales):
        u32.keybd_event(t, 0, 2, 0)
        time.sleep(0.02)
    time.sleep(0.15)


def probar_historia(h, bx, arriba, k, x, y):
    """Deshacer y rehacer, con los botones y las teclas. Llega con dos trazos."""
    CTRL, MAYUS, SUPR = 0x11, 0x10, 0x2E

    def hay():
        im = foto("paso_7_historia")
        return rojo(im.getpixel((500, 220))), rojo(im.getpixel((500, 320)))

    def boton(dy):
        raton_a(bx, arriba + round(dy * k))
        time.sleep(0.08)
        clic(IZQ)
        time.sleep(0.2)

    boton(896)
    ok(hay() == (True, False), "el botón Deshacer quita el último trazo")
    ImageGrab.grab(bbox=(bx - 76, arriba, bx + 624, arriba + round(1330 * k)), include_layered_windows=True).save(
        SAL / "paso_8_barra_rehacer.png")
    boton(980)
    ok(hay() == (True, True), "el botón Rehacer lo devuelve")
    teclas(h, CTRL, 0x5A)
    teclas(h, CTRL, 0x5A)
    ok(hay() == (False, False), "Ctrl+Z dos veces quita los dos")
    teclas(h, CTRL, 0x59)
    ok(hay() == (True, False), "Ctrl+Y devuelve el primero")
    teclas(h, CTRL, MAYUS, 0x5A)
    ok(hay() == (True, True), "Ctrl+Mayús+Z devuelve el segundo")
    boton(1064)
    ok(hay() == (False, False), "el botón Borrar todo quita los dos")
    teclas(h, CTRL, 0x5A)
    ok(hay() == (True, True), "y deshacer los recupera")
    teclas(h, SUPR)
    ok(hay() == (False, False), "Supr también borra")
    boton(896)
    ok(hay() == (True, True), "y también se deshace")

    # Una pasada del borrador por los dos trazos es un solo paso.
    teclas(h, 0x42)
    raton_a(x + 50, y - 40)
    time.sleep(0.05)
    u32.mouse_event(IZQ[0], 0, 0, 0, 0)
    for i in range(1, 21):
        u32.SetCursorPos(x + 50, y - 40 + i * 9)
        time.sleep(0.008)
    u32.mouse_event(IZQ[1], 0, 0, 0, 0)
    time.sleep(0.2)
    ok(hay() == (False, False), "el borrador quita los dos en una pasada")
    teclas(h, CTRL, 0x5A)
    ok(hay() == (True, True), "un solo Ctrl+Z recupera lo que quitó")
    teclas(h, CTRL, 0x59)
    ok(hay() == (False, False), "y Ctrl+Y lo vuelve a quitar")
    teclas(h, CTRL, 0x5A)
    teclas(h, 0x50)


def probar_paso():
    """Con el mouse de verdad: rueda y otros botones, y el botón de la barra."""
    nota("--- Rueda, otros botones y botón de la barra")
    datos = SAL / "appdata_paso"
    (datos / "PunteroDidactico").mkdir(parents=True)
    aj = datos / "PunteroDidactico" / "ajustes.json"
    aj.write_text(json.dumps({"barra_lado": "izquierda", "dibujo_en_vivo": True}), encoding="utf-8")
    p = subprocess.Popen([EXE, "--prueba", "--con-gancho"], env=dict(os.environ, APPDATA=str(datos)))
    try:
        principal = ventana("PunteroDidacticoPrincipal", p.pid)
        time.sleep(0.4)
        x, y = FX + 450, FY + 220
        raton_a(x, y)
        u32.PostMessageW(principal, WM_APP_ACCION, 2, 0)
        h = ventana("PunteroDidacticoDibujo", p.pid)
        time.sleep(0.4)
        c0 = cuenta()
        rueda(5)
        time.sleep(0.3)
        c1 = cuenta()
        ok(c1["rueda"] - c0["rueda"] == 5, f"la rueda llega abajo ({c1['rueda'] - c0['rueda']} de 5)")
        ok(u32.GetForegroundWindow() == h, "y el teclado sigue en el dibujo")

        # Un trazo inmediatamente después de la rueda, sin esperar nada.
        rueda(1)
        u32.mouse_event(IZQ[0], 0, 0, 0, 0)
        for i in range(1, 21):
            u32.SetCursorPos(x + i * 10, y)
            time.sleep(0.008)
        rueda(1)  # en medio del trazo: no debe hacer nada
        u32.mouse_event(IZQ[1], 0, 0, 0, 0)
        time.sleep(0.25)
        c2 = cuenta()
        im = foto("paso_1_trazo_tras_rueda")
        ok(all(rojo(im.getpixel((450 + d, 220))) for d in range(5, 196, 10)), "un trazo justo después de la rueda sale completo")
        ok(c2["b1"] == c0["b1"], "y ese clic no llega abajo")
        ok(c2["rueda"] - c1["rueda"] == 1, "en medio de un trazo la rueda no mueve lo de abajo")
        u32.SetCursorPos(x, y + 60)
        time.sleep(0.2)
        ok(foto("paso_2_suelto").getpixel((450, 280))[1] > 245, "al soltar, el trazo termina")

        for boton, nombre, k in ((DER, "derecho", "b3"), (MEDIO, "del medio", "b2")):
            clic(boton)
            time.sleep(0.25)
            ok(cuenta()[k] - c0[k] == 1, f"el clic {nombre} llega abajo una vez")
            if boton is DER:
                time.sleep(0.2)
                foto("paso_2b_menu")
                raton_a(x + 40, y + 60 + 14)
                time.sleep(0.2)
                clic(IZQ)
                time.sleep(0.3)
                ok(cuenta()["menu"] == 1, "y el menú que abre se puede usar")
        ok(u32.IsWindow(h), "el dibujo sigue abierto")
        time.sleep(0.25)
        raton_a(x + 5, y + 70)
        time.sleep(0.15)
        ok(not atravesable(h), "al mover el mouse la capa vuelve a quedarse con él")
        raton_a(x, y + 100)
        u32.mouse_event(IZQ[0], 0, 0, 0, 0)
        for i in range(1, 11):
            u32.SetCursorPos(x + i * 10, y + 100)
            time.sleep(0.008)
        u32.mouse_event(IZQ[1], 0, 0, 0, 0)
        time.sleep(0.2)
        ok(all(rojo(foto("paso_3_segundo").getpixel((450 + d, 320))) for d in range(5, 96, 10)), "y se sigue dibujando")
        ok(u32.GetForegroundWindow() == h, "el trazo le devuelve el teclado al dibujo")

        # Botón de la barra, con los trazos puestos
        barra = ventana("PunteroDidacticoBarra", p.pid)
        r = wintypes.RECT()
        u32.GetWindowRect(H(barra), ctypes.byref(r))
        k = u32.GetDpiForSystem() / 168
        bx, by = r.left + round(76 * k), r.top + round(728 * k)
        for vivo in (False, True):
            modo = "en vivo" if vivo else "quieta"
            raton_a(bx, by)
            time.sleep(0.1)
            clic(IZQ)
            time.sleep(0.5)
            h = ventana("PunteroDidacticoDibujo", p.pid)
            ok(json.loads(aj.read_text(encoding="utf-8"))["dibujo_en_vivo"] is vivo, f"el botón de la barra pasa a {modo}")
            ok(se_mueve(f"paso_4_{'vivo' if vivo else 'quieta'}") == vivo, "y se ve al momento, sin cerrar el dibujo")
            im = foto(f"paso_5_{'vivo' if vivo else 'quieta'}")
            ok(rojo(im.getpixel((500, 220))) and rojo(im.getpixel((500, 320))), "los trazos se conservan")
            ImageGrab.grab(bbox=(r.left, r.top, r.left + 700, r.bottom), include_layered_windows=True).save(
                SAL / f"paso_6_barra_{'vivo' if vivo else 'quieta'}.png")
            c3 = cuenta()
            raton_a(x, y + 40)
            time.sleep(0.1)
            rueda(3)
            time.sleep(0.25)
            n = cuenta()["rueda"] - c3["rueda"]
            ok(n == (3 if vivo else 0), f"la rueda llega abajo {n} veces de 3")

        probar_historia(h, bx, r.top, k, x, y)
        raton_a(x, y + 40)
        time.sleep(0.3)

        # Tras un clic derecho el teclado es de abajo, pero Esc sale del dibujo
        clic(DER)
        time.sleep(0.3)
        u32.keybd_event(0x12, 0, 0, 0)  # Alt cierra el menú de prueba
        u32.keybd_event(0x12, 0, 2, 0)
        time.sleep(0.3)
        nota(f"      tras el clic derecho el teclado {'sigue en el dibujo' if u32.GetForegroundWindow() == h else 'quedó afuera'}")
        u32.keybd_event(0x1B, 0, 0, 0)
        u32.keybd_event(0x1B, 0, 2, 0)
        time.sleep(0.4)
        ok(not u32.IsWindow(h), "Esc cierra el dibujo")
        c4 = cuenta()
        clic(IZQ)
        rueda(1)
        time.sleep(0.25)
        c5 = cuenta()
        ok(c5["b1"] - c4["b1"] == 1 and c5["rueda"] - c4["rueda"] == 1, "y el mouse vuelve a ser el de siempre")
        u32.PostMessageW(principal, WM_APP_ACCION, 9, 0)
        ok(p.wait(5) == 0, "cierra bien")
    finally:
        u32.mouse_event(IZQ[1], 0, 0, 0, 0)
        if p.poll() is None:
            p.kill()
    ok(not (datos / "PunteroDidactico" / "errores.log").exists(), "sin errores.log")


raton = wintypes.POINT()
u32.GetCursorPos(ctypes.byref(raton))
fondo = subprocess.Popen([sys.executable, __file__, "--fondo", str(FX), str(FY), str(FW), str(FH), str(CUENTA)])
try:
    time.sleep(1.2)
    # Con el computador ocupado puede tardar en abrir.
    ok(any(se_mueve("0_fondo") for _ in range(10)), "la ventanita de prueba se mueve")
    probar(False)
    probar(True)
    probar_paso()
finally:
    fondo.kill()
    u32.SetCursorPos(raton.x, raton.y)
nota("Todo bien" if not fallas else f"{len(fallas)} fallas")
(SAL / "resultado.txt").write_text("\n".join(informe), encoding="utf-8")
sys.exit(1 if fallas else 0)
