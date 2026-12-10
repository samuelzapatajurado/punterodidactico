//! Dibujar sobre la pantalla: marcador, resaltador, rectángulo, flecha y
//! borrador.
//!
//! Se trabaja sobre una foto de la pantalla tomada al abrirlo: es lo que
//! permite dibujar encima de cualquier programa sin tocarlo. Hay dos imágenes
//! del tamaño de la pantalla: la foto (que no cambia) y la que se ve (foto
//! más trazos). Cada trazo se guarda como figura, no como pixeles: deshacer
//! o borrar es volver a pintar desde la foto. Mientras se dibuja solo se
//! repinta el pedacito que cambió. Las dos imágenes se sueltan al cerrar.
//!
//! Las imágenes van en el orden de bytes de Windows (B, G, R, A); por eso los
//! colores se le pasan a tiny-skia con el rojo y el azul cambiados.

use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, PathBuilder, Pixmap, PixmapMut, Stroke, Transform,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_DELETE, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{con_app, correr_despues, App, T_DIBUJO_AVISO, WM_APP_SUBIR};
use crate::barra::CLASE_CAPA;
use crate::capa::Capa;
use crate::dibujo::{self as d, e, Parte};
use crate::laser::{self, PRINCIPAL};
use crate::letras::{self, Letra, H, V};
use crate::win::{self, Dib};

pub const CLASE: &str = "PunteroDidacticoDibujo";

type Caja = (i32, i32, i32, i32);

pub fn nombre_herramienta(h: &str) -> &'static str {
    match h {
        "pen" => "Marcador",
        "highlight" => "Resaltador",
        "rect" => "Rectángulo",
        "arrow" => "Flecha",
        _ => "Borrador",
    }
}

#[derive(Clone)]
enum Forma {
    Linea(Vec<(f32, f32)>),
    Resaltado(Vec<(f32, f32)>),
    Rect((f32, f32), (f32, f32)),
    Flecha((f32, f32), (f32, f32)),
}

#[derive(Clone)]
struct Trazo {
    forma: Forma,
    color: (u8, u8, u8),
    ancho: f32,
}

/// Color de la pantalla de Windows (B, G, R) para tiny-skia.
fn color_bgr(c: (u8, u8, u8), a: u8) -> Color {
    Color::from_rgba8(c.2, c.1, c.0, a)
}

fn ruta_puntos(p: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    b.move_to(p[0].0, p[0].1);
    if p.len() == 1 || p.iter().all(|q| *q == p[0]) {
        // Un solo punto: la figura es un círculo.
        return None;
    }
    for q in &p[1..] {
        b.line_to(q.0, q.1);
    }
    b.finish()
}

/// Forma de la punta de flecha, como arrowshape de Tk: (d1, d2, d3).
fn punta(g: f32) -> (f32, f32, f32) {
    (g * 4.0 + 6.0, g * 5.0 + 6.0, g * 2.0 + 3.0)
}

impl Trazo {
    fn es_resaltado(&self) -> bool {
        matches!(self.forma, Forma::Resaltado(_))
    }

    fn caja(&self) -> Caja {
        let (pts, extra): (Vec<(f32, f32)>, f32) = match &self.forma {
            Forma::Linea(p) | Forma::Resaltado(p) => (p.clone(), self.ancho / 2.0),
            Forma::Rect(a, b) => (vec![*a, *b], self.ancho / 2.0 + 1.0),
            Forma::Flecha(a, b) => {
                let (_, d2, d3) = punta(self.ancho);
                (vec![*a, *b], self.ancho / 2.0 + d3 + d2 * 0.1)
            }
        };
        let r = extra + 3.0;
        let mut c = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in pts {
            c = (c.0.min(x), c.1.min(y), c.2.max(x), c.3.max(y));
        }
        ((c.0 - r).floor() as i32, (c.1 - r).floor() as i32, (c.2 + r).ceil() as i32, (c.3 + r).ceil() as i32)
    }

