//! Lo que se repite al hablar con Windows: textos en UTF-16, clases de
//! ventana, el DIB (imagen en memoria que Windows sabe pintar), la escala de
//! la pantalla y la RAM del proceso.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Texto de Rust a UTF-16 terminado en cero, como lo piden las funciones W.
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn hinst() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

/// Registra una clase de ventana (una vez por nombre).
pub fn registrar_clase(nombre: &str, proc_: WNDPROC, cursor: HCURSOR) {
    let n = w(nombre);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: proc_,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst(),
        hIcon: null_mut(),
        hCursor: cursor,
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: n.as_ptr(),
        hIconSm: null_mut(),
    };
    unsafe {
        RegisterClassExW(&wc);
    }
}

pub fn cursor_flecha() -> HCURSOR {
    unsafe { LoadCursorW(null_mut(), IDC_ARROW) }
}

pub fn cursor_cruz() -> HCURSOR {
    unsafe { LoadCursorW(null_mut(), IDC_CROSS) }
}

pub fn cursor_mano() -> HCURSOR {
    unsafe { LoadCursorW(null_mut(), IDC_HAND) }
}

/// Tamaño de la pantalla principal en pixeles reales.
pub fn pantalla() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

pub fn raton() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// x e y de un LPARAM de mensaje de mouse (con signo: pueden ser negativos).
pub fn xy(l: LPARAM) -> (i32, i32) {
    let x = (l & 0xFFFF) as u16 as i16 as i32;
    let y = ((l >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

/// Imagen de 32 bits en memoria, de arriba hacia abajo, metida en un DC.
/// Los bytes van en orden B, G, R, A, con el color ya multiplicado por la
/// transparencia (lo que piden UpdateLayeredWindow y AlphaBlend).
pub struct Dib {
    pub dc: HDC,
    bmp: HBITMAP,
    viejo: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Dib {
    pub fn nuevo(w: i32, h: i32) -> Option<Dib> {
        let w = w.max(1);
        let h = h.max(1);
        unsafe {
            let pantalla = GetDC(null_mut());
            let dc = CreateCompatibleDC(pantalla);
            ReleaseDC(null_mut(), pantalla);
            if dc.is_null() {
                return None;
            }
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = 0; // BI_RGB
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let viejo = SelectObject(dc, bmp);
            Some(Dib { dc, bmp, viejo, bits: bits as *mut u8, w, h })
        }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }

    pub fn bytes_ref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) }
    }

    /// Copia una imagen de tiny-skia (R, G, B, A) a este DIB (B, G, R, A)
    /// en (x, y). Lo que se sale del DIB se recorta.
    pub fn poner_pixmap(&mut self, pm: &tiny_skia::Pixmap, x: i32, y: i32) {
        let (dw, dh) = (self.w, self.h);
        let (sw, sh) = (pm.width() as i32, pm.height() as i32);
        let src = pm.data();
        let dst = self.bytes();
        for fy in 0..sh {
            let ty = y + fy;
            if ty < 0 || ty >= dh {
                continue;
            }
            let x0 = x.max(0);
            let x1 = (x + sw).min(dw);
            if x1 <= x0 {
                continue;
            }
            for tx in x0..x1 {
                let si = ((fy * sw + (tx - x)) * 4) as usize;
                let di = ((ty * dw + tx) * 4) as usize;
                dst[di] = src[si + 2];
                dst[di + 1] = src[si + 1];
                dst[di + 2] = src[si];
                dst[di + 3] = src[si + 3];
            }
        }
    }

    /// Foto de la pantalla entera (pantalla principal) a un DIB nuevo, con
    /// el canal alfa en 255 para poder dibujar encima. Las capas de la app
    /// (la barra, las pastillas, los trazos en vivo, Configuración) no salen.
    pub fn foto_de_pantalla() -> Option<Dib> {
        let (sw, sh) = pantalla();
        let mut d = Dib::nuevo(sw, sh)?;
        let _sin_capas = SinCapas::nueva();
        unsafe {
            let pantalla = GetDC(null_mut());
            BitBlt(d.dc, 0, 0, sw, sh, pantalla, 0, 0, SRCCOPY);
            ReleaseDC(null_mut(), pantalla);
        }
        for p in d.bytes().chunks_exact_mut(4) {
            p[3] = 255;
        }
        Some(d)
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.viejo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

/// Mientras vive, las ventanas visibles de la app no salen en las fotos de la
/// pantalla, pero se siguen viendo. No basta con pedir la foto sin
/// CAPTUREBLT: con las ventanas compuestas de Windows salen igual.
struct SinCapas(Vec<HWND>);

unsafe extern "system" fn juntar_capa(h: HWND, l: LPARAM) -> BOOL {
    if IsWindowVisible(h) != 0 {
        (*(l as *mut Vec<HWND>)).push(h);
    }
    1
}

impl SinCapas {
    fn nueva() -> SinCapas {
        use windows_sys::Win32::Graphics::Dwm::DwmFlush;
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        let mut capas: Vec<HWND> = Vec::new();
        unsafe {
            EnumThreadWindows(GetCurrentThreadId(), Some(juntar_capa), &mut capas as *mut _ as LPARAM);
            // En un Windows sin esta opción (antes de 2004) la llamada falla
            // y la foto sale con las capas, como antes.
            capas.retain(|h| SetWindowDisplayAffinity(*h, WDA_EXCLUDEFROMCAPTURE) != 0);
            if !capas.is_empty() {
                // Se nota en la foto cuando Windows vuelve a componer.
                DwmFlush();
                DwmFlush();
            }
        }
        SinCapas(capas)
    }
}

impl Drop for SinCapas {
    fn drop(&mut self) {
        for h in &self.0 {
            unsafe {
                SetWindowDisplayAffinity(*h, WDA_NONE);
            }
        }
    }
}

/// RAM del proceso: (en uso, privada, pico), en MB.
pub fn memoria() -> (f64, f64, f64) {
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb);
        let mb = |n: usize| n as f64 / (1024.0 * 1024.0);
        (mb(c.WorkingSetSize), mb(c.PagefileUsage), mb(c.PeakWorkingSetSize))
    }
}

/// Devuelve a Windows la memoria que quedó libre al cerrar algo grande
/// (Configuración, el dibujo, la lupa): descarga las piezas de Windows que
/// cargaron las ventanitas de color y carpeta y ya nadie usa, junta los
/// pedazos libres y saca de la RAM lo que la app no está tocando. Si algo de
/// eso vuelve a hacer falta, Windows lo trae de nuevo solo.
pub fn soltar_memoria() {
    unsafe {
        windows_sys::Win32::System::Com::CoFreeUnusedLibrariesEx(0, 0);
        windows_sys::Win32::System::Memory::HeapCompact(windows_sys::Win32::System::Memory::GetProcessHeap(), 0);
        windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn mensaje(texto: &str, icono_error: bool) {
    let t = w(texto);
    let c = w("PunteroDidactico");
    unsafe {
        MessageBoxW(null_mut(), t.as_ptr(), c.as_ptr(), if icono_error { MB_ICONERROR } else { MB_ICONINFORMATION });
    }
}

/// Sube la ventana por encima de las otras "siempre encima".
pub fn encima_de_todo(h: HWND) {
    unsafe {
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Trae una ventana al frente con el teclado. Windows no siempre deja; si
/// no, se intenta pegando por un momento este hilo al de la ventana activa.
pub fn al_frente(h: HWND) {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    unsafe {
        if SetForegroundWindow(h) == 0 {
            let fg = GetForegroundWindow();
            let otro = GetWindowThreadProcessId(fg, null_mut());
            let yo = GetCurrentThreadId();
            if otro != 0 && otro != yo {
                AttachThreadInput(yo, otro, 1);
                SetForegroundWindow(h);
                BringWindowToTop(h);
                AttachThreadInput(yo, otro, 0);
            }
        }
        SetFocus(h);
    }
}
