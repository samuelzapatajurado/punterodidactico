//! Los ajustes de PunteroDidactico: qué hay por defecto, dónde se guardan y
//! cómo se leen los atajos de teclado.
//!
//! Se guardan en %APPDATA%\PunteroDidactico\ajustes.json, el mismo archivo
//! que usaba la versión en Python (3.0): se leen con las mismas reglas, así
//! que nadie pierde los suyos. Si el archivo no existe o está dañado, se usan
//! los de fábrica.
//!
//! Abrir con Windows no se guarda aquí: es un acceso directo en la carpeta de
//! inicio de Windows, y lo que manda es si ese acceso existe o no.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

pub const VERSION: &str = "4.1";
/// El mismo que crear_acceso.ps1 le pone al acceso directo.
pub const ID_APP: &str = "SamuelZapataJurado.PunteroDidactico5";

/// Las acciones que tienen atajo, en el orden en que salen en Configuración.
pub const ACCIONES: [(&str, &str); 10] = [
    ("barra", "Mostrar o esconder la barra"),
    ("laser", "Puntero láser"),
    ("pen", "Marcador"),
    ("highlight", "Resaltador"),
    ("rect", "Rectángulo"),
    ("arrow", "Flecha"),
    ("eraser", "Borrador"),
    ("zoom", "Lupa"),
    ("config", "Abrir la configuración"),
    ("quit", "Cerrar el programa"),
];

pub const ATAJOS_DE_FABRICA: [(&str, &str); 10] = [
    ("barra", "Ctrl+Alt+M"),
    ("laser", "Ctrl+Alt+L"),
    ("pen", "Ctrl+Alt+P"),
    ("highlight", "Ctrl+Alt+H"),
    ("rect", "Ctrl+Alt+R"),
    ("arrow", "Ctrl+Alt+F"),
    ("eraser", "Ctrl+Alt+B"),
    ("zoom", "Ctrl+Alt+Z"),
    ("config", "Ctrl+Alt+O"),
    ("quit", "Ctrl+Alt+Q"),
];

pub const COLORES_LASER: [(&str, &str); 4] =
    [("Rojo", "#FF3B30"), ("Verde", "#22C55E"), ("Azul", "#2F6BE0"), ("Morado", "#A855F7")];

#[derive(Clone, Debug, PartialEq)]
pub struct Ajustes {
    pub mostrar_barra_al_abrir: bool,
    pub barra_lado: String,        // derecha | izquierda | arriba
    pub barra_tam: String,         // pequeno | normal | grande
    pub barra_transparente: bool,  // se aclara cuando el mouse no está encima
    pub barra_pos: Option<(i32, i32)>,
    pub tema: String,              // windows | claro | oscuro (Configuración)
    pub carpeta_fotos: String,
    pub atajos: Vec<(String, String)>, // en el orden de ACCIONES
    pub laser_color: String,
    pub laser_tam: i32,            // diámetro del punto, en pixeles de diseño
    pub estela: bool,
    pub estela_ms: i32,
    pub colores: Vec<String>,      // seis
    pub color_resaltador: String,
    pub grosor: i32,
    pub dibujo_en_vivo: bool,      // dibujar sin congelar la pantalla
    pub zoom_inicial: i32,
}

pub fn carpeta() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("PunteroDidactico")
}

pub fn archivo() -> PathBuf {
    carpeta().join("ajustes.json")
}

/// La carpeta Imágenes de verdad, aunque OneDrive la haya movido.
pub fn carpeta_imagenes() -> PathBuf {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            CoTaskMemFree(p as *const _);
            if !s.is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Pictures")
}

