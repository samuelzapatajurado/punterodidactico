//! Capas: ventanas con transparencia por pixel (barra, globo, menú, láser,
//! avisos, pastillas). Se les da una imagen RGBA y Windows la pone tal cual
//! encima de lo que haya, con sombras y bordes suaves (UpdateLayeredWindow).
//!
//! La imagen se copia a un DIB solo mientras se le entrega a Windows y luego
//! se suelta: Windows guarda su propia copia para dibujarla, y así la capa
//! no ocupa RAM mientras no cambia.

use std::ptr::{null, null_mut};

use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::{self, Dib};

pub struct Capa {
    pub hwnd: HWND,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub visible: bool,
    pintada: bool,
}

fn mezcla(opacidad: u8) -> BLENDFUNCTION {
    BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: opacidad, AlphaFormat: AC_SRC_ALPHA as u8 }
}

impl Capa {
    /// Crea la ventana sin mostrarla. pasa_clics: el mouse la atraviesa.
    pub fn nueva(clase: &str, pasa_clics: bool) -> Capa {
        let mut ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        if pasa_clics {
            ex |= WS_EX_TRANSPARENT;
        }
        let c = win::w(clase);
        let hwnd = unsafe {
            CreateWindowExW(ex, c.as_ptr(), null(), WS_POPUP, -100, -100, 1, 1, null_mut(), null_mut(), win::hinst(), null())
        };
        Capa { hwnd, x: -100, y: -100, w: 1, h: 1, visible: false, pintada: false }
    }

    /// Pone la imagen en la ventana, en (x, y) de la pantalla.
    pub fn pintar(&mut self, im: &Pixmap, x: i32, y: i32, opacidad: u8) -> bool {
        let (w, h) = (im.width() as i32, im.height() as i32);
        let Some(mut dib) = Dib::nuevo(w, h) else { return false };
        dib.poner_pixmap(im, 0, 0);
        let ok = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &POINT { x, y },
                &SIZE { cx: w, cy: h },
                dib.dc,
                &POINT { x: 0, y: 0 },
                0,
                &mezcla(opacidad),
                ULW_ALPHA,
            )
        } != 0;
        self.x = x;
        self.y = y;
        self.w = w;
        self.h = h;
        self.pintada = ok;
        ok
    }

    pub fn mover(&mut self, x: i32, y: i32) {
        self.x = x;
        self.y = y;
        unsafe {
            SetWindowPos(self.hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn mostrar(&mut self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        win::encima_de_todo(self.hwnd);
        self.visible = true;
    }

    pub fn esconder(&mut self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
    }

    pub fn encima_de_todo(&self) {
        if self.visible {
            win::encima_de_todo(self.hwnd);
        }
    }

    pub fn caja(&self) -> (i32, i32, i32, i32) {
        (self.x, self.y, self.x + self.w, self.y + self.h)
    }
}

impl Drop for Capa {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
