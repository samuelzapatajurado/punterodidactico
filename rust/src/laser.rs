//! El punto láser, su estela y el gancho del mouse.
//!
//! El láser es en vivo: no tapa nada y los clics pasan a la diapositiva. El
//! gancho del mouse (solo mientras el láser está prendido) mueve el punto en
//! cada movimiento, sin preguntar cada pocos milisegundos dónde está el
//! mouse, y se queda con el clic izquierdo para pintar la estela.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use tiny_skia::{LineCap, PathBuilder, Pixmap, Stroke, Transform};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::ajustes::Ajustes;
use crate::barra::CLASE_CAPA;
use crate::capa::Capa;
use crate::dibujo::{self as d, e};
use crate::paso;
use crate::win::{self, Dib};

pub const WM_APP_RATON: u32 = WM_APP + 1;
pub const WM_APP_ESTELA: u32 = WM_APP + 2;

/// Lo que el gancho (en su propio hilo) necesita saber de la app.
pub static PRINCIPAL: AtomicIsize = AtomicIsize::new(0);
pub static ESTELA_ACTIVA: AtomicBool = AtomicBool::new(false);
pub static CAPA_ABIERTA: AtomicBool = AtomicBool::new(false);
pub static PINTANDO: AtomicBool = AtomicBool::new(false);
pub static LASER_ACTIVO: AtomicBool = AtomicBool::new(false);
static POS: AtomicU64 = AtomicU64::new(0);
static MOVER_PENDIENTE: AtomicBool = AtomicBool::new(false);
static HILO: Mutex<Option<u32>> = Mutex::new(None);

/// Zonas de la app (barra, menú, Configuración): ahí la estela no se queda
/// con el clic.
pub const ZONA_BARRA: usize = 0;
pub const ZONA_MENU: usize = 1;
pub const ZONA_CONFIG: usize = 2;
type Caja = (i32, i32, i32, i32);
static ZONAS: Mutex<[Option<Caja>; 3]> = Mutex::new([None; 3]);

pub fn poner_zona(i: usize, caja: Option<Caja>) {
    if let Ok(mut z) = ZONAS.lock() {
        z[i] = caja;
    }
}

pub fn zona_libre(x: i32, y: i32) -> bool {
    ZONAS
        .lock()
        .map(|z| z.iter().flatten().any(|(x0, y0, x1, y1)| *x0 <= x && x <= *x1 && *y0 <= y && y <= *y1))
        .unwrap_or(false)
}

pub fn juntar(x: i32, y: i32) -> u64 {
    ((x as u32 as u64) << 32) | (y as u32 as u64)
}

pub fn separar(v: u64) -> (i32, i32) {
    ((v >> 32) as u32 as i32, v as u32 as i32)
}

/// Última posición que vio el gancho; deja de estar pendiente.
pub fn tomar_pos() -> (i32, i32) {
    MOVER_PENDIENTE.store(false, Ordering::Release);
    separar(POS.load(Ordering::Acquire))
}

fn avisar(msg: u32, w: usize, x: i32, y: i32) {
    let h = PRINCIPAL.load(Ordering::Relaxed) as HWND;
    unsafe {
        PostMessageW(h, msg, w, juntar(x, y) as isize);
    }
}

unsafe extern "system" fn gancho(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        let ms = &*(l as *const MSLLHOOKSTRUCT);
        let (x, y) = (ms.pt.x, ms.pt.y);
        let m = w as u32;
        if paso::activo() {
            if paso::en_gancho(m, ms) {
                return 1;
            }
            return CallNextHookEx(null_mut(), n, w, l);
        }
        if ESTELA_ACTIVA.load(Ordering::Relaxed) && !CAPA_ABIERTA.load(Ordering::Relaxed) {
            if m == WM_LBUTTONDOWN && !zona_libre(x, y) {
                PINTANDO.store(true, Ordering::Relaxed);
                avisar(WM_APP_ESTELA, 0, x, y);
                return 1;
            }
            if m == WM_LBUTTONUP && PINTANDO.load(Ordering::Relaxed) {
                PINTANDO.store(false, Ordering::Relaxed);
                avisar(WM_APP_ESTELA, 2, x, y);
                return 1;
            }
            if m == WM_MOUSEMOVE && PINTANDO.load(Ordering::Relaxed) {
                avisar(WM_APP_ESTELA, 1, x, y);
            }
        }
        if m == WM_MOUSEMOVE && LASER_ACTIVO.load(Ordering::Relaxed) {
            POS.store(juntar(x, y), Ordering::Release);
            if !MOVER_PENDIENTE.swap(true, Ordering::AcqRel) {
                avisar(WM_APP_RATON, 0, x, y);
            }
        }
    }
    CallNextHookEx(null_mut(), n, w, l)
}

