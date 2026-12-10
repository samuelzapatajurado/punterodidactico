//! Lupa: una foto de la pantalla, agrandada alrededor del mouse.
//!
//! La foto se toma una vez al abrir (queda congelada, como antes) y solo se
//! vuelve a pintar cuando el mouse se mueve o gira la rueda: quieto no gasta
//! nada. El agrandado es bilineal, el mismo suavizado de la versión anterior,
//! repartido entre los núcleos del procesador para que alcance a 60 cuadros
//! por segundo (el suavizado de Windows tarda unos 50 ms en una pantalla
//! grande, y el rápido se ve pixelado).
//!
//! La pastilla de arriba va en su propia capa: no hay que pegarla otra vez en
//! cada cuadro.

use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{con_app, correr_despues, App, WM_APP_SUBIR};
use crate::barra::CLASE_CAPA;
use crate::capa::Capa;
use crate::dibujo::{self as d, Parte};
use crate::laser::{self, PRINCIPAL};
use crate::win::{self, Dib};

pub const CLASE: &str = "PunteroDidacticoLupa";

pub struct Lupa {
    pub hwnd: HWND,
    foto: Dib,
    /// Lo que se ve: la foto agrandada.
    vista: Dib,
    sw: i32,
    sh: i32,
    pub factor: f32,
    centro: (i32, i32),
    pastilla: Capa,
    caja_boton: (i32, i32, i32, i32),
    factor_pastilla: i32,
    /// Hay que volver a agrandar antes de pintar.
    sucia: bool,
}

/// Agranda la región reg = (x, y, ancho, alto) de la foto `src` (ancho de
/// fila `sw` pixeles) a todo `dst` (dw x dh), con interpolación bilineal
/// como Pillow BILINEAR (cada pixel se toma por su centro y en los bordes se
/// repite el último). Los pixeles van en B, G, R, A.
pub fn agrandar(src: &[u8], sw: usize, reg: (i32, i32, i32, i32), dst: &mut [u8], dw: usize, dh: usize) {
    let (rx, ry) = (reg.0.max(0) as usize, reg.1.max(0) as usize);
    let (rw, rh) = (reg.2.max(1) as usize, reg.3.max(1) as usize);
    // Por cada columna: dónde están los dos pixeles de la foto y cuánto pesa
    // el de la derecha (de 0 a 256).
    let rx_ = rw as f32 / dw as f32;
    let cols: Vec<(usize, usize, u32)> = (0..dw)
        .map(|o| {
            let s = ((o as f32 + 0.5) * rx_ - 0.5).max(0.0);
            let i0 = (s as usize).min(rw - 1);
            let f = (((s - i0 as f32) * 256.0).round() as u32).min(256);
            let i1 = (i0 + 1).min(rw - 1);
            ((rx + i0) * 4, (rx + i1) * 4, f)
        })
        .collect();
    // Los pixeles se leen y escriben como u32 (B, G, R, A juntos).
    let src: &[u32] = unsafe { std::slice::from_raw_parts(src.as_ptr() as *const u32, src.len() / 4) };
    let dst: &mut [u32] = unsafe { std::slice::from_raw_parts_mut(dst.as_mut_ptr() as *mut u32, dst.len() / 4) };
    let cols: Vec<(usize, usize, u32)> = cols.into_iter().map(|(a, b, f)| (a / 4, b / 4, f)).collect();
    let ry_ = rh as f32 / dh as f32;
    let hilos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let por_hilo = dh.div_ceil(hilos).max(1);
    // Una fila de la foto, interpolada de lado (se reusa en las filas vecinas).
    let de_lado = |j: usize, sal: &mut [u32]| {
        let fila = &src[(ry + j) * sw..(ry + j + 1) * sw];
        for (o, &(c0, c1, fx)) in sal.iter_mut().zip(cols.iter()) {
            *o = mezcla(fila[c0], fila[c1], fx);
        }
    };
    std::thread::scope(|s| {
        for (k, trozo) in dst[..dw * dh].chunks_mut(por_hilo * dw).enumerate() {
            let de_lado = &de_lado;
            s.spawn(move || {
                let (mut a, mut b) = (vec![0u32; dw], vec![0u32; dw]);
                let (mut ja, mut jb) = (usize::MAX, usize::MAX);
                for (j, fila) in trozo.chunks_exact_mut(dw).enumerate() {
                    let o = k * por_hilo + j;
                    let sy = ((o as f32 + 0.5) * ry_ - 0.5).max(0.0);
                    let j0 = (sy as usize).min(rh - 1);
                    let fy = (((sy - j0 as f32) * 256.0).round() as u32).min(256);
                    let j1 = (j0 + 1).min(rh - 1);
                    if ja != j0 {
                        if jb == j0 {
                            std::mem::swap(&mut a, &mut b);
                            std::mem::swap(&mut ja, &mut jb);
                        } else {
                            de_lado(j0, &mut a);
                            ja = j0;
                        }
                    }
                    if jb != j1 {
                        de_lado(j1, &mut b);
                        jb = j1;
                    }
                    if fy == 0 {
                        fila.copy_from_slice(&a);
                    } else {
                        for ((o, &x), &y) in fila.iter_mut().zip(a.iter()).zip(b.iter()) {
                            *o = mezcla(x, y, fy);
                        }
                    }
                }
            });
        }
    });
}

