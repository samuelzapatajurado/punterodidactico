//! PunteroDidactico 4.1: láser, dibujo sobre la pantalla y lupa para clase.
//!
//! Uso:
//!   PunteroDidactico.exe            abre la app (una sola copia)
//!   PunteroDidactico.exe --prueba   sin atajos, sin gancho del mouse y sin
//!                                   esconder el cursor (para las pruebas);
//!                                   con --con-gancho, sí pone el del dibujo
//!   PunteroDidactico.exe --fotos C  dibuja cada pieza a PNG en la carpeta C,
//!                                   sin abrir ventanas, y deja resultado.txt

#![windows_subsystem = "windows"]

mod ajustes;
mod anotacion;
mod app;
mod barra;
mod capa;
mod config;
mod dibujo;
mod fotos;
mod laser;
mod letras;
mod lupa;
mod paso;
mod ui;
mod win;

use std::ptr::null;

use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_SETCURSORS};

const NOMBRE_MUTEX: &str = "Local\\PunteroDidactico_una_copia";

/// Si algo falla de verdad: queda escrito en errores.log, el cursor vuelve a
/// la normalidad y se avisa con una ventanita.
fn gancho_de_errores() {
    std::panic::set_hook(Box::new(|info| {
        unsafe {
            SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
        }
        let donde = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let que = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "error sin texto".into());
        let texto = format!(
            "=== {} (versión {}) ===\n{que}\nen {donde}\n\n",
            anotacion::ahora_para_nombre(),
            ajustes::VERSION
        );
        let carpeta = ajustes::carpeta();
        let _ = std::fs::create_dir_all(&carpeta);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(carpeta.join("errores.log")) {
            let _ = f.write_all(texto.as_bytes());
        }
        win::mensaje(
            &format!(
                "PunteroDidactico tuvo un problema y se va a cerrar.\n\n{que}\n\nQuedó anotado en {}",
                carpeta.join("errores.log").display()
            ),
            true,
        );
    }));
}

/// ¿Ya hay una copia abierta? Si la hay, se le avisa (para que muestre la
/// barra y abra Configuración) y esta termina. Usa los mismos nombres que la
/// versión anterior, así nunca quedan las dos abiertas a la vez.
fn ya_hay_otra() -> bool {
    let m = win::w(NOMBRE_MUTEX);
    unsafe {
        let h = CreateMutexW(null(), 0, m.as_ptr());
        if h.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            // El mutex queda abierto mientras viva esta copia.
            return false;
        }
        let e = win::w(app::NOMBRE_EVENTO);
        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, e.as_ptr());
        if !ev.is_null() {
            SetEvent(ev);
        }
        true
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if let Some(i) = args.iter().position(|a| a == "--fotos") {
        let carpeta = args.get(i + 1).cloned().unwrap_or_else(|| ".".into());
        std::process::exit(fotos::correr(std::path::Path::new(&carpeta)));
    }
    let prueba = args.iter().any(|a| a == "--prueba");
    unsafe {
        let id = win::w(ajustes::ID_APP);
        SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    gancho_de_errores();
    if !prueba && ya_hay_otra() {
        return;
    }
    app::correr(prueba, !prueba || args.iter().any(|a| a == "--con-gancho"));
}