impl Ajustes {
    pub fn de_fabrica() -> Ajustes {
        Ajustes {
            mostrar_barra_al_abrir: true,
            barra_lado: "derecha".into(),
            barra_tam: "normal".into(),
            barra_transparente: true,
            barra_pos: None,
            tema: "windows".into(),
            carpeta_fotos: carpeta_imagenes().join("PunteroDidactico").to_string_lossy().into_owned(),
            atajos: ATAJOS_DE_FABRICA.iter().map(|(a, c)| (a.to_string(), c.to_string())).collect(),
            laser_color: "#FF3B30".into(),
            laser_tam: 30,
            estela: true,
            estela_ms: 800,
            colores: ["#FF3B30", "#FFCC00", "#34C759", "#1E6CFF", "#111111", "#FFFFFF"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            color_resaltador: "#FFE24A".into(),
            grosor: 4,
            dibujo_en_vivo: false,
            zoom_inicial: 2,
        }
    }

    pub fn atajo(&self, accion: &str) -> &str {
        self.atajos.iter().find(|(a, _)| a == accion).map(|(_, c)| c.as_str()).unwrap_or("")
    }

    pub fn poner_atajo(&mut self, accion: &str, combo: &str) {
        if let Some(p) = self.atajos.iter_mut().find(|(a, _)| a == accion) {
            p.1 = combo.to_string();
        }
    }

    pub fn lado(&self) -> &str {
        match self.barra_lado.as_str() {
            "izquierda" => "izquierda",
            "arriba" => "arriba",
            _ => "derecha",
        }
    }

    /// Lee ajustes.json con las mismas reglas que puntero_ajustes.cargar().
    pub fn desde_texto(texto: &str) -> Ajustes {
        let mut d = Ajustes::de_fabrica();
        let v: Value = match serde_json::from_str(texto) {
            Ok(v) => v,
            Err(_) => return d,
        };
        let Some(m) = v.as_object() else { return d };
        for (k, v) in m {
            match k.as_str() {
                "atajos" => {
                    if let Some(o) = v.as_object() {
                        for (accion, combo) in o {
                            if let Some(c) = combo.as_str() {
                                if d.atajos.iter().any(|(a, _)| a == accion) && (c.is_empty() || leer_atajo(c).is_some()) {
                                    d.poner_atajo(accion, c);
                                }
                            }
                        }
                    }
                }
                "colores" => {
                    if let Some(l) = v.as_array() {
                        if l.len() == 6 && l.iter().all(|c| c.as_str().map(es_color).unwrap_or(false)) {
                            d.colores = l.iter().map(|c| c.as_str().unwrap().to_string()).collect();
                        }
                    }
                }
                "barra_pos" => {
                    if let Some(l) = v.as_array() {
                        if l.len() == 2 && l.iter().all(|n| n.is_number()) {
                            d.barra_pos = Some((entero(&l[0]), entero(&l[1])));
                        }
                    }
                }
                "mostrar_barra_al_abrir" => d.mostrar_barra_al_abrir = verdad(v),
                "barra_transparente" => d.barra_transparente = verdad(v),
                "estela" => d.estela = verdad(v),
                "dibujo_en_vivo" => d.dibujo_en_vivo = verdad(v),
                "laser_tam" | "estela_ms" | "grosor" | "zoom_inicial" => {
                    if v.is_number() || v.is_boolean() {
                        let n = if let Some(b) = v.as_bool() { b as i32 } else { entero(v) };
                        match k.as_str() {
                            "laser_tam" => d.laser_tam = n,
                            "estela_ms" => d.estela_ms = n,
                            "grosor" => d.grosor = n,
                            _ => d.zoom_inicial = n,
                        }
                    }
                }
                "laser_color" | "color_resaltador" => {
                    if let Some(s) = v.as_str() {
                        if es_color(s) {
                            if k == "laser_color" {
                                d.laser_color = s.into();
                            } else {
                                d.color_resaltador = s.into();
                            }
                        }
                    }
                }
                "barra_lado" | "barra_tam" | "tema" | "carpeta_fotos" => {
                    if let Some(s) = v.as_str() {
                        match k.as_str() {
                            "barra_lado" => d.barra_lado = s.into(),
                            "barra_tam" => d.barra_tam = s.into(),
                            "tema" => d.tema = s.into(),
                            _ => d.carpeta_fotos = s.into(),
                        }
                    }
                }
                _ => {}
            }
        }
        d
    }

    pub fn cargar() -> Ajustes {
        match std::fs::read_to_string(archivo()) {
            Ok(t) => Ajustes::desde_texto(&t),
            Err(_) => Ajustes::de_fabrica(),
        }
    }

    pub fn a_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("mostrar_barra_al_abrir".into(), json!(self.mostrar_barra_al_abrir));
        m.insert("barra_lado".into(), json!(self.barra_lado));
        m.insert("barra_tam".into(), json!(self.barra_tam));
        m.insert("barra_transparente".into(), json!(self.barra_transparente));
        m.insert(
            "barra_pos".into(),
            match self.barra_pos {
                Some((x, y)) => json!([x, y]),
                None => Value::Null,
            },
        );
        m.insert("tema".into(), json!(self.tema));
        m.insert("carpeta_fotos".into(), json!(self.carpeta_fotos));
        let mut a = Map::new();
        for (accion, combo) in &self.atajos {
            a.insert(accion.clone(), json!(combo));
        }
        m.insert("atajos".into(), Value::Object(a));
        m.insert("laser_color".into(), json!(self.laser_color));
        m.insert("laser_tam".into(), json!(self.laser_tam));
        m.insert("estela".into(), json!(self.estela));
        m.insert("estela_ms".into(), json!(self.estela_ms));
        m.insert("colores".into(), json!(self.colores));
        m.insert("color_resaltador".into(), json!(self.color_resaltador));
        m.insert("grosor".into(), json!(self.grosor));
        m.insert("dibujo_en_vivo".into(), json!(self.dibujo_en_vivo));
        m.insert("zoom_inicial".into(), json!(self.zoom_inicial));
        Value::Object(m)
    }