/// Mezcla dos pixeles (los cuatro canales a la vez): f va de 0 (todo a)
/// a 256 (todo b).
#[inline(always)]
fn mezcla(a: u32, b: u32, f: u32) -> u32 {
    let g = 256 - f;
    let rb = (((a & 0x00FF_00FF) * g + (b & 0x00FF_00FF) * f) >> 8) & 0x00FF_00FF;
    let ag = (((a >> 8) & 0x00FF_00FF) * g + ((b >> 8) & 0x00FF_00FF) * f) & 0xFF00_FF00;
    rb | ag
}

/// Qué parte de la foto se ve: (x, y, ancho, alto), como el recorte de antes.
pub fn region(sw: i32, sh: i32, factor: f32, cx: i32, cy: i32) -> (i32, i32, i32, i32) {
    let (rw, rh) = (sw as f32 / factor, sh as f32 / factor);
    let x0 = (cx as f32 - rw / 2.0).min(sw as f32 - rw).max(0.0);
    let y0 = (cy as f32 - rh / 2.0).min(sh as f32 - rh).max(0.0);
    let (a, b) = (x0 as i32, y0 as i32);
    ((a), (b), ((x0 + rw) as i32 - a).max(1), ((y0 + rh) as i32 - b).max(1))
}

/// "2,0×": el aumento con coma decimal.
pub fn texto_factor(f: f32) -> String {
    format!("{f:.1}×").replace('.', ",")
}

impl Lupa {
    fn nueva(foto: Dib, factor: f32) -> Option<Lupa> {
        let (sw, sh) = (foto.w, foto.h);
        let vista = Dib::nuevo(sw, sh)?;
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
        Some(Lupa {
            hwnd,
            foto,
            vista,
            sw,
            sh,
            factor,
            centro: win::raton(),
            pastilla: Capa::nueva(CLASE_CAPA, true),
            caja_boton: (0, 0, 0, 0),
            factor_pastilla: -1,
            sucia: true,
        })
    }

    pub fn subir_pastilla(&self) {
        self.pastilla.encima_de_todo();
    }

    fn pintar_pastilla(&mut self) {
        let clave = (self.factor * 100.0).round() as i32;
        if clave == self.factor_pastilla {
            return;
        }
        self.factor_pastilla = clave;
        let f = texto_factor(self.factor);
        let partes = [
            Parte::Fuerte("Lupa"),
            Parte::Suave(&f),
            Parte::Sep,
            Parte::Tecla("Rueda", "acercar o alejar"),
            Parte::Suave("mueve el mouse para recorrer"),
        ];
        let (im, (x, y), caja) = d::pastilla(self.sw, &partes, ("Salir", "Esc"));
        self.caja_boton = caja;
        self.pastilla.pintar(&im, x, y, 255);
        if !self.pastilla.visible {
            self.pastilla.mostrar();
        }
        self.pastilla.encima_de_todo();
    }