    fn dibujar(&self, pm: &mut PixmapMut, t: Transform) {
        let col = color_bgr(self.color, 255);
        let mut paint = d::pintura(col);
        let redondo = Stroke { width: self.ancho, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        match &self.forma {
            Forma::Linea(p) | Forma::Resaltado(p) => {
                if self.es_resaltado() {
                    // Tiñe lo de abajo, como un resaltador de verdad: el texto
                    // se sigue leyendo. Es una sola figura, así que donde el
                    // trazo se cruza consigo mismo no se oscurece dos veces.
                    paint.blend_mode = BlendMode::Multiply;
                }
                match ruta_puntos(p) {
                    Some(r) => pm.stroke_path(&r, &paint, &redondo, t, None),
                    None => {
                        if let Some(r) = PathBuilder::from_circle(p[0].0, p[0].1, self.ancho / 2.0) {
                            pm.fill_path(&r, &paint, FillRule::Winding, t, None);
                        }
                    }
                }
            }
            Forma::Rect(a, b) => {
                let (x0, y0, x1, y1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
                if let Some(r) = tiny_skia::Rect::from_ltrb(x0, y0, x1.max(x0 + 0.5), y1.max(y0 + 0.5)) {
                    let s = Stroke { width: self.ancho, line_join: LineJoin::Miter, ..Stroke::default() };
                    pm.stroke_path(&PathBuilder::from_rect(r), &paint, &s, t, None);
                }
            }
            Forma::Flecha(a, b) => {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let largo = dx.hypot(dy);
                if largo < 0.5 {
                    return;
                }
                let (ux, uy) = (dx / largo, dy / largo);
                let (nx, ny) = (-uy, ux);
                let (d1, d2, d3) = punta(self.ancho);
                let w2 = self.ancho / 2.0;
                let cuello = (b.0 - ux * d1.min(largo), b.1 - uy * d1.min(largo));
                let mut l = PathBuilder::new();
                l.move_to(a.0, a.1);
                l.line_to(cuello.0, cuello.1);
                if let Some(r) = l.finish() {
                    pm.stroke_path(&r, &paint, &redondo, t, None);
                }
                let atras = (b.0 - ux * d2, b.1 - uy * d2);
                let ala = w2 + d3;
                let mut p = PathBuilder::new();
                p.move_to(b.0, b.1);
                p.line_to(atras.0 + nx * ala, atras.1 + ny * ala);
                p.line_to(cuello.0 + nx * w2, cuello.1 + ny * w2);
                p.line_to(cuello.0 - nx * w2, cuello.1 - ny * w2);
                p.line_to(atras.0 - nx * ala, atras.1 - ny * ala);
                p.close();
                if let Some(r) = p.finish() {
                    pm.fill_path(&r, &paint, FillRule::Winding, t, None);
                }
            }
        }
    }

    /// ¿El borrador en (x, y), con radio r, toca este trazo?
    fn tocado(&self, x: f32, y: f32, r: f32) -> bool {
        let seg = |p: &[(f32, f32)], lim: f32| {
            if p.len() == 1 {
                return (x - p[0].0).hypot(y - p[0].1) <= lim;
            }
            p.windows(2).any(|s| d::distancia_a_segmento(x, y, s[0].0, s[0].1, s[1].0, s[1].1) <= lim)
        };
        match &self.forma {
            Forma::Linea(p) => seg(p, r + self.ancho / 2.0),
            // Una mancha de resaltador es ancha: se borra si el borrador
            // está encima de ella, no solo cerca de su borde.
            Forma::Resaltado(p) => seg(p, self.ancho / 2.0 + r * 0.2),
            Forma::Rect(a, b) => {
                let (x0, y0, x1, y1) = (a.0, a.1, b.0, b.1);
                seg(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)], r + self.ancho / 2.0)
            }
            Forma::Flecha(a, b) => {
                let (_, d2, _) = punta(self.ancho);
                seg(&[*a, *b], r + self.ancho / 2.0) || (x - b.0).hypot(y - b.1) <= d2
            }
        }
    }
}

fn unir(a: Option<Caja>, b: Caja) -> Option<Caja> {
    Some(match a {
        None => b,
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    })
}