    /// Guarda sin dejar el archivo a medias: primero a .tmp y luego se cambia.
    pub fn guardar(&self) {
        let _ = guardar_en(&carpeta(), &self.a_json());
    }
}

fn guardar_en(dir: &Path, v: &Value) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("ajustes.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default())?;
    std::fs::rename(&tmp, dir.join("ajustes.json"))
}

/// Como bool() de Python: falso si es false, 0, "", [], {} o null.
fn verdad(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Como int() de Python sobre un número: corta los decimales.
fn entero(v: &Value) -> i32 {
    if let Some(i) = v.as_i64() {
        i.clamp(i32::MIN as i64, i32::MAX as i64) as i32
    } else {
        v.as_f64().map(|f| f.trunc().clamp(i32::MIN as f64, i32::MAX as f64) as i32).unwrap_or(0)
    }
}

pub fn es_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

// ----------------------------------------------------------------------
//  Atajos: "Ctrl+Alt+L" <-> (modificadores de Windows, tecla virtual)
// ----------------------------------------------------------------------
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
const MODS: [(&str, u32); 4] = [("Ctrl", MOD_CONTROL), ("Alt", MOD_ALT), ("Shift", MOD_SHIFT), ("Win", MOD_WIN)];

/// Nombre de una tecla virtual de las que se aceptan, o None.
pub fn nombre_tecla(vk: u32) -> Option<String> {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return Some(((vk as u8) as char).to_string());
    }
    if (0x70..=0x7B).contains(&vk) {
        return Some(format!("F{}", vk - 0x6F));
    }
    None
}

/// "Ctrl+Alt+L" -> (MOD_CONTROL | MOD_ALT, 0x4C). None si no sirve.
pub fn leer_atajo(texto: &str) -> Option<(u32, u32)> {
    let partes: Vec<&str> = texto.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
    if partes.len() < 2 {
        return None;
    }
    let mut mods = 0;
    for p in &partes[..partes.len() - 1] {
        let bit = MODS.iter().find(|(n, _)| n.eq_ignore_ascii_case(p))?.1;
        mods |= bit;
    }
    if mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return None;
    }
    let tecla = partes[partes.len() - 1].to_uppercase();
    let cs: Vec<char> = tecla.chars().collect();
    let vk = if cs.len() == 1 && (cs[0].is_ascii_alphabetic() || cs[0].is_ascii_digit()) {
        cs[0] as u32
    } else if cs.len() >= 2 && cs[0] == 'F' && cs[1..].iter().all(|c| c.is_ascii_digit()) {
        let n: u32 = tecla[1..].parse().ok()?;
        if !(1..=12).contains(&n) {
            return None;
        }
        0x6F + n
    } else {
        return None;
    };
    Some((mods, vk))
}

