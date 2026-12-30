//! La app: junta las piezas (atajos globales, gancho del mouse, barra, capas
//! y Configuración) y reparte los mensajes de Windows.
//!
//! Todo corre en un solo hilo que duerme hasta que Windows tiene algo para
//! él (un atajo, el mouse sobre la barra, un temporizador): en reposo no se
//! despierta nunca. El gancho del mouse, que solo existe con el láser
//! prendido, vive en su propio hilo (ver laser.rs).
//!
//! Con --prueba no registra atajos, ni gancho del mouse, ni esconde el
//! cursor, ni mira si hay otra copia: así lo usan las pruebas.

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::ajustes::{leer_atajo, Ajustes, ACCIONES};
use crate::anotacion::{self, Anotacion};
use crate::barra::{Barra, CLASE_BARRA, CLASE_CAPA, CLASE_MENU};
use crate::capa::Capa;
use crate::config::{self, Config};
use crate::dibujo::{self as d, e};
use crate::laser::{self, Estela, Laser, WM_APP_ESTELA, WM_APP_RATON};
use crate::lupa::{self, Lupa};
use crate::paso;
use crate::win;

pub const CLASE_PRINCIPAL: &str = "PunteroDidacticoPrincipal";
pub const NOMBRE_EVENTO: &str = "Local\\PunteroDidactico_mostrar";

/// Pide una acción por su número en ACCIONES (lo usan las pruebas).
pub const WM_APP_ACCION: u32 = WM_APP + 3;
/// Vuelve a subir la barra y las pastillas (tras activar el dibujo o la lupa).
pub const WM_APP_SUBIR: u32 = WM_APP + 4;

pub const T_GLOBO: usize = 1;
pub const T_INICIO: usize = 2;
pub const T_ESTELA: usize = 3;
pub const T_DIBUJO_AVISO: usize = 5;
pub const T_SOLTAR: usize = 6;
pub const T_AVISO: usize = 1000;

pub const HERRAMIENTAS_DIBUJO: [&str; 5] = ["pen", "highlight", "rect", "arrow", "eraser"];

/// Lo que hay que hacer después de soltar la app (ventanas que esperan al
/// usuario, como elegir un color o una carpeta).
pub enum Despues {
    Config(config::Pedido),
}