pub struct Anotacion {
    pub hwnd: HWND,
    pub herramienta: &'static str,
    foto: Dib,
    vista: Dib,
    sw: i32,
    sh: i32,
    pila: Vec<Trazo>,
    actual: Option<Trazo>,
    inicio: Option<(f32, f32)>,
    ultimo: (f32, f32),
    pastilla: Capa,
    caja_pastilla: Caja,
    caja_boton: Caja,
    aviso: Option<Capa>,
    cursor_borrador: HCURSOR,
}

fn cursor_borrador() -> HCURSOR {
    // Un cuadrito con un punto en el medio (como el "dotbox" de antes):
    // negro por fuera y blanco por dentro, para verlo en cualquier fondo.
    let mut y_ = [0xFFu8; 128];
    let mut x_ = [0u8; 128];
    let mut poner = |x: usize, yy: usize, blanco: bool| {
        let i = yy * 4 + x / 8;
        let b = 0x80u8 >> (x % 8);
        y_[i] &= !b;
        if blanco {
            x_[i] |= b;
        } else {
            x_[i] &= !b;
        }
    };
    for i in 8..=24 {
        for (a, b) in [(i, 8), (i, 24), (8, i), (24, i)] {
            poner(a, b, false);
        }
    }
    for i in 9..=23 {
        for (a, b) in [(i, 9), (i, 23), (9, i), (23, i)] {
            poner(a, b, true);
        }
    }
    for yy in 15..=17 {
        for x in 15..=17 {
            poner(x, yy, false);
        }
    }
    unsafe { CreateCursor(win::hinst(), 16, 16, 32, 32, y_.as_ptr() as _, x_.as_ptr() as _) }
}

impl Anotacion {
    fn nueva(herramienta: &'static str, foto: Dib) -> Option<Anotacion> {
        let (sw, sh) = (foto.w, foto.h);
        let mut vista = Dib::nuevo(sw, sh)?;
        vista.bytes().copy_from_slice(foto.bytes_ref());
        let c = win::w(CLASE);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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
        Some(Anotacion {
            hwnd,
            herramienta,
            foto,
            vista,
            sw,
            sh,
            pila: Vec::new(),
            actual: None,
            inicio: None,
            ultimo: (0.0, 0.0),
            pastilla: Capa::nueva(CLASE_CAPA, true),
            caja_pastilla: (0, 0, 0, 0),
            caja_boton: (0, 0, 0, 0),
            aviso: None,
            cursor_borrador: cursor_borrador(),
        })
    }

    pub fn hay_algo(&self) -> bool {
        !self.pila.is_empty()
    }

    pub fn subir_pastilla(&self) {
        self.pastilla.encima_de_todo();
        if let Some(a) = &self.aviso {
            a.encima_de_todo();
        }
    }

    pub fn quitar_aviso(&mut self) {
        self.aviso = None;
    }

    fn pintar_pastilla(&mut self, color: &str, resaltador: &str, grosor: i32) {
        let mut partes = Vec::new();
        if self.herramienta == "highlight" {
            partes.push(Parte::Color(resaltador));
        } else if self.herramienta != "eraser" {
            partes.push(Parte::Color(color));
        }
        let g = format!("{grosor} px");
        partes.push(Parte::Fuerte(nombre_herramienta(self.herramienta)));
        partes.push(Parte::Suave(&g));
        partes.push(Parte::Sep);
        partes.push(Parte::Tecla("1-6", "color"));
        partes.push(Parte::Tecla("Ctrl+Z", "deshacer"));
        partes.push(Parte::Tecla("Supr", "borrar todo"));
        partes.push(Parte::Tecla("Ctrl+S", "guardar foto"));
        let (im, (x, y), caja) = d::pastilla(self.sw, &partes, ("Volver al mouse", "Esc"));
        self.caja_pastilla = (x, y, x + im.width() as i32, y + im.height() as i32);
        self.caja_boton = caja;
        self.pastilla.pintar(&im, x, y, 255);
        if !self.pastilla.visible {
            self.pastilla.mostrar();
        }
        self.pastilla.encima_de_todo();
    }

