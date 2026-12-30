//! Lo que pasa de largo al dibujar en vivo: la rueda y los botones que no
//! son el izquierdo llegan al programa de abajo.
//!
//! La capa de dibujo tapa toda la pantalla y normalmente se queda con el
//! mouse (así el cursor es una cruz y el clic izquierdo dibuja). Cuando el
//! gancho del mouse ve la rueda u otro botón, la capa se vuelve atravesable
//! y el evento se le entrega a Windows otra vez, que ahora sí lo manda a lo
//! de abajo. Vuelve a su estado normal con el clic izquierdo o al mover el
//! mouse un momento después.
//!
//! El gancho corre en su propio hilo y nunca espera a la app: solo decide y
//! deja un mensaje. Mientras haya mensajes sin atender, lo que siga también
//! hace fila, para que nada llegue en desorden (soltar antes de apretar).

use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::App;
use crate::laser::{self, zona_libre, PRINCIPAL};
use crate::win;

/// wParam: el mensaje del mouse y, en la mitad alta, su mouseData.
pub const WM_APP_PASO: u32 = WM_APP + 5;
/// La capa vuelve a quedarse con el mouse.
pub const WM_APP_PASO_FIN: u32 = WM_APP + 6;
/// Cambió la ventana que tiene el teclado.
pub const WM_APP_FOCO: u32 = WM_APP + 7;
/// Identificador del atajo temporal de Esc.
pub const ID_ESC: i32 = 100;

/// Marca los eventos que manda esta app, para no atenderlos dos veces.
const MARCA: usize = 0x5044_5650;
/// Cuánto debe estar quieta la rueda para que mover el mouse devuelva la cruz.
const ESPERA_MS: u32 = 200;

static ACTIVO: AtomicBool = AtomicBool::new(false);
/// La capa está atravesable.
static PASANDO: AtomicBool = AtomicBool::new(false);
static PENDIENTES: AtomicU32 = AtomicU32::new(0);
static IZQUIERDO: AtomicBool = AtomicBool::new(false);
/// Los otros botones que siguen apretados (un bit por botón).
static OTROS: AtomicU32 = AtomicU32::new(0);
static ULTIMO: AtomicU32 = AtomicU32::new(0);
static FIN_PEDIDO: AtomicBool = AtomicBool::new(false);

pub fn activo() -> bool {
    ACTIVO.load(SeqCst)
}

/// (bit del botón, si se aprieta). None: no es un botón de los que pasan.
fn otro_boton(m: u32, datos: u32) -> Option<(u32, bool)> {
    let lateral = || if datos >> 16 == 1 { 4 } else { 8 };
    match m {
        WM_RBUTTONDOWN => Some((1, true)),
        WM_RBUTTONUP => Some((1, false)),
        WM_MBUTTONDOWN => Some((2, true)),
        WM_MBUTTONUP => Some((2, false)),
        WM_XBUTTONDOWN => Some((lateral(), true)),
        WM_XBUTTONUP => Some((lateral(), false)),
        _ => None,
    }
}

fn poner_en_fila(m: u32, ms: &MSLLHOOKSTRUCT) -> bool {
    PENDIENTES.fetch_add(1, SeqCst);
    let ok = unsafe {
        PostMessageW(
            PRINCIPAL.load(SeqCst) as HWND,
            WM_APP_PASO,
            m as usize | (ms.mouseData as usize) << 32,
            laser::juntar(ms.pt.x, ms.pt.y) as isize,
        )
    } != 0;
    if !ok {
        PENDIENTES.fetch_sub(1, SeqCst);
    }
    ok
}