/// Pone el gancho del mouse en su propio hilo (así nunca espera a que la
/// app termine de dibujar algo, y el mouse de Windows no se traba).
pub fn prender_gancho() {
    let Ok(mut h) = HILO.lock() else { return };
    if h.is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE); // crea la cola de mensajes
        let hk = SetWindowsHookExW(WH_MOUSE_LL, Some(gancho), win::hinst(), 0);
        let _ = tx.send(GetCurrentThreadId());
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
        if !hk.is_null() {
            UnhookWindowsHookEx(hk);
        }
    });
    if let Ok(tid) = rx.recv() {
        *h = Some(tid);
    }
}

pub fn apagar_gancho() {
    if let Ok(mut h) = HILO.lock() {
        if let Some(tid) = h.take() {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
    }
    PINTANDO.store(false, Ordering::Relaxed);
}

// ----------------------------------------------------------------------
//  Láser
// ----------------------------------------------------------------------
/// El punto que sigue al mouse. Deja pasar los clics.
pub struct Laser {
    capa: Capa,
    mitad: i32,
}

impl Laser {
    pub fn nuevo(aj: &Ajustes) -> Laser {
        let mut l = Laser { capa: Capa::nueva(CLASE_CAPA, true), mitad: 0 };
        l.repintar(aj);
        l.capa.mostrar();
        l
    }

    pub fn repintar(&mut self, aj: &Ajustes) {
        let im = d::imagen_laser(e(aj.laser_tam as f32).max(8), &aj.laser_color);
        self.mitad = im.width() as i32 / 2;
        let (x, y) = win::raton();
        self.capa.pintar(&im, x - self.mitad, y - self.mitad, 255);
        self.capa.encima_de_todo();
    }

    pub fn mover(&mut self, x: i32, y: i32) {
        self.capa.mover(x - self.mitad, y - self.mitad);
    }

    pub fn al_frente(&self) {
        self.capa.encima_de_todo();
    }
}

// ----------------------------------------------------------------------
//  Estela
// ----------------------------------------------------------------------
struct Tramo {
    a: (f32, f32),
    b: (f32, f32),
    w: f32,
    vida_ms: f32,
    nacido: Instant,
    nivel: u8,
}

impl Tramo {
    fn ancho(&self) -> f32 {
        match self.nivel {
            0 => self.w,
            1 => (self.w / 2.0).floor().max(1.0),
            _ => (self.w / 4.0).floor().max(1.0),
        }
    }

    fn caja(&self) -> Caja {
        let r = self.w / 2.0 + 2.0;
        (
            (self.a.0.min(self.b.0) - r).floor() as i32,
            (self.a.1.min(self.b.1) - r).floor() as i32,
            (self.a.0.max(self.b.0) + r).ceil() as i32,
            (self.a.1.max(self.b.1) + r).ceil() as i32,
        )
    }
}

fn unir(a: Option<Caja>, b: Caja) -> Option<Caja> {
    Some(match a {
        None => b,
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    })
}

/// Capa transparente de toda la pantalla donde se pinta la estela del clic
/// mantenido. Cada tramo se adelgaza y se borra solo, como el láser de
/// PowerPoint. La imagen de la pantalla se crea con el primer trazo y se
/// suelta al apagar el láser; solo se le entrega a Windows el pedazo que
/// cambió.
pub struct Estela {
    hwnd: HWND,
    dib: Option<Dib>,
    tramos: Vec<Tramo>,
    ultimo: Option<(i32, i32)>,
    sw: i32,
    sh: i32,
}

impl Estela {
    pub fn nueva() -> Estela {
        let (sw, sh) = win::pantalla();
        let c = win::w(CLASE_CAPA);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                c.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                sw,
                sh,
                null_mut(),
                null_mut(),
                win::hinst(),
                null(),
            )
        };
        Estela { hwnd, dib: None, tramos: Vec::new(), ultimo: None, sw, sh }
    }

    pub fn empezar(&mut self, x: i32, y: i32) {
        self.ultimo = Some((x, y));
    }

    pub fn terminar(&mut self) {
        self.ultimo = None;
    }

    pub fn seguir(&mut self, x: i32, y: i32, aj: &Ajustes, grosor: i32) {
        let Some(u) = self.ultimo else {
            self.ultimo = Some((x, y));
            return;
        };
        if u == (x, y) {
            return;
        }
        let w = ((e(grosor as f32) as f32 * 1.5) as i32).max(3) as f32;
        let t = Tramo {
            a: (u.0 as f32, u.1 as f32),
            b: (x as f32, y as f32),
            w,
            vida_ms: aj.estela_ms.max(200) as f32,
            nacido: Instant::now(),
            nivel: 0,
        };
        let caja = t.caja();
        self.tramos.push(t);
        self.ultimo = Some((x, y));
        self.pintar(caja, &aj.laser_color);
    }

    /// Adelgaza y borra los tramos viejos. Devuelve true si quedan tramos.
    pub fn latir(&mut self, color: &str) -> bool {
        let ahora = Instant::now();
        let mut sucio: Option<Caja> = None;
        for t in self.tramos.iter_mut() {
            let edad = ahora.duration_since(t.nacido).as_secs_f32() * 1000.0 / t.vida_ms;
            let nivel = if edad < 0.55 {
                0
            } else if edad < 0.8 {
                1
            } else if edad < 1.0 {
                2
            } else {
                3
            };
            if nivel != t.nivel {
                t.nivel = nivel;
                sucio = unir(sucio, t.caja());
            }
        }
        self.tramos.retain(|t| t.nivel < 3);
        if let Some(c) = sucio {
            self.pintar(c, color);
        }
        !self.tramos.is_empty()
    }

    fn pintar(&mut self, caja: Caja, color: &str) {
        let (x0, y0) = (caja.0.max(0), caja.1.max(0));
        let (x1, y1) = (caja.2.min(self.sw), caja.3.min(self.sh));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let primera = self.dib.is_none();
        if primera {
            self.dib = Dib::nuevo(self.sw, self.sh);
        }
        let Some(dib) = self.dib.as_mut() else { return };
        let Some(mut pm) = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32) else { return };
        let pintura = d::pintura(d::c(color));
        let tr = Transform::from_translate(-x0 as f32, -y0 as f32);
        for t in &self.tramos {
            let (a0, b0, a1, b1) = t.caja();
            if a1 < x0 || a0 > x1 || b1 < y0 || b0 > y1 {
                continue;
            }
            let mut b = PathBuilder::new();
            b.move_to(t.a.0, t.a.1);
            b.line_to(t.b.0, t.b.1);
            if let Some(r) = b.finish() {
                let s = Stroke { width: t.ancho(), line_cap: LineCap::Round, ..Stroke::default() };
                pm.stroke_path(&r, &pintura, &s, tr, None);
            }
        }
        dib.poner_pixmap(&pm, x0, y0);
        let mezcla = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let tam = SIZE { cx: self.sw, cy: self.sh };
        let origen = POINT { x: 0, y: 0 };
        let destino = POINT { x: 0, y: 0 };
        let r = RECT { left: x0, top: y0, right: x1, bottom: y1 };
        unsafe {
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &destino,
                psize: &tam,
                hdcSrc: dib.dc,
                pptSrc: &origen,
                crKey: 0,
                pblend: &mezcla,
                dwFlags: ULW_ALPHA,
                prcDirty: if primera { null() } else { &r },
            };
            UpdateLayeredWindowIndirect(self.hwnd, &info);
            if primera {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }
}

impl Drop for Estela {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