    // ---------------------------------------------------------- pintar
    fn invalidar(&self, c: Option<Caja>) {
        unsafe {
            match c {
                None => InvalidateRect(self.hwnd, null(), 0),
                Some((x0, y0, x1, y1)) => InvalidateRect(self.hwnd, &RECT { left: x0, top: y0, right: x1, bottom: y1 }, 0),
            };
        }
    }

    fn trazos_en_orden(&self) -> impl Iterator<Item = &Trazo> {
        // El resaltador va debajo de lo demás que se haya dibujado.
        let todos = || self.pila.iter().chain(self.actual.iter());
        todos().filter(|t| t.es_resaltado()).chain(todos().filter(|t| !t.es_resaltado()))
    }

    /// Vuelve a pintar desde la foto. Sin caja: toda la pantalla.
    fn recomponer(&mut self, caja: Option<Caja>) {
        let (sw, sh) = (self.sw, self.sh);
        match caja {
            None => {
                self.vista.bytes().copy_from_slice(self.foto.bytes_ref());
                let trazos: Vec<Trazo> = self.trazos_en_orden().cloned().collect();
                if let Some(mut pm) = PixmapMut::from_bytes(self.vista.bytes(), sw as u32, sh as u32) {
                    for t in &trazos {
                        t.dibujar(&mut pm, Transform::identity());
                    }
                }
                self.invalidar(None);
            }
            Some(c) => {
                let (x0, y0, x1, y1) = (c.0.max(0), c.1.max(0), c.2.min(sw), c.3.min(sh));
                if x1 <= x0 || y1 <= y0 {
                    return;
                }
                let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
                let Some(mut tmp) = Pixmap::new(w as u32, h as u32) else { return };
                let foto = self.foto.bytes_ref();
                {
                    let t = tmp.data_mut();
                    for fila in 0..h {
                        let o = ((y0 as usize + fila) * sw as usize + x0 as usize) * 4;
                        t[fila * w * 4..(fila + 1) * w * 4].copy_from_slice(&foto[o..o + w * 4]);
                    }
                }
                let tr = Transform::from_translate(-x0 as f32, -y0 as f32);
                for t in self.trazos_en_orden() {
                    let b = t.caja();
                    if b.2 < x0 || b.0 > x1 || b.3 < y0 || b.1 > y1 {
                        continue;
                    }
                    t.dibujar(&mut tmp.as_mut(), tr);
                }
                let vista = self.vista.bytes();
                let t = tmp.data();
                for fila in 0..h {
                    let o = ((y0 as usize + fila) * sw as usize + x0 as usize) * 4;
                    vista[o..o + w * 4].copy_from_slice(&t[fila * w * 4..(fila + 1) * w * 4]);
                }
                self.invalidar(Some((x0, y0, x1, y1)));
            }
        }
    }