    /// Algo cambió (mouse o rueda): pedir un cuadro nuevo. Windows junta
    /// los pedidos, así que si el mouse va más rápido que los cuadros no se
    /// acumulan.
    fn cambio(&mut self) {
        self.sucia = true;
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    fn pintar_ventana(&mut self) {
        let (sw, sh) = (self.sw as usize, self.sh as usize);
        if self.sucia {
            let reg = region(self.sw, self.sh, self.factor, self.centro.0, self.centro.1);
            agrandar(self.foto.bytes_ref(), sw, reg, self.vista.bytes(), sw, sh);
            self.sucia = false;
        }
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let r = ps.rcPaint;
            BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, self.vista.dc, r.left, r.top, SRCCOPY);
            EndPaint(self.hwnd, &ps);
        }
    }
}

impl Drop for Lupa {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn proc_lupa(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE => {
            PostMessageW(PRINCIPAL.load(Ordering::Relaxed) as HWND, WM_APP_SUBIR, 0, 0);
        }
        _ => {}
    }
    let r = con_app(|a| a.lupa_msg(m, w, l));
    correr_despues();
    match r {
        Some(Some(v)) => v,
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub fn registrar() {
    win::registrar_clase(CLASE, Some(proc_lupa), win::cursor_cruz());
}

impl App {
    pub fn abrir_lupa(&mut self) {
        let Some(foto) = Dib::foto_de_pantalla() else { return };
        let Some(mut lu) = Lupa::nueva(foto, self.aj.zoom_inicial as f32) else { return };
        laser::CAPA_ABIERTA.store(true, Ordering::Relaxed);
        lu.pintar_pastilla();
        unsafe {
            ShowWindow(lu.hwnd, SW_SHOW);
        }
        win::al_frente(lu.hwnd);
        self.lupa = Some(lu);
        self.subir_flotantes();
    }

    pub fn cerrar_lupa(&mut self) {
        if self.lupa.take().is_some() {
            laser::CAPA_ABIERTA.store(false, Ordering::Relaxed);
            self.barra_cambio();
            self.soltar_luego(1500);
        }
    }

    pub fn lupa_msg(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let lu = self.lupa.as_mut()?;
        match m {
            WM_PAINT => {
                lu.pintar_ventana();
                Some(0)
            }
            WM_MOUSEMOVE => {
                let p = win::xy(l);
                if p != lu.centro {
                    lu.centro = p;
                    lu.cambio();
                }
                Some(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((w >> 16) & 0xFFFF) as u16 as i16;
                let antes = lu.factor;
                lu.factor = if delta > 0 { lu.factor * 1.25 } else { lu.factor / 1.25 };
                lu.factor = lu.factor.clamp(1.0, 8.0);
                if lu.factor != antes {
                    lu.pintar_pastilla();
                    lu.cambio();
                }
                Some(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = win::xy(l);
                let c = lu.caja_boton;
                if c.0 <= x && x <= c.2 && c.1 <= y && y <= c.3 {
                    self.cerrar_lupa();
                }
                Some(0)
            }
            WM_KEYDOWN => {
                if w as u16 == VK_ESCAPE {
                    self.cerrar_lupa();
                }
                Some(0)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn region_como_antes() {
        // Al 2x en el centro se ve la mitad del medio.
        assert_eq!(region(2560, 1600, 2.0, 1280, 800), (640, 400, 1280, 800));
        // En una esquina no se sale de la foto.
        assert_eq!(region(2560, 1600, 2.0, 0, 0), (0, 0, 1280, 800));
        assert_eq!(region(2560, 1600, 2.0, 2559, 1599), (1280, 800, 1280, 800));
        // Al 1x se ve todo.
        assert_eq!(region(2560, 1600, 1.0, 100, 100), (0, 0, 2560, 1600));
        assert_eq!(texto_factor(2.0), "2,0×");
        assert_eq!(texto_factor(2.5), "2,5×");
    }
}