pub fn escribir_atajo(mods: u32, vk: u32) -> Option<String> {
    let tecla = nombre_tecla(vk)?;
    let mut partes: Vec<String> = MODS.iter().filter(|(_, b)| mods & b != 0).map(|(n, _)| n.to_string()).collect();
    partes.push(tecla);
    Some(partes.join("+"))
}

/// Para dibujar las teclas una por una: "Ctrl+Alt+L" -> ["Ctrl", "Alt", "L"].
pub fn partes_atajo(texto: &str) -> Vec<String> {
    texto.split('+').filter(|p| !p.is_empty()).map(|s| s.to_string()).collect()
}

// ----------------------------------------------------------------------
//  Accesos directos (escritorio, menú Inicio y abrir con Windows)
// ----------------------------------------------------------------------
fn carpeta_inicio() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup")
}

fn accesos_inicio() -> [PathBuf; 2] {
    // El segundo es un nombre que tuvo antes y que también lo abría.
    [carpeta_inicio().join("PunteroDidactico.lnk"), carpeta_inicio().join("Iniciar PunteroDidactico.lnk")]
}

pub fn abre_con_windows() -> bool {
    accesos_inicio().iter().any(|p| p.exists())
}

/// Crea un acceso directo (.lnk) nativo en Windows apuntando a `exe`, con el
/// mismo AppUserModelID que la app y el icono incrustado del propio .exe.
pub fn crear_acceso_lnk(destino_lnk: &Path, exe: &Path) -> bool {
    use windows::core::{Interface, GUID, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if let Some(padre) = destino_lnk.parent() {
        let _ = std::fs::create_dir_all(padre);
    }

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }
        let _guard = ComGuard(hr.is_ok());

        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else {
            return false;
        };
        let exe_h = HSTRING::from(exe.as_os_str());
        let dir_h = HSTRING::from(exe.parent().map(|p| p.as_os_str()).unwrap_or_default());
        let desc_h = HSTRING::from("PunteroDidactico: puntero láser, marcador y lupa para dar clase");

        if link.SetPath(&exe_h).is_err()
            || link.SetWorkingDirectory(&dir_h).is_err()
            || link.SetIconLocation(&exe_h, 0).is_err()
            || link.SetDescription(&desc_h).is_err()
            || link.SetShowCmd(SW_SHOWNORMAL).is_err()
        {
            return false;
        }

        if let Ok(store) = link.cast::<IPropertyStore>() {
            // System.AppUserModel.ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, pid 5
            let clave = PROPERTYKEY {
                fmtid: GUID::from_u128(0x9F4C_2855_9F79_4B39_A8D0_E1D4_2DE1_D5F3),
                pid: 5,
            };
            let valor = windows::core::PROPVARIANT::from(ID_APP);
            let _ = store.SetValue(&clave, &valor);
            let _ = store.Commit();
        }

        let Ok(archivo) = link.cast::<IPersistFile>() else {
            return false;
        };
        let lnk_h = HSTRING::from(destino_lnk.as_os_str());
        archivo.Save(PCWSTR(lnk_h.as_ptr()), true).is_ok()
    }
}