    fn pintar_ventana(&self) {
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let r = ps.rcPaint;
            BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, self.vista.dc, r.left, r.top, SRCCOPY);
            EndPaint(self.hwnd, &ps);
        }
    }

    // ---------------------------------------------------------- dibujar
    fn en(c: Caja, x: i32, y: i32) -> bool {
        c.0 <= x && x <= c.2 && c.1 <= y && y <= c.3
    }

    fn borrar_en(&mut self, x: f32, y: f32, grosor: i32) -> bool {
        let r = (e(6.0) + e(grosor as f32) * 2) as f32;
        let antes = self.pila.len();
        self.pila.retain(|t| !t.tocado(x, y, r));
        if self.pila.len() != antes {
            self.recomponer(None);
            true
        } else {
            false
        }
    }

    /// Guarda la foto con lo dibujado (sin la pastilla) en la carpeta de
    /// fotos. Devuelve el texto para avisar.
    fn guardar(&mut self, carpeta: &str) -> String {
        let carpeta = std::path::PathBuf::from(carpeta);
        let nombre = format!("anotacion_{}.png", ahora_para_nombre());
        let (sw, sh) = (self.sw as u32, self.sh as u32);
        let Some(mut pm) = Pixmap::new(sw, sh) else { return "No se pudo guardar la foto (memoria)".into() };
        for (dst, src) in pm.data_mut().chunks_exact_mut(4).zip(self.vista.bytes_ref().chunks_exact(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
        }
        let r = std::fs::create_dir_all(&carpeta).map_err(|e| e.kind().to_string()).and_then(|_| {
            pm.save_png(carpeta.join(&nombre)).map_err(|e| e.to_string())
        });
        drop(pm);
        match r {
            Ok(_) => {
                let n = carpeta.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                format!("Guardada en {n}: {nombre}")
            }
            Err(e) => format!("No se pudo guardar la foto ({e})"),
        }
    }

    fn mostrar_aviso(&mut self, texto: &str) {
        let px = (11.0 * 96.0 / 72.0) * d::escala();
        let w = letras::medir(Letra::UiSemi, px, texto) as i32 + e(8.0);
        let h = (px * 1.6) as i32;
        let mut im = d::lienzo(w, h);
        letras::escribir(&mut im.as_mut(), (w / 2) as f32, (h / 2) as f32, texto, Letra::UiSemi, px, d::c("#7EE2A8"), H::Centro, V::Medio);
        let mut capa = Capa::nueva(CLASE_CAPA, true);
        capa.pintar(&im, self.sw / 2 - w / 2, e(84.0) - h / 2, 255);
        capa.mostrar();
        self.aviso = Some(capa);
    }
}

impl Drop for Anotacion {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DestroyCursor(self.cursor_borrador);
        }
    }
}

/// "2026-12-09_221530" con la hora del computador.
pub fn ahora_para_nombre() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