pub struct App {
    pub prueba: bool,
    /// Si al dibujar en vivo se pone el gancho del mouse.
    pub con_gancho: bool,
    pub esc_pedido: bool,
    pub principal: HWND,
    pub aj: Ajustes,
    pub color: String,
    pub grosor: i32,
    pub barra: Barra,
    pub laser: Option<Laser>,
    pub estela: Option<Estela>,
    pub dibujo: Option<Anotacion>,
    pub lupa: Option<Lupa>,
    pub config: Option<Config>,
    avisos: Vec<(usize, Capa)>,
    aviso_sig: usize,
    atajos_ids: Vec<(i32, &'static str)>,
    pub atajos_fallidos: Vec<String>,
    avisar_fallidos: bool,
    cursor_escondido: bool,
    pub despues: Vec<Despues>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Corre f con la app. Si la app ya está ocupada (Windows mandó un mensaje
/// mientras se atendía otro), devuelve None y el mensaje sigue su camino
/// normal.
pub fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|c| match c.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

/// Atiende lo pendiente que necesita la app suelta (diálogos de Windows).
pub fn correr_despues() {
    loop {
        let Some(Some(d)) = con_app(|a| if a.despues.is_empty() { None } else { Some(a.despues.remove(0)) }) else {
            break;
        };
        match d {
            Despues::Config(p) => config::atender(p),
        }
    }
}

fn despachar(h: HWND, m: u32, w: WPARAM, l: LPARAM, f: impl FnOnce(&mut App) -> Option<LRESULT>) -> LRESULT {
    let r = con_app(f);
    correr_despues();
    match r {
        Some(Some(v)) => v,
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

unsafe extern "system" fn proc_principal(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_QUERYENDSESSION || m == WM_ENDSESSION {
        devolver_cursor_sistema();
    }
    despachar(h, m, w, l, |a| a.principal_msg(m, w, l))
}

unsafe extern "system" fn proc_barra(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    despachar(h, m, w, l, |a| a.barra_msg(m, w, l))
}

unsafe extern "system" fn proc_menu(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    despachar(h, m, w, l, |a| a.menu_msg(m, w, l))
}

unsafe extern "system" fn proc_capa(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    DefWindowProcW(h, m, w, l)
}

fn devolver_cursor_sistema() {
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0);
    }
}

impl App {
    // ---------------------------------------------------------- estado
    pub fn herramienta_activa(&self) -> Option<&'static str> {
        if self.laser.is_some() {
            Some("laser")
        } else if let Some(dd) = &self.dibujo {
            Some(dd.herramienta)
        } else if self.lupa.is_some() {
            Some("zoom")
        } else {
            None
        }
    }

    pub fn dibujo_abierto(&self) -> bool {
        self.dibujo.as_ref().map(|dd| dd.hay_algo()).unwrap_or(false)
    }

    // ---------------------------------------------------------- mensajes
    fn principal_msg(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match m {
            WM_HOTKEY => {
                let id = w as i32;
                if id == paso::ID_ESC {
                    self.cerrar_dibujo();
                    return Some(0);
                }
                if let Some((_, accion)) = self.atajos_ids.iter().find(|(i, _)| *i == id) {
                    let accion = *accion;
                    self.manejar(accion);
                }
                Some(0)
            }
            WM_APP_ACCION => {
                if let Some((accion, _)) = ACCIONES.get(w) {
                    self.manejar(accion);
                }
                Some(0)
            }
            WM_APP_SUBIR => {
                self.subir_flotantes();
                Some(0)
            }
            paso::WM_APP_PASO => {
                self.paso_msg(w, l);
                Some(0)
            }
            paso::WM_APP_PASO_FIN => {
                self.paso_fin();
                Some(0)
            }
            paso::WM_APP_FOCO => {
                self.foco_cambio();
                Some(0)
            }
            WM_APP_RATON => {
                let (x, y) = laser::tomar_pos();
                if let Some(lz) = self.laser.as_mut() {
                    lz.mover(x, y);
                }
                Some(0)
            }
            WM_APP_ESTELA => {
                let (x, y) = laser::separar(l as u64);
                let aj = self.aj.clone();
                let grosor = self.grosor;
                if let Some(es) = self.estela.as_mut() {
                    match w {
                        0 => es.empezar(x, y),
                        1 => {
                            es.seguir(x, y, &aj, grosor);
                            unsafe {
                                SetTimer(self.principal, T_ESTELA, 30, None);
                            }
                        }
                        _ => es.terminar(),
                    }
                }
                Some(0)
            }
            WM_TIMER => {
                match w {
                    T_GLOBO => self.mostrar_globo(),
                    T_INICIO => {
                        unsafe {
                            KillTimer(self.principal, T_INICIO);
                        }
                        self.aviso_inicio();
                    }
                    T_SOLTAR => {
                        unsafe {
                            KillTimer(self.principal, T_SOLTAR);
                        }
                        win::soltar_memoria();
                    }
                    T_ESTELA => {
                        let color = self.aj.laser_color.clone();
                        let sigue = self.estela.as_mut().map(|es| es.latir(&color)).unwrap_or(false);
                        if !sigue {
                            unsafe {
                                KillTimer(self.principal, T_ESTELA);
                            }
                        }
                    }
                    T_DIBUJO_AVISO => {
                        unsafe {
                            KillTimer(self.principal, T_DIBUJO_AVISO);
                        }
                        if let Some(dd) = self.dibujo.as_mut() {
                            dd.quitar_aviso();
                        }
                    }
                    n if n >= T_AVISO => {
                        unsafe {
                            KillTimer(self.principal, n);
                        }
                        self.avisos.retain(|(id, _)| *id != n);
                    }
                    _ => {}
                }
                Some(0)
            }
            WM_SETTINGCHANGE => {
                // Cambió el tema claro u oscuro de Windows.
                if self.aj.tema == "windows" {
                    self.config_tema_cambio();
                }
                None
            }
            _ => None,
        }
    }

    // ---------------------------------------------------------- avisos
    fn aviso_inicio(&mut self) {
        let mut partes = Vec::new();
        let b = self.aj.atajo("barra").to_string();
        let c = self.aj.atajo("config").to_string();
        if !b.is_empty() {
            partes.push(format!("{b} muestra la barra"));
        }
        if !c.is_empty() {
            partes.push(format!("{c} la configuración"));
        }
        let texto = if partes.is_empty() { "Usa la barra flotante".to_string() } else { partes.join(" · ") };
        self.avisar("PunteroDidactico está listo", &texto, 4.5);
    }

    pub fn avisar(&mut self, titulo: &str, texto: &str, segundos: f32) {
        let im = d::imagen_aviso(titulo, texto);
        let (sw, sh) = win::pantalla();
        let mut capa = Capa::nueva(CLASE_CAPA, true);
        capa.pintar(&im, sw - im.width() as i32 - e(10.0), sh - im.height() as i32 - e(56.0), 255);
        capa.mostrar();
        let id = T_AVISO + self.aviso_sig;
        self.aviso_sig += 1;
        unsafe {
            SetTimer(self.principal, id, (segundos * 1000.0) as u32, None);
        }
        self.avisos.push((id, capa));
    }

    // ---------------------------------------------------------- acciones
    pub fn manejar(&mut self, accion: &str) {
        match accion {
            "quit" => self.salir(),
            "barra" => {
                if self.barra.visible() {
                    self.esconder_barra();
                } else {
                    self.mostrar_barra();
                }
            }
            "config" => self.abrir_config(),
            "laser" => {
                if self.laser.is_some() {
                    self.apagar_laser();
                } else {
                    self.cerrar_dibujo();
                    self.cerrar_lupa();
                    self.prender_laser();
                }
            }
            "zoom" => {
                if self.lupa.is_some() {
                    self.cerrar_lupa();
                } else {
                    self.apagar_laser();
                    self.cerrar_dibujo();
                    self.cerrar_menu();
                    self.abrir_lupa();
                }
            }
            h if HERRAMIENTAS_DIBUJO.contains(&h) => {
                self.apagar_laser();
                self.cerrar_lupa();
                let h: &'static str = HERRAMIENTAS_DIBUJO.iter().find(|x| **x == h).unwrap();
                match self.dibujo.as_ref().map(|dd| dd.herramienta) {
                    Some(actual) if actual == h => self.cerrar_dibujo(),
                    Some(_) => self.poner_herramienta(h),
                    None => self.abrir_dibujo(h),
                }
            }
            _ => {}
        }
        self.barra_cambio();
    }

    pub fn barra_cambio(&mut self) {
        self.pintar_barra();
        self.seguir_menu();
    }

    pub fn elegir_color(&mut self, color: &str) {
        self.color = color.to_string();
        let h = self.dibujo.as_ref().map(|dd| dd.herramienta);
        match h {
            Some("highlight") | Some("eraser") => self.poner_herramienta("pen"),
            Some(_) => self.actualizar_dibujo(),
            None => {}
        }
        self.barra_cambio();
    }

    pub fn elegir_grosor(&mut self, g: i32) {
        self.grosor = g.clamp(1, 20);
        if self.dibujo.is_some() {
            self.actualizar_dibujo();
        }
        self.seguir_menu();
    }

    /// Tras abrir el dibujo o la lupa (que se ponen encima de todo), la barra
    /// y lo demás que flota vuelven a quedar arriba.
    pub fn subir_flotantes(&mut self) {
        if let Some(dd) = self.dibujo.as_ref() {
            dd.subir_pastilla();
        }
        if let Some(lu) = self.lupa.as_ref() {
            lu.subir_pastilla();
        }
        self.barra_al_frente();
        if let Some(lz) = self.laser.as_ref() {
            lz.al_frente();
        }
    }

    // ---------------------------------------------------------- láser
    fn prender_laser(&mut self) {
        if self.aj.estela {
            self.estela = Some(Estela::nueva());
            laser::ESTELA_ACTIVA.store(true, Ordering::Relaxed);
        }
        self.laser = Some(Laser::nuevo(&self.aj));
        laser::LASER_ACTIVO.store(true, Ordering::Relaxed);
        if !self.prueba {
            laser::prender_gancho();
        }
        self.esconder_cursor();
        self.barra_al_frente();
    }

    pub fn apagar_laser(&mut self) {
        if self.laser.is_none() {
            return; // el gancho puede estar en uso por el dibujo en vivo
        }
        laser::ESTELA_ACTIVA.store(false, Ordering::Relaxed);
        laser::LASER_ACTIVO.store(false, Ordering::Relaxed);
        laser::apagar_gancho();
        self.devolver_cursor();
        self.laser = None;
        self.estela = None;
        unsafe {
            KillTimer(self.principal, T_ESTELA);
        }
        self.soltar_luego(1500);
    }

    /// Cambió el color, el tamaño o la estela en Configuración.
    pub fn laser_cambio(&mut self) {
        if self.laser.is_none() {
            return;
        }
        if self.aj.estela && self.estela.is_none() {
            self.estela = Some(Estela::nueva());
            laser::ESTELA_ACTIVA.store(true, Ordering::Relaxed);
        } else if !self.aj.estela && self.estela.is_some() {
            laser::ESTELA_ACTIVA.store(false, Ordering::Relaxed);
            self.estela = None;
        }
        let aj = self.aj.clone();
        if let Some(lz) = self.laser.as_mut() {
            lz.repintar(&aj);
        }
    }

    // ---------------------------------------------------------- cursor
    /// Con el láser prendido, la flecha de Windows estorba: se cambia por
    /// una transparente (también la de texto y la mano). Al apagar el láser
    /// o salir, vuelven las normales.
    fn esconder_cursor(&mut self) {
        if self.prueba || self.cursor_escondido {
            return;
        }
        let n = 32 * 32 / 8;
        let y_ = vec![0xFFu8; n];
        let o_ = vec![0x00u8; n];
        for id in [32512u32, 32513, 32649] {
            unsafe {
                let cur = CreateCursor(win::hinst(), 0, 0, 32, 32, y_.as_ptr() as _, o_.as_ptr() as _);
                if !cur.is_null() {
                    if SetSystemCursor(cur, id) != 0 {
                        self.cursor_escondido = true;
                    } else {
                        DestroyCursor(cur);
                    }
                }
            }
        }
    }

    pub fn devolver_cursor(&mut self) {
        if self.cursor_escondido {
            devolver_cursor_sistema();
            self.cursor_escondido = false;
        }
    }

    // ---------------------------------------------------------- atajos
    pub fn registrar_atajos(&mut self) {
        if self.prueba {
            return;
        }
        self.quitar_atajos();
        let mut fallidos = Vec::new();
        for (i, (accion, _)) in ACCIONES.iter().enumerate() {
            let combo = self.aj.atajo(accion).to_string();
            let Some((mods, vk)) = leer_atajo(&combo) else { continue };
            let id = (i + 1) as i32;
            if unsafe { RegisterHotKey(self.principal, id, mods | MOD_NOREPEAT, vk) } != 0 {
                self.atajos_ids.push((id, accion));
            } else {
                fallidos.push(combo);
            }
        }
        fallidos.sort();
        if !fallidos.is_empty() && self.avisar_fallidos {
            let t = format!("{} la usa otro programa. Cámbialo en Configuración.", fallidos.join(", "));
            self.avisar("Algunos atajos no funcionan", &t, 8.0);
        }
        self.avisar_fallidos = false;
        self.atajos_fallidos = fallidos;
        self.config_avisos_cambio();
    }

    pub fn quitar_atajos(&mut self) {
        for (id, _) in self.atajos_ids.drain(..) {
            unsafe {
                UnregisterHotKey(self.principal, id);
            }
        }
    }

    // ---------------------------------------------------------- salir
    /// Deja todo como estaba y pide terminar el bucle de mensajes. La app se
    /// suelta después, en correr(), con todo todavía en pie: cortar aquí el
    /// proceso hacía que Windows destruyera las piezas de la app en desorden
    /// (y salía un aviso de error al cerrar).
    pub fn salir(&mut self) {
        self.devolver_cursor();
        self.aj.guardar();
        laser::apagar_gancho();
        unsafe {
            PostQuitMessage(0);
        }
    }

    /// Pide devolver memoria a Windows dentro de un rato (cuando lo que se
    /// cerró ya terminó de irse). Si se pide otra vez antes, se corre la
    /// espera.
    pub fn soltar_luego(&self, ms: u32) {
        unsafe {
            SetTimer(self.principal, T_SOLTAR, ms, None);
        }
    }

    pub fn llamado(&mut self) {
        if !self.barra.visible() {
            self.mostrar_barra();
        }
        self.manejar("config");
    }
}

/// Arranca la app y atiende mensajes hasta que se cierre.
pub fn correr(prueba: bool, con_gancho: bool) {
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
    d::fijar_escala(dpi as f32 / 96.0);

    win::registrar_clase(CLASE_PRINCIPAL, Some(proc_principal), null_mut());
    win::registrar_clase(CLASE_BARRA, Some(proc_barra), win::cursor_flecha());
    win::registrar_clase(CLASE_MENU, Some(proc_menu), win::cursor_flecha());
    win::registrar_clase(CLASE_CAPA, Some(proc_capa), win::cursor_flecha());
    anotacion::registrar();
    lupa::registrar();
    config::registrar();

    // Ventana escondida que recibe los atajos, los temporizadores y los
    // avisos de Windows (cerrar sesión, cambio de tema).
    let c = win::w(CLASE_PRINCIPAL);
    let principal = unsafe {
        CreateWindowExW(WS_EX_TOOLWINDOW, c.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), win::hinst(), null())
    };
    laser::PRINCIPAL.store(principal as isize, Ordering::Relaxed);

    let aj = Ajustes::cargar();
    let app = App {
        prueba,
        con_gancho,
        esc_pedido: false,
        principal,
        color: aj.colores[0].clone(),
        grosor: aj.grosor.clamp(1, 20),
        aj,
        barra: Barra::nueva(),
        laser: None,
        estela: None,
        dibujo: None,
        lupa: None,
        config: None,
        avisos: Vec::new(),
        aviso_sig: 0,
        atajos_ids: Vec::new(),
        atajos_fallidos: Vec::new(),
        avisar_fallidos: true,
        cursor_escondido: false,
        despues: Vec::new(),
    };
    APP.with(|a| *a.borrow_mut() = Some(app));

    con_app(|a| {
        if a.aj.mostrar_barra_al_abrir {
            a.mostrar_barra();
        }
        a.registrar_atajos();
        if !a.prueba {
            unsafe {
                SetTimer(a.principal, T_INICIO, 400, None);
            }
        }
        // Lo que solo hizo falta para arrancar no tiene por qué quedarse.
        a.soltar_luego(3000);
    });
    correr_despues();

    let evento = if prueba {
        null_mut()
    } else {
        let n = win::w(NOMBRE_EVENTO);
        unsafe { CreateEventW(null(), 0, 0, n.as_ptr()) }
    };
    bucle(evento);

    // Se suelta la app aquí, en orden: sus ventanas se cierran y lo que
    // llegue a sus procedimientos ya no la encuentra.
    let app = APP.with(|a| a.borrow_mut().take());
    drop(app);
    unsafe {
        if !evento.is_null() {
            CloseHandle(evento);
        }
        DestroyWindow(principal);
    }
}

fn bucle(evento: HANDLE) {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    let n = if evento.is_null() { 0 } else { 1 };
    loop {
        let r = unsafe { MsgWaitForMultipleObjectsEx(n, &evento, INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if n == 1 && r == WAIT_OBJECT_0 {
            // Otra copia se quiso abrir (por ejemplo, con el icono): esta se
            // muestra y abre Configuración.
            con_app(|a| a.llamado());
            correr_despues();
            continue;
        }
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