/// Crea o quita el acceso de la carpeta de inicio. Devuelve true si quedó
/// como se pidió.
pub fn poner_abrir_con_windows(si: bool) -> bool {
    if si {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let lnk = carpeta_inicio().join("PunteroDidactico.lnk");
        if !crear_acceso_lnk(&lnk, &exe) {
            return false;
        }
    } else {
        for p in accesos_inicio() {
            match std::fs::remove_file(&p) {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return false,
            }
        }
    }
    abre_con_windows() == si
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reglas_de_atajos() {
        assert_eq!(leer_atajo("Ctrl+Alt+L"), Some((MOD_CONTROL | MOD_ALT, 0x4C)));
        assert_eq!(leer_atajo("ctrl+shift+f5"), Some((MOD_CONTROL | MOD_SHIFT, 0x74)));
        assert_eq!(leer_atajo("Shift+L"), None, "Shift solo no sirve");
        assert_eq!(leer_atajo("L"), None, "una letra sola no sirve");
        assert_eq!(leer_atajo("Ctrl+Alt+Ñ"), None, "la Ñ no es tecla aceptada");
        assert_eq!(leer_atajo("Ctrl+Alt+F13"), None);
        assert_eq!(leer_atajo("Ctrl+Alt+F12"), Some((MOD_CONTROL | MOD_ALT, 0x7B)));
        assert_eq!(leer_atajo("Win+5"), Some((MOD_WIN, 0x35)));
        assert_eq!(leer_atajo("Ctrl+Hyper+L"), None);
        assert_eq!(escribir_atajo(MOD_CONTROL | MOD_ALT, 0x5A).as_deref(), Some("Ctrl+Alt+Z"));
        assert_eq!(escribir_atajo(MOD_CONTROL | MOD_SHIFT, 0x74).as_deref(), Some("Ctrl+Shift+F5"));
        assert_eq!(escribir_atajo(MOD_CONTROL, 0x20), None);
        assert_eq!(partes_atajo("Ctrl+Alt+L"), vec!["Ctrl", "Alt", "L"]);
    }

    #[test]
    fn ajustes_danados_o_raros() {
        let f = Ajustes::de_fabrica();
        assert_eq!(Ajustes::desde_texto("esto no es json"), f);
        assert_eq!(Ajustes::desde_texto("[1, 2]"), f);
        let a = Ajustes::desde_texto(
            r##"{"grosor": 7.9, "estela": 0, "laser_color": "rojo", "colores": ["#000000"],
                 "barra_pos": [10, 20.5], "atajos": {"laser": "Shift+L", "pen": "Ctrl+Alt+K", "zoom": ""},
                 "inventado": 3, "color_resaltador": "#00FF00", "tema": "oscuro"}"##,
        );
        assert_eq!(a.grosor, 7);
        assert!(!a.dibujo_en_vivo, "un archivo de antes, sin ese ajuste: pantalla quieta");
        assert!(!a.estela);
        assert_eq!(a.laser_color, "#FF3B30");
        assert_eq!(a.colores, f.colores);
        assert_eq!(a.barra_pos, Some((10, 20)));
        assert_eq!(a.atajo("laser"), "Ctrl+Alt+L");
        assert_eq!(a.atajo("pen"), "Ctrl+Alt+K");
        assert_eq!(a.atajo("zoom"), "");
        assert_eq!(a.color_resaltador, "#00FF00");
        assert_eq!(a.tema, "oscuro");
    }

    #[test]
    fn ida_y_vuelta() {
        let mut a = Ajustes::de_fabrica();
        a.barra_pos = Some((-12, 300));
        a.grosor = 9;
        a.dibujo_en_vivo = true;
        a.poner_atajo("quit", "");
        let t = serde_json::to_string_pretty(&a.a_json()).unwrap();
        assert_eq!(Ajustes::desde_texto(&t), a);
    }

    #[test]
    fn lee_los_ajustes_reales_si_hay() {
        // Copia de solo lectura del archivo de Samuel: que no se pierda nada.
        if let Ok(t) = std::fs::read_to_string(archivo()) {
            let a = Ajustes::desde_texto(&t);
            let v: Value = serde_json::from_str(&t).unwrap();
            let o = v.as_object().unwrap();
            if let Some(g) = o.get("grosor").and_then(|g| g.as_i64()) {
                assert_eq!(a.grosor as i64, g);
            }
            if let Some(at) = o.get("atajos").and_then(|x| x.as_object()) {
                for (k, c) in at {
                    assert_eq!(a.atajo(k), c.as_str().unwrap(), "atajo {k}");
                }
            }
        }
    }

    #[test]
    fn crea_acceso_directo_nativo() {
        let dir = std::env::temp_dir().join(format!("puntero_lnk_test_{}", std::process::id()));
        let lnk = dir.join("PunteroDidactico.lnk");
        let exe = std::env::current_exe().unwrap();
        let ok = crear_acceso_lnk(&lnk, &exe);
        assert!(ok, "debe crear el .lnk sin PowerShell ni scripts externos");
        let meta = std::fs::metadata(&lnk).expect("el .lnk debe existir");
        assert!(meta.len() > 100, "el .lnk no debe estar vacío");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