unsafe extern "system" fn proc_dibujo(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE => {
            // Al activarse queda encima de la barra: que la barra suba otra vez.
            PostMessageW(PRINCIPAL.load(Ordering::Relaxed) as HWND, WM_APP_SUBIR, 0, 0);
        }
        _ => {}
    }
    let r = con_app(|a| a.dibujo_msg(m, w, l));
    correr_despues();
    match r {
        Some(Some(v)) => v,
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub fn registrar() {
    win::registrar_clase(CLASE, Some(proc_dibujo), win::cursor_cruz());
}

// ----------------------------------------------------------------------
//  Lo que hace la app con el dibujo
// ----------------------------------------------------------------------
impl App {
    pub fn abrir_dibujo(&mut self, h: &'static str) {
        let Some(foto) = Dib::foto_de_pantalla() else { return };
        let Some(mut a) = Anotacion::nueva(h, foto) else { return };
        laser::CAPA_ABIERTA.store(true, Ordering::Relaxed);
        a.pintar_pastilla(&self.color, &self.aj.color_resaltador, self.grosor);
        unsafe {
            ShowWindow(a.hwnd, SW_SHOW);
        }
        win::al_frente(a.hwnd);
        let hwnd = a.hwnd;
        self.dibujo = Some(a);
        let _ = hwnd;
        self.subir_flotantes();
    }

    pub fn cerrar_dibujo(&mut self) {
        if self.dibujo.take().is_some() {
            laser::CAPA_ABIERTA.store(false, Ordering::Relaxed);
            unsafe {
                KillTimer(self.principal, T_DIBUJO_AVISO);
            }
            self.barra_cambio();
            self.soltar_luego(1500);
        }
    }

    pub fn poner_herramienta(&mut self, h: &'static str) {
        let (color, res, g) = (self.color.clone(), self.aj.color_resaltador.clone(), self.grosor);
        if let Some(a) = self.dibujo.as_mut() {
            if a.inicio.is_some() {
                a.inicio = None;
                if a.actual.take().is_some() {
                    a.recomponer(None);
                }
                unsafe {
                    ReleaseCapture();
                }
            }
            a.herramienta = h;
            a.pintar_pastilla(&color, &res, g);
            win::al_frente(a.hwnd);
        }
        self.subir_flotantes();
        self.barra_cambio();
    }

    /// Cambió el color o el grosor desde la barra.
    pub fn actualizar_dibujo(&mut self) {
        let (color, res, g) = (self.color.clone(), self.aj.color_resaltador.clone(), self.grosor);
        if let Some(a) = self.dibujo.as_mut() {
            a.pintar_pastilla(&color, &res, g);
        }
    }

    pub fn deshacer(&mut self) {
        if let Some(a) = self.dibujo.as_mut() {
            if a.pila.pop().is_some() {
                a.recomponer(None);
            }
        }
        self.barra_cambio();
    }

    pub fn borrar_todo(&mut self) {
        if let Some(a) = self.dibujo.as_mut() {
            if !a.pila.is_empty() {
                a.pila.clear();
                a.recomponer(None);
            }
        }
        self.barra_cambio();
    }

    fn trazo_nuevo(&self, h: &str, p: (f32, f32)) -> Option<Trazo> {
        let g = e(self.grosor as f32).max(1) as f32;
        let color = d::rgb(&self.color);
        match h {
            "pen" => Some(Trazo { forma: Forma::Linea(vec![p]), color, ancho: g }),
            "highlight" => Some(Trazo {
                forma: Forma::Resaltado(vec![p]),
                color: d::rgb(&self.aj.color_resaltador),
                ancho: (e(14.0).max(e(self.grosor as f32) * 5)) as f32,
            }),
            "rect" => Some(Trazo { forma: Forma::Rect(p, p), color, ancho: g }),
            "arrow" => Some(Trazo { forma: Forma::Flecha(p, p), color, ancho: g }),
            _ => None,
        }
    }

    pub fn dibujo_msg(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        self.dibujo.as_ref()?;
        match m {
            WM_PAINT => {
                self.dibujo.as_ref().unwrap().pintar_ventana();
                Some(0)
            }
            WM_SETCURSOR => {
                let a = self.dibujo.as_ref().unwrap();
                if (l & 0xFFFF) as u32 == HTCLIENT {
                    let c = if a.herramienta == "eraser" { a.cursor_borrador } else { win::cursor_cruz() };
                    unsafe {
                        SetCursor(c);
                    }
                    return Some(1);
                }
                None
            }
            WM_LBUTTONDOWN => {
                let (x, y) = win::xy(l);
                let a = self.dibujo.as_mut().unwrap();
                if Anotacion::en(a.caja_boton, x, y) {
                    self.cerrar_dibujo();
                    return Some(0);
                }
                if Anotacion::en(a.caja_pastilla, x, y) {
                    a.inicio = None;
                    return Some(0);
                }
                unsafe {
                    SetCapture(a.hwnd);
                }
                let p = (x as f32, y as f32);
                let h = a.herramienta;
                let nuevo = self.trazo_nuevo(h, p);
                let grosor = self.grosor;
                let a = self.dibujo.as_mut().unwrap();
                a.inicio = Some(p);
                a.ultimo = p;
                a.actual = if h == "rect" || h == "arrow" { None } else { nuevo };
                if h == "eraser" {
                    if a.borrar_en(p.0, p.1, grosor) {
                        self.barra_cambio();
                    }
                } else if h == "highlight" {
                    let c = a.actual.as_ref().map(|t| t.caja());
                    a.recomponer(c);
                }
                Some(0)
            }
            WM_MOUSEMOVE => {
                let a = self.dibujo.as_ref().unwrap();
                let Some(inicio) = a.inicio else { return Some(0) };
                let (x, y) = win::xy(l);
                let p = (x as f32, y as f32);
                let h = a.herramienta;
                let grosor = self.grosor;
                let nuevo = if (h == "rect" || h == "arrow") && a.actual.is_none() { self.trazo_nuevo(h, inicio) } else { None };
                let a = self.dibujo.as_mut().unwrap();
                match h {
                    "eraser" => {
                        if a.borrar_en(p.0, p.1, grosor) {
                            self.barra_cambio();
                        }
                    }
                    "pen" => {
                        let ultimo = a.ultimo;
                        if let Some(Trazo { forma: Forma::Linea(pts), color, ancho }) = a.actual.as_mut() {
                            pts.push(p);
                            // Solo el tramo nuevo, directo en la imagen que se ve.
                            let tramo = Trazo { forma: Forma::Linea(vec![ultimo, p]), color: *color, ancho: *ancho };
                            let caja = tramo.caja();
                            let (sw, sh) = (a.sw as u32, a.sh as u32);
                            if let Some(mut pm) = PixmapMut::from_bytes(a.vista.bytes(), sw, sh) {
                                tramo.dibujar(&mut pm, Transform::identity());
                            }
                            a.invalidar(Some(caja));
                        }
                        a.ultimo = p;
                    }
                    "highlight" => {
                        let ultimo = a.ultimo;
                        if let Some(t) = a.actual.as_mut() {
                            if let Forma::Resaltado(pts) = &mut t.forma {
                                pts.push(p);
                            }
                            let tramo = Trazo { forma: Forma::Resaltado(vec![ultimo, p]), color: t.color, ancho: t.ancho };
                            let caja = tramo.caja();
                            a.recomponer(Some(caja));
                        }
                        a.ultimo = p;
                    }
                    "rect" | "arrow" => {
                        if a.actual.is_none() {
                            a.actual = nuevo;
                        }
                        let vieja = a.actual.as_ref().map(|t| t.caja());
                        if let Some(t) = a.actual.as_mut() {
                            t.forma = if h == "rect" { Forma::Rect(inicio, p) } else { Forma::Flecha(inicio, p) };
                        }
                        let nueva = a.actual.as_ref().map(|t| t.caja());
                        let mut caja = None;
                        if let Some(v) = vieja {
                            caja = unir(caja, v);
                        }
                        if let Some(n) = nueva {
                            caja = unir(caja, n);
                        }
                        a.recomponer(caja);
                    }
                    _ => {}
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let a = self.dibujo.as_mut().unwrap();
                if a.inicio.is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if let Some(t) = a.actual.take() {
                    let vale = match &t.forma {
                        // Un clic sin mover el marcador no deja nada (como antes).
                        Forma::Linea(p) => p.len() > 1,
                        Forma::Rect(x, y) | Forma::Flecha(x, y) => x != y,
                        Forma::Resaltado(_) => true,
                    };
                    if vale {
                        a.pila.push(t);
                    }
                }
                a.inicio = None;
                self.barra_cambio();
                self.barra_al_frente();
                Some(0)
            }
            WM_CAPTURECHANGED => {
                if let Some(a) = self.dibujo.as_mut() {
                    a.inicio = None;
                    if a.actual.take().is_some() {
                        a.recomponer(None);
                    }
                }
                Some(0)
            }
            WM_KEYDOWN => {
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                let vk = w as u16;
                if vk == VK_ESCAPE {
                    self.cerrar_dibujo();
                } else if vk == VK_DELETE {
                    self.borrar_todo();
                } else if ctrl && vk == b'Z' as u16 {
                    self.deshacer();
                } else if ctrl && vk == b'S' as u16 {
                    let carpeta = self.aj.carpeta_fotos.clone();
                    let a = self.dibujo.as_mut().unwrap();
                    let texto = a.guardar(&carpeta);
                    a.mostrar_aviso(&texto);
                    unsafe {
                        SetTimer(self.principal, T_DIBUJO_AVISO, 2800, None);
                    }
                }
                Some(0)
            }
            WM_CHAR => {
                let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                let Some(ch) = char::from_u32(w as u32) else { return Some(0) };
                if ctrl || (ch as u32) < 0x20 {
                    return Some(0);
                }
                let ch = ch.to_ascii_lowercase();
                match ch {
                    '1'..='6' => {
                        let i = ch as usize - '1' as usize;
                        let c = self.aj.colores[i].clone();
                        self.elegir_color(&c);
                    }
                    '+' => self.elegir_grosor((self.grosor + 1).min(20)),
                    '-' => self.elegir_grosor((self.grosor - 1).max(1)),
                    'p' => self.poner_herramienta("pen"),
                    'h' => self.poner_herramienta("highlight"),
                    'r' => self.poner_herramienta("rect"),
                    'f' => self.poner_herramienta("arrow"),
                    'b' => self.poner_herramienta("eraser"),
                    _ => {}
                }
                Some(0)
            }
            _ => None,
        }
    }
}

/// Para el modo --fotos: un trazo de cada herramienta sobre la imagen dada
/// (que va en R, G, B como cualquier Pixmap; por eso se cambian aquí los
/// colores al revés de como van en pantalla).
pub fn muestra(pm: &mut Pixmap, grosor: i32) {
    let g = e(grosor as f32).max(1) as f32;
    let al_reves = |c: (u8, u8, u8)| (c.2, c.1, c.0);
    let trazos = [
        Trazo {
            forma: Forma::Resaltado(vec![(e(40.0) as f32, e(40.0) as f32), (e(260.0) as f32, e(40.0) as f32)]),
            color: al_reves(d::rgb("#FFE24A")),
            ancho: e(14.0).max(e(grosor as f32) * 5) as f32,
        },
        Trazo {
            forma: Forma::Linea(vec![(e(40.0) as f32, e(90.0) as f32), (e(90.0) as f32, e(70.0) as f32), (e(150.0) as f32, e(110.0) as f32)]),
            color: al_reves(d::rgb("#E5484D")),
            ancho: g,
        },
        Trazo {
            forma: Forma::Rect((e(170.0) as f32, e(70.0) as f32), (e(260.0) as f32, e(120.0) as f32)),
            color: al_reves(d::rgb("#2F6BE0")),
            ancho: g,
        },
        Trazo {
            forma: Forma::Flecha((e(40.0) as f32, e(150.0) as f32), (e(250.0) as f32, e(150.0) as f32)),
            color: al_reves(d::rgb("#1E9E5A")),
            ancho: g,
        },
    ];
    for t in &trazos {
        t.dibujar(&mut pm.as_mut(), Transform::identity());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn borrador_toca_lo_que_debe() {
        let t = Trazo { forma: Forma::Linea(vec![(0.0, 0.0), (100.0, 0.0)]), color: (0, 0, 0), ancho: 4.0 };
        assert!(t.tocado(50.0, 5.0, 4.0));
        assert!(!t.tocado(50.0, 20.0, 4.0));
        let r = Trazo { forma: Forma::Rect((10.0, 10.0), (110.0, 60.0)), color: (0, 0, 0), ancho: 4.0 };
        assert!(r.tocado(60.0, 11.0, 3.0));
        assert!(!r.tocado(60.0, 35.0, 3.0), "el centro de un rectángulo vacío no es el rectángulo");
        let f = Trazo { forma: Forma::Flecha((0.0, 0.0), (0.0, 100.0)), color: (0, 0, 0), ancho: 4.0 };
        assert!(f.tocado(2.0, 98.0, 2.0));
    }

    #[test]
    fn resaltador_no_se_oscurece_dos_veces() {
        // Un trazo que va y vuelve por el mismo sitio: el tinte es el mismo.
        let mut pm = Pixmap::new(60, 20).unwrap();
        pm.fill(Color::WHITE);
        let ida = Trazo { forma: Forma::Resaltado(vec![(5.0, 10.0), (55.0, 10.0)]), color: (255, 226, 74), ancho: 10.0 };
        let ida_vuelta =
            Trazo { forma: Forma::Resaltado(vec![(5.0, 10.0), (55.0, 10.0), (5.0, 10.0)]), color: (255, 226, 74), ancho: 10.0 };
        let mut a = pm.clone();
        ida.dibujar(&mut a.as_mut(), Transform::identity());
        let mut b = pm.clone();
        ida_vuelta.dibujar(&mut b.as_mut(), Transform::identity());
        let pa = a.pixel(30, 10).unwrap();
        let pb = b.pixel(30, 10).unwrap();
        assert_eq!((pa.red(), pa.green(), pa.blue()), (pb.red(), pb.green(), pb.blue()));
        // y sobre blanco queda del color del resaltador (en B, G, R)
        assert_eq!((pa.red(), pa.green(), pa.blue()), (74, 226, 255));
    }
}