/// Lo llama el gancho del mouse. true: el evento se detiene aquí (la app lo
/// vuelve a mandar cuando corresponda).
pub fn en_gancho(m: u32, ms: &MSLLHOOKSTRUCT) -> bool {
    if let Some((bit, abajo)) = otro_boton(m, ms.mouseData) {
        if abajo {
            OTROS.fetch_or(bit, SeqCst);
        } else {
            OTROS.fetch_and(!bit, SeqCst);
        }
    }
    if m != WM_MOUSEMOVE {
        ULTIMO.store(ms.time, SeqCst);
    }
    if ms.dwExtraInfo == MARCA {
        return false;
    }
    let en_fila = PENDIENTES.load(SeqCst) > 0;
    let pasando = PASANDO.load(SeqCst);
    let (sw, sh) = win::pantalla();
    let fuera = ms.pt.x < 0 || ms.pt.y < 0 || ms.pt.x >= sw || ms.pt.y >= sh || zona_libre(ms.pt.x, ms.pt.y);
    match m {
        WM_MOUSEMOVE => {
            let quieto = ms.time.wrapping_sub(ULTIMO.load(SeqCst)) > ESPERA_MS;
            if pasando && !en_fila && quieto && OTROS.load(SeqCst) == 0 && !FIN_PEDIDO.swap(true, SeqCst) {
                unsafe {
                    PostMessageW(PRINCIPAL.load(SeqCst) as HWND, WM_APP_PASO_FIN, 0, 0);
                }
            }
            false
        }
        WM_LBUTTONDOWN => {
            IZQUIERDO.store(!fuera, SeqCst);
            (en_fila || pasando) && !fuera && poner_en_fila(m, ms)
        }
        WM_LBUTTONUP => {
            IZQUIERDO.store(false, SeqCst);
            en_fila && poner_en_fila(m, ms)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if fuera {
                return false;
            }
            // En medio de un trazo la página no debe moverse.
            IZQUIERDO.load(SeqCst) || ((en_fila || !pasando) && poner_en_fila(m, ms))
        }
        _ => match otro_boton(m, ms.mouseData) {
            Some((_, true)) if fuera => false,
            Some((_, true)) => IZQUIERDO.load(SeqCst) || ((en_fila || !pasando) && poner_en_fila(m, ms)),
            Some((_, false)) => en_fila && poner_en_fila(m, ms),
            None => false,
        },
    }
}

fn poner_pasar(h: HWND, si: bool) {
    if PASANDO.swap(si, SeqCst) == si {
        return;
    }
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let bit = WS_EX_TRANSPARENT as isize;
        SetWindowLongPtrW(h, GWL_EXSTYLE, if si { ex | bit } else { ex & !bit });
    }
}

/// Le entrega a Windows otra vez un evento del mouse, donde esté ahora.
fn repetir(m: u32, datos: u32) {
    let (bandera, datos) = match m {
        WM_LBUTTONDOWN => (MOUSEEVENTF_LEFTDOWN, 0),
        WM_LBUTTONUP => (MOUSEEVENTF_LEFTUP, 0),
        WM_RBUTTONDOWN => (MOUSEEVENTF_RIGHTDOWN, 0),
        WM_RBUTTONUP => (MOUSEEVENTF_RIGHTUP, 0),
        WM_MBUTTONDOWN => (MOUSEEVENTF_MIDDLEDOWN, 0),
        WM_MBUTTONUP => (MOUSEEVENTF_MIDDLEUP, 0),
        WM_XBUTTONDOWN => (MOUSEEVENTF_XDOWN, (datos >> 16) as i32),
        WM_XBUTTONUP => (MOUSEEVENTF_XUP, (datos >> 16) as i32),
        // La rueda va con signo: hacia abajo es negativa.
        WM_MOUSEWHEEL => (MOUSEEVENTF_WHEEL, (datos >> 16) as i16 as i32),
        WM_MOUSEHWHEEL => (MOUSEEVENTF_HWHEEL, (datos >> 16) as i16 as i32),
        _ => return,
    };
    let entrada = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: datos as _, dwFlags: bandera, time: 0, dwExtraInfo: MARCA },
        },
    };
    unsafe {
        SendInput(1, &entrada, std::mem::size_of::<INPUT>() as i32);
    }
}

fn es_de_la_app(h: HWND) -> bool {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut p);
        p == GetCurrentProcessId()
    }
}

impl App {
    /// Al abrir el dibujo, al cambiar de modo y al cerrarlo.
    pub fn ajustar_paso(&mut self) {
        let vivo = self.dibujo.as_ref().is_some_and(|a| a.en_vivo()) && self.con_gancho;
        PASANDO.store(false, SeqCst);
        FIN_PEDIDO.store(false, SeqCst);
        OTROS.store(0, SeqCst);
        IZQUIERDO.store(false, SeqCst);
        let antes = ACTIVO.swap(vivo, SeqCst);
        if vivo {
            laser::prender_gancho();
        } else if antes {
            laser::apagar_gancho();
        }
        self.foco_cambio();
    }

    /// Un evento que el gancho detuvo.
    pub fn paso_msg(&mut self, w: WPARAM, l: LPARAM) {
        let (m, datos) = (w as u32, (w >> 32) as u32);
        let (x, y) = laser::separar(l as u64);
        // La ventana de dibujo empieza en (0, 0): sus coordenadas son las de
        // la pantalla.
        let punto = ((y as u32 & 0xFFFF) << 16 | (x as u32 & 0xFFFF)) as LPARAM;
        match self.dibujo.as_ref().filter(|a| a.en_vivo()).map(|a| (a.hwnd, a.dibujando())) {
            None => repetir(m, datos),
            Some((h, dibujando)) => match m {
                WM_LBUTTONDOWN => {
                    poner_pasar(h, false);
                    // Un menú abierto con el clic derecho queda encima de la
                    // capa: ese clic es para el menú.
                    if es_de_la_app(unsafe { WindowFromPoint(POINT { x, y }) }) {
                        win::al_frente(h);
                        self.dibujo_msg(WM_LBUTTONDOWN, 0, punto);
                    } else {
                        IZQUIERDO.store(false, SeqCst);
                        repetir(m, datos);
                    }
                }
                WM_LBUTTONUP if dibujando => {
                    self.dibujo_msg(WM_LBUTTONUP, 0, punto);
                }
                WM_LBUTTONUP => repetir(m, datos),
                _ => {
                    poner_pasar(h, true);
                    repetir(m, datos);
                }
            },
        }
        PENDIENTES.fetch_sub(1, SeqCst);
    }

    /// La rueda le llegó a la capa sin pasar por el gancho (puede ocurrir
    /// con los dedos en el panel táctil): también es para lo de abajo.
    pub fn paso_rueda(&mut self, m: u32, w: WPARAM) {
        let Some(h) = self.dibujo.as_ref().filter(|a| a.en_vivo() && !a.dibujando()).map(|a| a.hwnd) else { return };
        if !activo() || unsafe { GetMessageExtraInfo() } as usize == MARCA {
            return;
        }
        ULTIMO.store(unsafe { GetTickCount() }, SeqCst);
        poner_pasar(h, true);
        repetir(m, w as u32 & 0xFFFF_0000);
    }

    /// La capa vuelve a quedarse con el mouse.
    pub fn paso_fin(&mut self) {
        FIN_PEDIDO.store(false, SeqCst);
        let Some(h) = self.dibujo.as_ref().filter(|a| a.en_vivo()).map(|a| a.hwnd) else { return };
        poner_pasar(h, false);
        // Los menús no son la ventana activa: si el mouse está sobre uno, no
        // se tapa.
        let (x, y) = win::raton();
        let activa = unsafe { GetForegroundWindow() };
        if !activa.is_null() && unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) } == activa {
            self.subir_sobre(activa);
        }
    }

    /// Un clic derecho trae al frente la ventana de abajo; si es de las que
    /// van siempre encima, tapa los trazos.
    fn subir_sobre(&mut self, otra: HWND) {
        let Some(h) = self.dibujo.as_ref().filter(|a| a.en_vivo()).map(|a| a.hwnd) else { return };
        if !es_de_la_app(otra) && unsafe { GetWindowLongW(otra, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0 {
            win::encima_de_todo(h);
            self.subir_flotantes();
        }
    }

    /// Un clic derecho le da el teclado al programa de abajo. Para que Esc
    /// siga siendo «volver al mouse» (y no cierre la presentación), mientras
    /// tanto se pide como atajo.
    pub fn foco_cambio(&mut self) {
        let activa = unsafe { GetForegroundWindow() };
        let afuera = activo() && !es_de_la_app(activa);
        if afuera {
            // Ahora, antes de que salga su menú, que debe quedar encima.
            self.subir_sobre(activa);
        }
        if afuera == self.esc_pedido {
            return;
        }
        unsafe {
            if afuera {
                self.esc_pedido = RegisterHotKey(self.principal, ID_ESC, MOD_NOREPEAT, VK_ESCAPE as u32) != 0;
            } else {
                UnregisterHotKey(self.principal, ID_ESC);
                self.esc_pedido = false;
            }
        }
    }
}

/// Avisa que cambió la ventana activa (se atiende cuando la app esté libre).
pub fn avisar_foco() {
    unsafe {
        let h = PRINCIPAL.load(SeqCst) as HWND;
        if h != null_mut() {
            PostMessageW(h, WM_APP_FOCO, 0, 0);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ev(datos: u32, t: u32, marca: usize) -> MSLLHOOKSTRUCT {
        MSLLHOOKSTRUCT { pt: POINT { x: 5, y: 5 }, mouseData: datos, flags: 0, time: t, dwExtraInfo: marca }
    }

    #[test]
    fn que_se_detiene_y_que_pasa() {
        // Una sola prueba: el estado es compartido.
        let limpiar = |pasando: bool| {
            PASANDO.store(pasando, SeqCst);
            PENDIENTES.store(0, SeqCst);
            IZQUIERDO.store(false, SeqCst);
            OTROS.store(0, SeqCst);
        };
        limpiar(false);
        assert!(!en_gancho(WM_LBUTTONDOWN, &ev(0, 1, 0)), "el clic izquierdo va directo a la capa");
        assert!(en_gancho(WM_MOUSEWHEEL, &ev(120 << 16, 2, 0)), "a mitad de un trazo la rueda no hace nada");
        assert_eq!(PENDIENTES.load(SeqCst), 0, "ni queda para después");
        assert!(!en_gancho(WM_LBUTTONUP, &ev(0, 3, 0)));
        assert!(en_gancho(WM_MOUSEWHEEL, &ev(120 << 16, 4, 0)), "la primera vuelta de la rueda se detiene");
        assert!(en_gancho(WM_RBUTTONDOWN, &ev(0, 5, 0)), "y lo que sigue hace fila");
        assert!(en_gancho(WM_RBUTTONUP, &ev(0, 6, 0)));
        assert_eq!(PENDIENTES.load(SeqCst), 3);
        assert!(!en_gancho(WM_MOUSEWHEEL, &ev(120 << 16, 7, MARCA)), "lo que repite la app no se detiene");
        limpiar(true);
        assert!(!en_gancho(WM_MOUSEWHEEL, &ev(120 << 16, 8, 0)), "con la capa atravesable, pasa derecho");
        assert!(en_gancho(WM_LBUTTONDOWN, &ev(0, 9, 0)), "el clic izquierdo espera a que la capa vuelva");
        assert!(en_gancho(WM_LBUTTONUP, &ev(0, 10, 0)), "y al soltar también hace fila");
        limpiar(false);
        assert_eq!(otro_boton(WM_XBUTTONDOWN, 1 << 16), Some((4, true)));
        assert_eq!(otro_boton(WM_XBUTTONUP, 2 << 16), Some((8, false)));
    }
}
