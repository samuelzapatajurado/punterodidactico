//! La ventana de Configuración.
//!
//! Sigue el diseño del lienzo "PunteroDidactico: rediseño" y las piezas de
//! ui.rs (las mismas de las otras apps de Samuel). Es una ventana normal de
//! Windows dibujada entera por la app: cada vez que algo cambia se vuelve a
//! dibujar la imagen completa y se pone en la ventana.
//!
//! Cada cambio se guarda y se aplica al momento; no hay botón de guardar. Al
//! cerrarla se suelta todo lo que usaba (su imagen y las letras guardadas).

use std::ptr::{null, null_mut};

use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::ajustes::{self, Ajustes, ACCIONES, ATAJOS_DE_FABRICA, COLORES_LASER, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use crate::app::{con_app, correr_despues, App, Despues};
use crate::dibujo as d;
use crate::laser::{poner_zona, ZONA_CONFIG};
use crate::letras::{self, H};
use crate::ui::{self, e, etiqueta, fuente, lpx, medir, mono, renglon, Caja, Estilo, Pintor};
use crate::win::{self, Dib};

pub const CLASE: &str = "PunteroDidacticoConfig";
const WM_APP_INICIO: u32 = WM_APP + 10;
const WM_APP_PRUEBA_TECLA: u32 = WM_APP + 11;
const PIE: &str = "Los cambios se guardan y se aplican al momento.";

const SECCIONES: [(&str, &str); 4] =
    [("General", "config"), ("Atajos de teclado", "teclado"), ("Láser, dibujo y zoom", "pen"), ("Guía rápida", "guia")];
const LADOS: [(&str, &str); 3] = [("derecha", "A la derecha"), ("izquierda", "A la izquierda"), ("arriba", "Arriba, acostada")];
const TAMANOS: [(&str, &str); 3] = [("pequeno", "Pequeño"), ("normal", "Normal"), ("grande", "Grande")];
const TEMAS: [(&str, &str); 3] = [("windows", "Como Windows"), ("claro", "Claro"), ("oscuro", "Oscuro")];
/// Teclas que solas no son un atajo (Ctrl, Alt, Shift, Win, Bloq Mayús...).
const MODIFICADORES: [u32; 13] = [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x14, 0x90];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desl {
    LaserTam,
    EstelaMs,
    Grosor,
}

impl Desl {
    fn rango(self) -> (i32, i32, i32) {
        match self {
            Desl::LaserTam => (14, 80, 1),
            Desl::EstelaMs => (300, 3000, 100),
            Desl::Grosor => (1, 20, 1),
        }
    }
}

/// Lo que hay en cada lugar de la ventana que responde a un clic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zona {
    Nav(usize),
    Listo,
    Inicio,
    MostrarBarra,
    Lado(usize),
    Tam(usize),
    Transp(usize),
    Tema(usize),
    Zoom(usize),
    CambiarCarpeta,
    AbrirCarpeta,
    Capturar(usize),
    Fabrica,
    LaserColor(usize),
    OtroLaser,
    Estela,
    Desliz(Desl),
    ColorDibujo(usize),
    Resaltador,
    ResaltadorBoton,
    EnVivo(usize),
}

impl Zona {
    /// Los botones responden al soltar el clic (si sigue encima), como antes.
    fn es_boton(self) -> bool {
        matches!(
            self,
            Zona::Listo
                | Zona::CambiarCarpeta
                | Zona::AbrirCarpeta
                | Zona::Capturar(_)
                | Zona::Fabrica
                | Zona::OtroLaser
                | Zona::ResaltadorBoton
        )
    }

    /// Cambian de color con el mouse encima.
    fn se_ilumina(self) -> bool {
        self.es_boton() || matches!(self, Zona::Nav(_))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tono {
    Gris,
    Ambar,
    Rojo,
}

/// Lo que se pide a una ventanita de Windows (que espera al usuario).
pub enum Pedido {
    Carpeta,
    ColorLaser,
    ColorDibujo(usize),
    Resaltador,
}

pub struct Config {
    pub hwnd: HWND,
    pub seccion: usize,
    pub capturando: Option<usize>,
    pie: String,
    tono: Tono,
    pub raton: Option<(i32, i32)>,
    encima: Option<Zona>,
    pulsado: Option<Zona>,
    arrastre: Option<Desl>,
    zonas: Vec<(Caja, Zona)>,
    rieles: Vec<(Desl, i32, i32)>,
    dib: Option<Dib>,
    inicio: bool,
    cambiando_inicio: bool,
    iconos: [HICON; 2],
    siguiendo: bool,
}

/// Lo que hace falta para dibujar: la imagen y dónde anotar las zonas.
struct Lienzo<'a> {
    pt: Pintor<'a>,
    zonas: &'a mut Vec<(Caja, Zona)>,
    rieles: &'a mut Vec<(Desl, i32, i32)>,
    raton: Option<(i32, i32)>,
}

fn dentro(c: Caja, x: i32, y: i32) -> bool {
    c.0 <= x && x < c.2 && c.1 <= y && y < c.3
}

impl Lienzo<'_> {
    fn zona(&mut self, c: Caja, z: Zona) {
        self.zonas.push((c, z));
    }

    fn encima(&self, c: Caja) -> bool {
        self.raton.map(|(x, y)| dentro(c, x, y)).unwrap_or(false)
    }

    fn tarjeta(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (g, p) = (lpx(), self.pt.p);
        self.pt.rect(x, y, w, h, p.linea);
        self.pt.rect(x + g, y + g, w - g * 2, h - g * 2, p.sup);
    }

    fn titulo_tarjeta(&mut self, x: i32, y: i32, titulo: &str) {
        let p = self.pt.p;
        self.pt.texto(x + lpx() + e(20.0) + 3, y + lpx() + e(14.0) + 3, titulo, fuente(16.0, true), p.tinta, H::Izq);
    }

    #[allow(clippy::too_many_arguments)]
    fn boton(&mut self, x: i32, y: i32, texto: &str, estilo: Estilo, alto: f32, tam: f32, margen: Option<f32>, z: Zona) -> i32 {
        let w = Pintor::ancho_boton(texto, estilo, alto, tam, margen);
        let c = (x, y, x + w, y + e(alto));
        let enc = self.encima(c);
        self.pt.boton(x, y, texto, estilo, alto, tam, margen, enc);
        self.zona(c, z);
        w
    }

    /// Un segmentado con una zona para cada opción.
    fn segmentado(&mut self, x: i32, y: i32, opciones: &[&str], elegida: usize, z: impl Fn(usize) -> Zona) -> i32 {
        let (w, partes) = self.pt.segmentado(x, y, opciones, elegida);
        for (i, (a, b)) in partes.into_iter().enumerate() {
            self.zona((a, y, b, y + e(32.0)), z(i));
        }
        w
    }

    /// Título y valor arriba, deslizador abajo. Devuelve dónde termina.
    #[allow(clippy::too_many_arguments)]
    fn deslizador(&mut self, x: i32, y: i32, w: i32, arriba: f32, titulo: &str, valor: i32, texto: &str, cual: Desl) -> i32 {
        let p = self.pt.p;
        let f14 = fuente(14.0, false);
        let mut y = y + e(arriba);
        self.pt.texto(x + 3, y + 3, titulo, f14, p.tinta2, H::Izq);
        self.pt.texto(x + w - 3, y + 3, texto, f14, p.gris, H::Der);
        y += etiqueta(f14);
        let (min, max, _) = cual.rango();
        let ancho = e(300.0).min(w);
        let (x0, x1) = self.pt.deslizador(x, y, ancho, (valor - min) as f32 / (max - min).max(1) as f32);
        self.zona((x, y, x + ancho, y + e(24.0)), Zona::Desliz(cual));
        self.rieles.push((cual, x0, x1));
        y + e(24.0)
    }
}

fn alto_titulo() -> i32 {
    e(14.0) + etiqueta(fuente(16.0, true)) + e(4.0)
}

fn posicion(lista: &[(&str, &str)], valor: &str, si_no: usize) -> usize {
    lista.iter().position(|(k, _)| *k == valor).unwrap_or(si_no)
}

/// La ruta de la carpeta sin "C:\Users\nombre\" y cortada por el medio si
/// no cabe.
fn ruta_corta(ruta: &str, ancho: i32) -> String {
    let casa = std::env::var("USERPROFILE").unwrap_or_default();
    let mut texto = ruta.to_string();
    if !casa.is_empty() {
        let casa = casa.trim_end_matches('\\').to_string() + "\\";
        if texto.to_lowercase().starts_with(&casa.to_lowercase()) {
            texto = texto[casa.len()..].to_string();
        }
    }
    let f = fuente(14.0, false);
    letras::recortar_medio(&texto, f.0, f.1, ancho as f32, 14)
}

fn texto_estela(ms: i32) -> String {
    format!("{:.1} s", ms as f32 / 1000.0).replace('.', ",")
}

impl Config {
    /// Sin ventana: para el modo --fotos.
    pub fn sin_ventana(seccion: usize) -> Config {
        Config {
            hwnd: null_mut(),
            seccion,
            capturando: None,
            pie: PIE.into(),
            tono: Tono::Gris,
            raton: None,
            encima: None,
            pulsado: None,
            arrastre: None,
            zonas: Vec::new(),
            rieles: Vec::new(),
            dib: None,
            inicio: ajustes::abre_con_windows(),
            cambiando_inicio: false,
            iconos: [null_mut(); 2],
            siguiendo: false,
        }
    }

    fn abrir(aj: &Ajustes) -> Config {
        let mut c = Config::sin_ventana(0);
        let (sw, sh) = win::pantalla();
        let (w, h) = (e(900.0).min(sw - e(40.0)), e(680.0).min(sh - e(80.0)));
        let (ow, oh) = tam_ventana(w, h);
        let x = (sw - ow) / 2;
        let y = ((sh - oh) / 2 - e(20.0)).max(0);
        let clase = win::w(CLASE);
        let titulo = win::w("PunteroDidactico · Configuración");
        unsafe {
            c.hwnd = CreateWindowExW(
                0,
                clase.as_ptr(),
                titulo.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                ow,
                oh,
                null_mut(),
                null_mut(),
                win::hinst(),
                null(),
            );
            c.iconos = poner_iconos(c.hwnd);
            ui::barra_de_titulo(c.hwnd, ui::paleta(&aj.tema).oscuro);
            ShowWindow(c.hwnd, SW_SHOW);
        }
        win::al_frente(c.hwnd);
        c.anotar_zona();
        c
    }

    pub fn al_frente(&self) {
        unsafe {
            if IsIconic(self.hwnd) != 0 {
                ShowWindow(self.hwnd, SW_RESTORE);
            }
        }
        win::al_frente(self.hwnd);
    }

    /// Para que los clics del láser sobre esta ventana sigan siendo clics.
    fn anotar_zona(&self) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            if IsIconic(self.hwnd) != 0 || IsWindowVisible(self.hwnd) == 0 {
                poner_zona(ZONA_CONFIG, None);
                return;
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(self.hwnd, &mut r);
            poner_zona(ZONA_CONFIG, Some((r.left, r.top, r.right, r.bottom)));
        }
    }

    fn repintar(&self) {
        if !self.hwnd.is_null() {
            unsafe {
                InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }

    fn avisar(&mut self, texto: &str, tono: Tono) {
        self.pie = texto.to_string();
        self.tono = tono;
        self.repintar();
    }

    fn zona_en(&self, x: i32, y: i32) -> Option<Zona> {
        self.zonas.iter().rev().find(|(c, _)| dentro(*c, x, y)).map(|(_, z)| *z)
    }

    // ---------------------------------------------------------- dibujo
    /// La ventana entera, de w x h pixeles.
    pub fn dibujar(&mut self, aj: &Ajustes, fallidos: &[String], w: i32, h: i32) -> Option<Pixmap> {
        let p = ui::paleta(&aj.tema);
        let mut pm = Pixmap::new(w.max(1) as u32, h.max(1) as u32)?;
        let mut zonas = std::mem::take(&mut self.zonas);
        let mut rieles = std::mem::take(&mut self.rieles);
        zonas.clear();
        rieles.clear();
        {
            let mut l = Lienzo { pt: Pintor { pm: &mut pm, p }, zonas: &mut zonas, rieles: &mut rieles, raton: self.raton };
            self.dibujar_en(&mut l, aj, fallidos, w, h);
        }
        self.zonas = zonas;
        self.rieles = rieles;
        Some(pm)
    }

    fn dibujar_en(&self, l: &mut Lienzo, aj: &Ajustes, fallidos: &[String], w: i32, h: i32) {
        let p = l.pt.p;
        let g = lpx();
        let pie_h = g + e(10.0) * 2 + e(36.0);
        let ch = h - pie_h;
        let nav_w = e(208.0);
        l.pt.rect(0, 0, w, h, p.fondo);

        let x = nav_w + g + e(24.0);
        let y = e(20.0);
        let cw = w - x - e(24.0);
        match self.seccion {
            0 => self.general(l, aj, x, y, cw),
            1 => self.atajos(l, aj, fallidos, x, y, cw),
            2 => self.herramientas(l, aj, x, y, cw),
            _ => self.guia(l, aj, x, y, cw),
        }

        // Navegación (encima de lo que se salga de la sección).
        l.pt.rect(0, 0, nav_w, ch, p.panel);
        l.pt.rect(nav_w, 0, g, ch, p.linea);
        self.nav(l, nav_w, ch);

        // Pie
        l.pt.rect(0, ch, w, pie_h, p.sup);
        l.pt.rect(0, ch, w, g, p.linea);
        let by = ch + g + e(10.0);
        let bw = Pintor::ancho_boton("Listo", Estilo::Primario, 36.0, 15.0, None);
        l.boton(w - e(20.0) - bw, by, "Listo", Estilo::Primario, 36.0, 15.0, None, Zona::Listo);
        let col = match self.tono {
            Tono::Gris => p.gris,
            Tono::Ambar => p.ambar_t,
            Tono::Rojo => p.rojo_t,
        };
        let f14 = fuente(14.0, false);
        let cabe = (w - e(20.0) * 2 - bw - e(10.0)).max(10) as f32;
        let texto = letras::recortar(&self.pie, f14.0, f14.1, cabe);
        l.pt.texto_medio(e(20.0) + 3, by + e(36.0) / 2, &texto, f14, col, H::Izq);
    }

    fn nav(&self, l: &mut Lienzo, nav_w: i32, ch: i32) {
        let p = l.pt.p;
        let (x0, rh, ic) = (e(10.0), e(38.0), e(18.0));
        let rw = nav_w - x0 * 2;
        let mut y = e(16.0);
        for (i, (titulo, icono)) in SECCIONES.iter().enumerate() {
            let activa = i == self.seccion;
            let c = (x0, y, x0 + rw, y + rh);
            let fondo = if activa {
                p.selec
            } else if l.encima(c) {
                p.encima
            } else {
                p.panel
            };
            l.pt.rect(x0, y, rw, rh, fondo);
            l.pt.icono(icono, x0 + e(12.0) + 2, y + (rh - ic) / 2, ic, if activa { p.acento_t } else { p.gris });
            l.pt.texto_medio(
                x0 + e(12.0) + ic + e(10.0) + 7,
                y + rh / 2,
                titulo,
                fuente(15.0, activa),
                if activa { p.tinta } else { p.tinta2 },
                H::Izq,
            );
            l.zona(c, Zona::Nav(i));
            y += rh + e(2.0);
        }
        let f13 = fuente(13.0, false);
        let (lh, _) = renglon(f13);
        let yv = ch - e(16.0) - 3 - lh * 2;
        l.pt.texto(e(22.0) + 4, yv, &format!("Versión {}", ajustes::VERSION), f13, p.gris, H::Izq);
        l.pt.texto(e(22.0) + 4, yv + lh, "Samuel Zapata Jurado", f13, p.gris, H::Izq);
    }

    // ---------------------------------------------------------- General
    fn general(&self, l: &mut Lienzo, aj: &Ajustes, x: i32, y: i32, cw: i32) {
        let p = l.pt.p;
        let g = lpx();
        let (f14, f13) = (fuente(14.0, false), fuente(13.0, false));
        let lh14 = renglon(f14).0;
        let (l14, l13) = (etiqueta(f14), etiqueta(f13));
        let tt = alto_titulo();
        let fx = x + g + e(20.0);
        let fw = cw - g * 2 - e(20.0) * 2;

        // Al prender el computador
        let op_h = e(9.0) * 2 + (l14 + l13).max(e(22.0));
        let h1 = g * 2 + tt + op_h * 2 + g + e(8.0);
        l.tarjeta(x, y, cw, h1);
        l.titulo_tarjeta(x, y, "Al prender el computador");
        let barra = aj.atajo("barra");
        let detalle2 =
            format!("Apagado: queda escondido y la llamas con {}.", if barra.is_empty() { "su atajo" } else { barra });
        let opciones = [
            (
                "Abrir PunteroDidactico al iniciar Windows",
                "Apagado: lo abres tú desde el icono del escritorio o el menú Inicio.".to_string(),
                self.inicio,
                Zona::Inicio,
            ),
            ("Mostrar la barra al abrirlo", detalle2, aj.mostrar_barra_al_abrir, Zona::MostrarBarra),
        ];
        let mut fy = y + g + tt;
        for (i, (titulo, detalle, valor, z)) in opciones.iter().enumerate() {
            if i > 0 {
                l.pt.rect(fx, fy, fw, g, p.linea2);
                fy += g;
            }
            let cy = fy + op_h / 2;
            let ty = cy - (l14 + l13) / 2 + 3;
            let cabe = (fw - e(40.0) - e(16.0)) as f32;
            l.pt.texto(fx + 3, ty, titulo, f14, p.tinta, H::Izq);
            l.pt.texto(fx + 3, ty + l14, &letras::recortar(detalle, f13.0, f13.1, cabe), f13, p.gris, H::Izq);
            let (sx, sy) = (fx + fw - e(40.0), cy - e(22.0) / 2);
            l.pt.interruptor(sx, sy, *valor);
            l.zona((sx, sy, sx + e(40.0), sy + e(22.0)), *z);
            fy += op_h;
        }

        // La barra
        let cx = fx + e(170.0);
        let fila_h = e(5.0) * 2 + l14.max(e(32.0));
        let y2 = y + h1 + e(14.0);
        let h2 = g * 2 + tt + e(2.0) + fila_h * 3 + e(12.0);
        l.tarjeta(x, y2, cw, h2);
        l.titulo_tarjeta(x, y2, "La barra");
        let mut gy = y2 + g + tt + e(2.0);
        let nombres = |lista: &[(&'static str, &'static str)]| lista.iter().map(|(_, t)| *t).collect::<Vec<&str>>();
        let filas: [(&str, Vec<&str>, usize, fn(usize) -> Zona); 3] = [
            ("Dónde aparece", nombres(&LADOS), posicion(&LADOS, aj.lado(), 0), Zona::Lado),
            ("Tamaño de los botones", nombres(&TAMANOS), posicion(&TAMANOS, &aj.barra_tam, 1), Zona::Tam),
            (
                "Cuando no la uso",
                vec!["Se queda igual", "Se vuelve transparente"],
                aj.barra_transparente as usize,
                Zona::Transp,
            ),
        ];
        for (texto, ops, el, z) in filas.iter() {
            let cy = gy + fila_h / 2;
            l.pt.texto_medio(fx + 3, cy, texto, f14, p.tinta2, H::Izq);
            l.segmentado(cx, cy - e(32.0) / 2, ops, *el, z);
            gy += fila_h;
        }

        // Esta ventana y las fotos
        let ruta_w = e(214.0);
        let ruta_h = lh14 + e(4.0) * 2 + 4 + g * 2;
        let fila2_h = e(5.0) * 2 + l14.max(e(32.0)).max(ruta_h);
        let y3 = y2 + h2 + e(14.0);
        let h3 = g * 2 + tt + e(2.0) + fila_h + fila2_h + e(12.0);
        l.tarjeta(x, y3, cw, h3);
        l.titulo_tarjeta(x, y3, "Esta ventana y las fotos");
        let mut gy = y3 + g + tt + e(2.0);
        let cy = gy + fila_h / 2;
        l.pt.texto_medio(fx + 3, cy, "Tema", f14, p.tinta2, H::Izq);
        l.segmentado(cx, cy - e(32.0) / 2, &nombres(&TEMAS), posicion(&TEMAS, &aj.tema, 0), Zona::Tema);
        gy += fila_h;
        let cy = gy + fila2_h / 2;
        l.pt.texto_medio(fx + 3, cy, "Fotos anotadas", f14, p.tinta2, H::Izq);
        let ry = cy - ruta_h / 2;
        l.pt.rect(cx, ry, ruta_w, ruta_h, p.borde);
        l.pt.rect(cx + g, ry + g, ruta_w - g * 2, ruta_h - g * 2, p.sup);
        let interior = ruta_w - g * 2 - e(8.0) * 2 - 4;
        l.pt.texto_medio(cx + g + 2 + e(8.0), cy, &ruta_corta(&aj.carpeta_fotos, interior), f14, p.tinta2, H::Izq);
        let bx = cx + ruta_w + e(10.0);
        let bw = l.boton(bx, cy - e(32.0) / 2, "Cambiar...", Estilo::Secundario, 32.0, 14.0, None, Zona::CambiarCarpeta);
        l.boton(bx + bw + e(12.0), cy - e(32.0) / 2, "Abrir carpeta", Estilo::Enlace, 32.0, 14.0, None, Zona::AbrirCarpeta);
    }

    // ---------------------------------------------------------- Atajos
    fn atajos(&self, l: &mut Lienzo, aj: &Ajustes, fallidos: &[String], x: i32, y: i32, cw: i32) {
        let p = l.pt.p;
        let g = lpx();
        let (f14, f13, f16s) = (fuente(14.0, false), fuente(13.0, false), fuente(16.0, true));
        let lh13 = renglon(f13).0;
        let (l13, l16) = (etiqueta(f13), etiqueta(f16s));
        let cab_h = (l16 + l13).max(e(28.0));
        let ty = y + (cab_h - l16 - l13) / 2 + 3;
        l.pt.texto(x + 3, ty, "Funcionan sobre cualquier programa", f16s, p.tinta, H::Izq);
        l.pt.texto(
            x + 3,
            ty + l16,
            "Toca Cambiar y presiona la combinación nueva. Debe llevar Ctrl, Alt o las dos.",
            f13,
            p.gris,
            H::Izq,
        );
        let fab = "Volver a los de fábrica";
        let bw = Pintor::ancho_boton(fab, Estilo::Enlace, 28.0, 14.0, None);
        l.boton(x + cw - bw, y + cab_h - e(28.0), fab, Estilo::Enlace, 28.0, 14.0, None, Zona::Fabrica);

        let ty = y + cab_h + e(12.0);
        let fila = e(40.0);
        let th = g * 2 + e(2.0) * 2 + fila * ACCIONES.len() as i32 + g * (ACCIONES.len() as i32 - 1);
        l.tarjeta(x, ty, cw, th);
        let lx = x + g + e(16.0);
        let lw = cw - g * 2 - e(16.0) * 2;
        let mut fy = ty + g + e(2.0);
        for (i, (accion, nombre)) in ACCIONES.iter().enumerate() {
            if i > 0 {
                l.pt.rect(lx, fy, lw, g, p.linea2);
                fy += g;
            }
            let cy = fy + fila / 2;
            l.pt.texto_medio(lx + 3, cy, nombre, f14, p.tinta, H::Izq);
            let captura = self.capturando == Some(i);
            let btxt = if captura { "Cancelar" } else { "Cambiar" };
            let bw = Pintor::ancho_boton(btxt, Estilo::Secundario, 28.0, 13.0, Some(14.0));
            let bx = lx + lw - bw;
            l.boton(bx, cy - e(28.0) / 2, btxt, Estilo::Secundario, 28.0, 13.0, Some(14.0), Zona::Capturar(i));
            let derecha = bx - e(14.0);
            if captura {
                let t = "Presiona la combinación... (Esc cancela)";
                let (aw, ah) = (medir(f13, t) + e(10.0) * 2 + 4, lh13 + e(3.0) * 2 + 4);
                let b = e(1.5);
                let (ow, oh) = (aw + b * 2, ah + b * 2);
                l.pt.rect(derecha - ow, cy - oh / 2, ow, oh, p.acento_t);
                l.pt.rect(derecha - ow + b, cy - oh / 2 + b, aw, ah, p.selec);
                l.pt.texto_medio(derecha - ow + b + e(10.0) + 2, cy, t, f13, p.tinta, H::Izq);
            } else {
                // De derecha a izquierda: teclas (cada una con 4 de margen a
                // su derecha) o "Sin atajo", y antes el aviso si lo hay.
                let combo = aj.atajo(accion);
                let mut zx = derecha;
                if combo.is_empty() {
                    zx -= medir(f13, "Sin atajo") + 6;
                    l.pt.texto_medio(zx + 3, cy, "Sin atajo", f13, p.gris, H::Izq);
                } else {
                    zx -= Pintor::ancho_teclas(combo) + e(4.0);
                    l.pt.teclas(zx, cy - Pintor::alto_teclas() / 2, combo);
                }
                if !combo.is_empty() && fallidos.iter().any(|f| f == combo) {
                    let a = "La usa otro programa";
                    zx -= e(10.0) + medir(f13, a) + 6;
                    l.pt.texto_medio(zx + 3, cy, a, f13, p.ambar_t, H::Izq);
                    let ic = e(14.0);
                    zx -= e(5.0) + ic + 3;
                    l.pt.icono_aviso(zx, cy - ic / 2, ic);
                }
            }
            fy += fila;
        }
    }

    // ---------------------------------------------------------- Herramientas
    fn herramientas(&self, l: &mut Lienzo, aj: &Ajustes, x: i32, y: i32, cw: i32) {
        let p = l.pt.p;
        let g = lpx();
        let (f14, f13) = (fuente(14.0, false), fuente(13.0, false));
        let (l14, l13) = (etiqueta(f14), etiqueta(f13));
        let tt = alto_titulo();
        let (arriba, abajo) = (e(4.0), e(16.0));
        let col = cw / 2;
        let lw = col - e(7.0);
        let rx = x + col + e(7.0);
        let rw = x + cw - rx;
        let desl_h = |sobre: f32| e(sobre) + l14 + e(24.0);

        // Alturas de la columna derecha
        let (mw, mh) = Pintor::tam_muestra(26.0, true);
        let (rmw, rmh) = Pintor::tam_muestra(22.0, false);
        let res_h = l14.max(rmh.max(e(28.0)));
        let dib_h = g * 2 + tt + arriba + l14 + l13 + e(6.0) + mh + e(10.0) + res_h + desl_h(10.0)
            + e(10.0) + l14 + e(6.0) + e(32.0) + e(6.0) + l13 + abajo;
        let lupa_h = g * 2 + tt + arriba + l14 + e(6.0) + e(32.0) + e(6.0) + l13 + abajo;

        // Puntero láser
        let (lmw, lmh) = Pintor::tam_muestra(28.0, false);
        let fila_m = lmh.max(e(28.0));
        let est_h = (l14 + l13).max(e(22.0));
        let izq = g * 2
            + tt
            + arriba
            + e(84.0)
            + e(12.0)
            + l14
            + e(4.0)
            + fila_m
            + desl_h(12.0)
            + e(14.0)
            + g
            + e(10.0)
            + est_h
            + desl_h(12.0)
            + abajo;
        let izq_h = izq.max(dib_h + e(14.0) + lupa_h);
        l.tarjeta(x, y, lw, izq_h);
        l.titulo_tarjeta(x, y, "Puntero láser");
        let bx = x + g + e(20.0);
        let bw = lw - g * 2 - e(20.0) * 2;
        let mut cy = y + g + tt + arriba;
        l.pt.vista_laser(bx, cy, bw, e(84.0), &aj.laser_color, aj.laser_tam);
        cy += e(84.0) + e(12.0);
        l.pt.texto(bx + 3, cy + 3, "Color", f14, p.tinta2, H::Izq);
        cy += l14 + e(4.0);
        let mut mx = bx;
        for (i, (_, hexa)) in COLORES_LASER.iter().enumerate() {
            let my = cy + (fila_m - lmh) / 2;
            l.pt.muestra(mx, my, hexa, 28.0, hexa.eq_ignore_ascii_case(&aj.laser_color), false, None);
            l.zona((mx, my, mx + lmw, my + lmh), Zona::LaserColor(i));
            mx += lmw + e(4.0);
        }
        l.boton(mx + e(6.0), cy + (fila_m - e(28.0)) / 2, "Otro...", Estilo::Enlace, 28.0, 14.0, None, Zona::OtroLaser);
        cy += fila_m;
        let t = format!("{} px", aj.laser_tam);
        cy = l.deslizador(bx, cy, bw, 12.0, "Tamaño del punto", aj.laser_tam, &t, Desl::LaserTam);
        cy += e(14.0);
        l.pt.rect(bx, cy, bw, g, p.linea2);
        cy += g + e(10.0);
        let ecy = cy + est_h / 2;
        let ty = ecy - (l14 + l13) / 2 + 3;
        l.pt.texto(bx + 3, ty, "Estela al mantener el clic", f14, p.tinta, H::Izq);
        l.pt.texto(bx + 3, ty + l14, "Se borra sola, como en PowerPoint", f13, p.gris, H::Izq);
        let (sx, sy) = (bx + bw - e(40.0), ecy - e(22.0) / 2);
        l.pt.interruptor(sx, sy, aj.estela);
        l.zona((sx, sy, sx + e(40.0), sy + e(22.0)), Zona::Estela);
        cy += est_h;
        let t = texto_estela(aj.estela_ms);
        l.deslizador(bx, cy, bw, 12.0, "La estela dura", aj.estela_ms, &t, Desl::EstelaMs);

        // Dibujo
        l.tarjeta(rx, y, rw, dib_h);
        l.titulo_tarjeta(rx, y, "Dibujo");
        let bx = rx + g + e(20.0);
        let bw = rw - g * 2 - e(20.0) * 2;
        let mut cy = y + g + tt + arriba;
        l.pt.texto(bx + 3, cy + 3, "Los seis colores (teclas 1 a 6)", f14, p.tinta2, H::Izq);
        cy += l14;
        l.pt.texto(bx + 3, cy + 3, "Toca uno para cambiarlo.", f13, p.gris, H::Izq);
        cy += l13 + e(6.0);
        let mut mx = bx;
        for (i, c) in aj.colores.iter().enumerate() {
            l.pt.muestra(mx, cy, c, 26.0, false, true, Some(i + 1));
            l.zona((mx, cy, mx + mw, cy + mh), Zona::ColorDibujo(i));
            mx += mw + e(2.0);
        }
        cy += mh + e(10.0);
        let rcy = cy + res_h / 2;
        l.pt.texto_medio(bx + 3, rcy, "Resaltador", f14, p.tinta2, H::Izq);
        let rmx = bx + e(110.0);
        l.pt.muestra(rmx, rcy - rmh / 2, &aj.color_resaltador, 22.0, false, true, None);
        l.zona((rmx, rcy - rmh / 2, rmx + rmw, rcy + rmh / 2), Zona::Resaltador);
        l.boton(rmx + rmw + e(8.0), rcy - e(28.0) / 2, "Cambiar", Estilo::Enlace, 28.0, 14.0, None, Zona::ResaltadorBoton);
        cy += res_h;
        let t = format!("{} px", aj.grosor);
        cy = l.deslizador(bx, cy, bw, 10.0, "Grosor al abrir", aj.grosor, &t, Desl::Grosor);
        cy += e(10.0);
        l.pt.texto(bx + 3, cy + 3, "Mientras dibujas, la pantalla", f14, p.tinta2, H::Izq);
        cy += l14 + e(6.0);
        l.segmentado(bx, cy, &["Se queda quieta", "Sigue en vivo"], aj.dibujo_en_vivo as usize, Zona::EnVivo);
        cy += e(32.0) + e(6.0);
        let t = if aj.dibujo_en_vivo {
            "Los videos siguen y la rueda funciona."
        } else {
            "Dibujas sobre una foto de la pantalla."
        };
        l.pt.texto(bx + 3, cy + 3, t, f13, p.gris, H::Izq);

        // Lupa
        let ly = y + dib_h + e(14.0);
        l.tarjeta(rx, ly, rw, lupa_h);
        l.titulo_tarjeta(rx, ly, "Lupa");
        let mut cy = ly + g + tt + arriba;
        l.pt.texto(bx + 3, cy + 3, "Aumento al abrirla", f14, p.tinta2, H::Izq);
        cy += l14 + e(6.0);
        let z = (aj.zoom_inicial - 2).clamp(0, 2) as usize;
        l.segmentado(bx, cy, &["2×", "3×", "4×"], z, Zona::Zoom);
        cy += e(32.0) + e(6.0);
        l.pt.texto(bx + 3, cy + 3, "Con la rueda del mouse acercas o alejas.", f13, p.gris, H::Izq);
    }

    // ---------------------------------------------------------- Guía
    fn guia(&self, l: &mut Lienzo, aj: &Ajustes, x: i32, y: i32, cw: i32) {
        let p = l.pt.p;
        let g = lpx();
        let (f14, m13) = (fuente(14.0, false), mono(13.0));
        let (lh14, l14, lm) = (renglon(f14).0, etiqueta(f14), etiqueta(m13));
        let tt = alto_titulo();
        // La columna de los atajos es un poco más ancha: así caben el nombre
        // y sus teclas en un renglón.
        let lw = (cw as f32 * 0.55) as i32 - e(7.0);
        let rx = x + lw + e(14.0);
        let rw = x + cw - rx;

        let bloques: [(&str, Vec<(&str, &str)>); 2] = [
            (
                "Mientras dibujas",
                vec![
                    ("1 a 6", "color"),
                    ("+  -", "grosor"),
                    ("P H R F B", "herramienta"),
                    ("Ctrl+Z", "deshacer"),
                    ("Ctrl+Y", "rehacer"),
                    ("Supr", "borrar todo"),
                    ("Ctrl+S", "guardar una foto"),
                    ("Rueda", "en vivo, mueve lo de abajo"),
                    ("Esc", "volver al mouse"),
                ],
            ),
            (
                "Láser y lupa",
                vec![
                    ("Clic", "con el láser, mantenlo para dibujar una estela"),
                    ("Rueda", "en la lupa, acerca o aleja"),
                    ("Esc", "sale de la lupa"),
                ],
            ),
        ];
        let bx = rx + g + e(20.0);
        let bw = rw - g * 2 - e(20.0) * 2;
        // La tecla va en una columna de 10 letras; el texto se parte en
        // renglones de 220 como mucho (y menos si la ventana es angosta).
        let kw = medir(m13, "0") * 10 + 6;
        let tw = e(220.0).min(bw - kw - 6).max(e(60.0));
        let partidos: Vec<Vec<(&str, Vec<String>)>> = bloques
            .iter()
            .map(|(_, filas)| filas.iter().map(|(k, t)| (*k, ui::partir(t, f14, tw))).collect())
            .collect();
        let alto_fila = |lineas: usize| e(2.0) * 2 + lm.max(lineas as i32 * lh14 + 6);
        let alto_bloque = |filas: &Vec<(&str, Vec<String>)>| {
            g * 2 + tt + e(4.0) + filas.iter().map(|(_, ls)| alto_fila(ls.len())).sum::<i32>() + e(14.0)
        };
        let b0 = alto_bloque(&partidos[0]);
        let b1 = alto_bloque(&partidos[1]);

        // Desde cualquier programa
        let fila = e(3.0) * 2 + l14.max(Pintor::alto_teclas());
        let izq = g * 2 + tt + e(4.0) + fila * ACCIONES.len() as i32 + e(14.0);
        l.tarjeta(x, y, lw, izq.max(b0 + e(14.0) + b1));
        l.titulo_tarjeta(x, y, "Desde cualquier programa");
        let ix = x + g + e(20.0);
        let iw = lw - g * 2 - e(20.0) * 2;
        let mut fy = y + g + tt + e(4.0);
        for (accion, nombre) in ACCIONES.iter() {
            let cy = fy + fila / 2;
            let combo = aj.atajo(accion);
            // Las teclas llevan 4 de margen a la derecha de cada una.
            let ancho_t = if combo.is_empty() { 0 } else { Pintor::ancho_teclas(combo) + e(4.0) };
            let cabe = (iw - ancho_t - 6 - e(6.0)).max(10) as f32;
            l.pt.texto_medio(ix + 3, cy, &letras::recortar(nombre, f14.0, f14.1, cabe), f14, p.tinta, H::Izq);
            if !combo.is_empty() {
                l.pt.teclas(ix + iw - ancho_t, cy - Pintor::alto_teclas() / 2, combo);
            }
            fy += fila;
        }

        // Mientras dibujas / Láser y lupa
        let mut by = y;
        for (i, ((titulo, _), filas)) in bloques.iter().zip(partidos.iter()).enumerate() {
            let bh = if i == 0 { b0 } else { b1 };
            l.tarjeta(rx, by, rw, bh);
            l.titulo_tarjeta(rx, by, titulo);
            let mut fy = by + g + tt + e(4.0);
            for (tecla, lineas) in filas {
                let fh = alto_fila(lineas.len());
                let cy = fy + fh / 2;
                l.pt.texto_medio(bx + 3, cy, tecla, m13, p.acento_t, H::Izq);
                let mut ty = cy - lineas.len() as i32 * lh14 / 2;
                for linea in lineas {
                    l.pt.texto(bx + kw + 3, ty, linea, f14, p.tinta2, H::Izq);
                    ty += lh14;
                }
                fy += fh;
            }
            by += bh + e(14.0);
        }
    }

    // ---------------------------------------------------------- pintar
    fn pintar(&mut self, aj: &Ajustes, fallidos: &[String]) {
        unsafe {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            if w > 0 && h > 0 {
                if let Some(pm) = self.dibujar(aj, fallidos, w, h) {
                    if self.dib.as_ref().map(|d| (d.w, d.h) != (w, h)).unwrap_or(true) {
                        self.dib = None;
                        self.dib = Dib::nuevo(w, h);
                    }
                    if let Some(dib) = self.dib.as_mut() {
                        for (a, b) in dib.bytes().chunks_exact_mut(4).zip(pm.data().chunks_exact(4)) {
                            a[0] = b[2];
                            a[1] = b[1];
                            a[2] = b[0];
                            a[3] = 255;
                        }
                        BitBlt(hdc, 0, 0, w, h, dib.dc, 0, 0, SRCCOPY);
                    }
                }
            }
            EndPaint(self.hwnd, &ps);
        }
    }
}

impl Drop for Config {
    fn drop(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        poner_zona(ZONA_CONFIG, None);
        unsafe {
            DestroyWindow(self.hwnd);
            for i in self.iconos {
                if !i.is_null() {
                    DestroyIcon(i);
                }
            }
        }
        letras::soltar_cache();
    }
}

/// Tamaño de la ventana entera para un área de dibujo de w x h.
fn tam_ventana(w: i32, h: i32) -> (i32, i32) {
    let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
    unsafe {
        AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0);
    }
    (r.right - r.left, r.bottom - r.top)
}

/// Los iconos grande y chico de la ventana, tomados del recurso incrustado
/// en el propio .exe (ID 1) en el tamaño exacto de esta pantalla.
fn poner_iconos(h: HWND) -> [HICON; 2] {
    let mut out: [HICON; 2] = [null_mut(); 2];
    for (k, (cual, metrica)) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)].into_iter().enumerate() {
        unsafe {
            let lado = GetSystemMetrics(metrica);
            let i = LoadImageW(win::hinst(), 1usize as *const u16, IMAGE_ICON, lado, lado, LR_DEFAULTCOLOR) as HICON;
            if !i.is_null() {
                SendMessageW(h, WM_SETICON, cual as WPARAM, i as LPARAM);
                out[k] = i;
            }
        }
    }
    out
}

unsafe extern "system" fn proc_config(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_ERASEBKGND {
        return 1;
    }
    let r = con_app(|a| a.config_msg(h, m, w, l));
    correr_despues();
    match r {
        Some(Some(v)) => v,
        _ => DefWindowProcW(h, m, w, l),
    }
}

pub fn registrar() {
    win::registrar_clase(CLASE, Some(proc_config), win::cursor_flecha());
}

// ----------------------------------------------------------------------
//  Ventanitas de Windows: color y carpeta
// ----------------------------------------------------------------------
static mut COLORES_PROPIOS: [u32; 16] = [0x00FF_FFFF; 16];

unsafe extern "system" fn gancho_color(h: HWND, m: u32, _w: WPARAM, l: LPARAM) -> usize {
    if m == WM_INITDIALOG {
        // Pone el título pedido (la ventanita de Windows no lo deja de otra forma).
        let cc = &*(l as *const windows_sys::Win32::UI::Controls::Dialogs::CHOOSECOLORW);
        SetWindowTextW(h, cc.lCustData as *const u16);
    }
    0
}

/// La ventanita de Windows para elegir un color. Devuelve "#RRGGBB".
fn elegir_color(dueno: HWND, inicial: &str, titulo: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let (r, g, b) = d::rgb(inicial);
    let t = win::w(titulo);
    unsafe {
        let mut cc: CHOOSECOLORW = std::mem::zeroed();
        cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
        cc.hwndOwner = dueno;
        cc.rgbResult = r as u32 | (g as u32) << 8 | (b as u32) << 16;
        cc.lpCustColors = std::ptr::addr_of_mut!(COLORES_PROPIOS) as *mut u32;
        cc.Flags = CC_FULLOPEN | CC_RGBINIT | CC_ENABLEHOOK;
        cc.lCustData = t.as_ptr() as LPARAM;
        cc.lpfnHook = Some(gancho_color);
        if ChooseColorW(&mut cc) == 0 {
            return None;
        }
        let c = cc.rgbResult;
        Some(format!("#{:02X}{:02X}{:02X}", c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF))
    }
}

/// La ventanita de Windows para elegir una carpeta.
fn elegir_carpeta(dueno: HWND, inicial: &str, titulo: &str) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };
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

        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let op = dlg.GetOptions().ok()?;
        dlg.SetOptions(op | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = dlg.SetTitle(&HSTRING::from(titulo));
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(inicial), None::<&IBindCtx>) {
            let _ = dlg.SetFolder(&item);
        }
        dlg.Show(windows::Win32::Foundation::HWND(dueno as _)).ok()?;
        let r = dlg.GetResult().ok()?;
        let p = r.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Atiende un pedido con la app suelta (la ventanita espera al usuario).
pub fn atender(p: Pedido) {
    let Some(Some((hwnd, inicial))) = con_app(|a| {
        let c = a.config.as_ref()?;
        let inicial = match &p {
            Pedido::Carpeta => a.aj.carpeta_fotos.clone(),
            Pedido::ColorLaser => a.aj.laser_color.clone(),
            Pedido::ColorDibujo(i) => a.aj.colores.get(*i).cloned().unwrap_or_default(),
            Pedido::Resaltador => a.aj.color_resaltador.clone(),
        };
        Some((c.hwnd, inicial))
    }) else {
        return;
    };
    match p {
        Pedido::Carpeta => {
            if let Some(r) = elegir_carpeta(hwnd, &inicial, "Dónde guardar las fotos anotadas") {
                con_app(|a| a.config_carpeta(r));
            }
        }
        _ => {
            let titulo = match &p {
                Pedido::ColorLaser => "Color del láser".to_string(),
                Pedido::ColorDibujo(i) => format!("Color {}", i + 1),
                _ => "Color del resaltador".to_string(),
            };
            if let Some(c) = elegir_color(hwnd, &inicial, &titulo) {
                con_app(|a| a.config_color(p, c));
            }
        }
    }
}

// ----------------------------------------------------------------------
//  Lo que hace la app con Configuración
// ----------------------------------------------------------------------
impl App {
    pub fn abrir_config(&mut self) {
        if let Some(c) = &self.config {
            c.al_frente();
            return;
        }
        self.config = Some(Config::abrir(&self.aj));
    }

    pub fn cerrar_config(&mut self) {
        if let Some(c) = self.config.take() {
            if c.capturando.is_some() {
                self.registrar_atajos();
            }
            drop(c);
            self.soltar_luego(1500);
        }
    }

    /// Cambió el tema de Windows (o el de esta ventana).
    pub fn config_tema_cambio(&mut self) {
        if let Some(c) = &self.config {
            ui::barra_de_titulo(c.hwnd, ui::paleta(&self.aj.tema).oscuro);
            c.repintar();
        }
    }

    /// Cambiaron los atajos que no se pudieron registrar.
    pub fn config_avisos_cambio(&mut self) {
        if let Some(c) = &self.config {
            c.repintar();
        }
    }

    fn config_avisar(&mut self, texto: &str, tono: Tono) {
        if let Some(c) = self.config.as_mut() {
            c.avisar(texto, tono);
        }
    }

    pub fn config_repintar(&self) {
        if let Some(c) = &self.config {
            c.repintar();
        }
    }

    fn dejar_de_capturar(&mut self) {
        if let Some(c) = self.config.as_mut() {
            if c.capturando.take().is_some() {
                c.repintar();
                self.registrar_atajos();
            }
        }
    }

    pub fn config_msg(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if self.config.as_ref()?.hwnd != h {
            return None;
        }
        match m {
            WM_PAINT => {
                let (aj, fallidos) = (&self.aj, &self.atajos_fallidos);
                self.config.as_mut()?.pintar(aj, fallidos);
                Some(0)
            }
            WM_SIZE => {
                let c = self.config.as_ref()?;
                c.repintar();
                c.anotar_zona();
                Some(0)
            }
            WM_MOVE | WM_SHOWWINDOW => {
                self.config.as_ref()?.anotar_zona();
                None
            }
            WM_GETMINMAXINFO => {
                let (mw, mh) = tam_ventana(e(820.0), e(600.0));
                let mmi = unsafe { &mut *(l as *mut MINMAXINFO) };
                mmi.ptMinTrackSize = POINT { x: mw, y: mh };
                Some(0)
            }
            WM_SETCURSOR => {
                if (l & 0xFFFF) as u32 != HTCLIENT {
                    return None;
                }
                let c = self.config.as_ref()?;
                let mut pt = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut pt);
                    ScreenToClient(c.hwnd, &mut pt);
                }
                let cur = if c.zona_en(pt.x, pt.y).is_some() { win::cursor_mano() } else { win::cursor_flecha() };
                unsafe {
                    SetCursor(cur);
                }
                Some(1)
            }
            WM_MOUSEMOVE => {
                let p = win::xy(l);
                let c = self.config.as_mut()?;
                c.raton = Some(p);
                if !c.siguiendo {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: c.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        TrackMouseEvent(&mut t);
                    }
                    c.siguiendo = true;
                }
                if let Some(dsl) = c.arrastre {
                    self.config_deslizar(dsl, p.0);
                    return Some(0);
                }
                let z = c.zona_en(p.0, p.1).filter(|z| z.se_ilumina());
                if z != c.encima {
                    c.encima = z;
                    c.repintar();
                }
                Some(0)
            }
            WM_MOUSELEAVE => {
                let c = self.config.as_mut()?;
                c.siguiendo = false;
                c.raton = None;
                if c.encima.take().is_some() {
                    c.repintar();
                }
                Some(0)
            }
            WM_LBUTTONDOWN => {
                let p = win::xy(l);
                let c = self.config.as_mut()?;
                c.raton = Some(p);
                let z = c.zona_en(p.0, p.1)?;
                if z.es_boton() {
                    c.pulsado = Some(z);
                    unsafe {
                        SetCapture(h);
                    }
                } else if let Zona::Desliz(dsl) = z {
                    c.arrastre = Some(dsl);
                    unsafe {
                        SetCapture(h);
                    }
                    self.config_deslizar(dsl, p.0);
                } else {
                    self.config_accion(z);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let p = win::xy(l);
                let c = self.config.as_mut()?;
                let pulsado = c.pulsado.take();
                let habia_arrastre = c.arrastre.take().is_some();
                let ahora = c.zona_en(p.0, p.1);
                if pulsado.is_some() || habia_arrastre {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if let Some(z) = pulsado {
                    if ahora == Some(z) {
                        self.config_accion(z);
                    }
                }
                Some(0)
            }
            WM_CAPTURECHANGED => {
                if let Some(c) = self.config.as_mut() {
                    c.pulsado = None;
                    c.arrastre = None;
                }
                Some(0)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if self.config.as_ref()?.capturando.is_some() {
                    self.config_tecla(w as u32);
                    Some(0)
                } else {
                    None
                }
            }
            WM_CHAR | WM_SYSCHAR => {
                if self.config.as_ref()?.capturando.is_some() {
                    Some(0)
                } else {
                    None
                }
            }
            WM_CLOSE => {
                self.cerrar_config();
                Some(0)
            }
            // Solo para las pruebas: una combinación sin teclado de verdad
            // (wParam la tecla, lParam Ctrl, Alt, Shift y Win como en ajustes).
            WM_APP_PRUEBA_TECLA if self.prueba => {
                self.config_combinacion(w as u32, l as u32);
                Some(0)
            }
            WM_APP_INICIO => {
                let (ok, si) = (w != 0, l != 0);
                let c = self.config.as_mut()?;
                c.cambiando_inicio = false;
                c.inicio = ajustes::abre_con_windows();
                if ok {
                    let t = if si {
                        "Se abrirá solo al prender el computador."
                    } else {
                        "Ya no se abre solo. Ábrelo desde el icono del escritorio o el menú Inicio."
                    };
                    c.avisar(t, Tono::Gris);
                } else {
                    c.avisar("No se pudo cambiar. Intenta otra vez.", Tono::Rojo);
                }
                Some(0)
            }
            _ => None,
        }
    }

    fn config_deslizar(&mut self, dsl: Desl, x: i32) {
        let Some(c) = self.config.as_ref() else { return };
        let Some(&(_, x0, x1)) = c.rieles.iter().find(|r| r.0 == dsl) else { return };
        let (min, max, paso) = dsl.rango();
        let t = ((x - x0) as f32 / (x1 - x0).max(1) as f32).clamp(0.0, 1.0);
        let v = min + (t * (max - min) as f32 / paso as f32).round_ties_even() as i32 * paso;
        match dsl {
            Desl::LaserTam if v != self.aj.laser_tam => {
                self.aj.laser_tam = v;
                self.aj.guardar();
                self.laser_cambio();
            }
            Desl::EstelaMs if v != self.aj.estela_ms => {
                self.aj.estela_ms = v;
                self.aj.guardar();
            }
            Desl::Grosor if v != self.aj.grosor => {
                self.aj.grosor = v;
                self.aj.guardar();
                self.elegir_grosor(v);
            }
            _ => return,
        }
        self.config_repintar();
    }

    fn config_accion(&mut self, z: Zona) {
        match z {
            Zona::Nav(i) => {
                self.dejar_de_capturar();
                if let Some(c) = self.config.as_mut() {
                    c.seccion = i;
                    c.repintar();
                }
            }
            Zona::Listo => self.cerrar_config(),
            Zona::Inicio => {
                let Some(c) = self.config.as_mut() else { return };
                if c.cambiando_inicio {
                    return;
                }
                c.cambiando_inicio = true;
                let si = !c.inicio;
                c.avisar("Cambiando...", Tono::Gris);
                let h = c.hwnd as isize;
                std::thread::spawn(move || {
                    let ok = ajustes::poner_abrir_con_windows(si);
                    unsafe {
                        PostMessageW(h as HWND, WM_APP_INICIO, ok as WPARAM, si as LPARAM);
                    }
                });
            }
            Zona::MostrarBarra => {
                self.aj.mostrar_barra_al_abrir = !self.aj.mostrar_barra_al_abrir;
                self.aj.guardar();
            }
            Zona::Lado(i) => {
                if self.aj.lado() != LADOS[i].0 {
                    self.aj.barra_lado = LADOS[i].0.into();
                    self.aj.guardar();
                    self.recolocar_barra();
                }
            }
            Zona::Tam(i) => {
                if self.aj.barra_tam != TAMANOS[i].0 {
                    self.aj.barra_tam = TAMANOS[i].0.into();
                    self.aj.guardar();
                    self.barra.olvidar_piezas();
                    self.pintar_barra();
                    self.seguir_menu();
                }
            }
            Zona::Transp(i) => {
                self.aj.barra_transparente = i == 1;
                self.aj.guardar();
                self.pintar_barra();
            }
            Zona::Tema(i) => {
                self.aj.tema = TEMAS[i].0.into();
                self.aj.guardar();
                self.config_tema_cambio();
            }
            Zona::EnVivo(i) => self.poner_en_vivo(i == 1),
            Zona::Zoom(i) => {
                self.aj.zoom_inicial = 2 + i as i32;
                self.aj.guardar();
            }
            Zona::CambiarCarpeta => self.despues.push(Despues::Config(Pedido::Carpeta)),
            Zona::AbrirCarpeta => {
                let carpeta = std::path::PathBuf::from(&self.aj.carpeta_fotos);
                let ok = std::fs::create_dir_all(&carpeta).is_ok() && {
                    let c = win::w(&carpeta.to_string_lossy());
                    let op = win::w("open");
                    let r = unsafe {
                        windows_sys::Win32::UI::Shell::ShellExecuteW(
                            null_mut(),
                            op.as_ptr(),
                            c.as_ptr(),
                            null(),
                            null(),
                            SW_SHOWNORMAL,
                        )
                    };
                    r as isize > 32
                };
                if !ok {
                    self.config_avisar("No se pudo abrir la carpeta.", Tono::Rojo);
                }
            }
            Zona::Capturar(i) => {
                if self.config.as_ref().and_then(|c| c.capturando) == Some(i) {
                    self.dejar_de_capturar();
                    return;
                }
                self.dejar_de_capturar();
                // Mientras se elige, los atajos se apagan: si no, presionar el
                // mismo Ctrl+Alt+L prendería el láser en vez de llegar aquí.
                self.quitar_atajos();
                if let Some(c) = self.config.as_mut() {
                    c.capturando = Some(i);
                    c.repintar();
                    win::al_frente(c.hwnd);
                }
            }
            Zona::Fabrica => {
                self.dejar_de_capturar();
                self.aj.atajos = ATAJOS_DE_FABRICA.iter().map(|(a, c)| (a.to_string(), c.to_string())).collect();
                self.aj.guardar();
                self.registrar_atajos();
                self.config_avisar("Volvieron los atajos de fábrica.", Tono::Gris);
            }
            Zona::LaserColor(i) => self.poner_color_laser(COLORES_LASER[i].1),
            Zona::OtroLaser => self.despues.push(Despues::Config(Pedido::ColorLaser)),
            Zona::Estela => {
                self.aj.estela = !self.aj.estela;
                self.aj.guardar();
                self.laser_cambio();
            }
            Zona::Desliz(_) => {}
            Zona::ColorDibujo(i) => self.despues.push(Despues::Config(Pedido::ColorDibujo(i))),
            Zona::Resaltador | Zona::ResaltadorBoton => self.despues.push(Despues::Config(Pedido::Resaltador)),
        }
        self.config_repintar();
    }

    fn poner_color_laser(&mut self, color: &str) {
        self.aj.laser_color = color.to_uppercase();
        self.aj.guardar();
        self.laser_cambio();
        self.config_repintar();
    }

    fn config_tecla(&mut self, vk: u32) {
        if vk == VK_ESCAPE as u32 {
            self.dejar_de_capturar();
            return;
        }
        if MODIFICADORES.contains(&vk) {
            return;
        }
        let abajo = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
        let mut mods = 0;
        if abajo(VK_CONTROL) {
            mods |= MOD_CONTROL;
        }
        if abajo(VK_MENU) {
            mods |= MOD_ALT;
        }
        if abajo(VK_SHIFT) {
            mods |= MOD_SHIFT;
        }
        if abajo(VK_LWIN) || abajo(VK_RWIN) {
            mods |= MOD_WIN;
        }
        self.config_combinacion(vk, mods);
    }

    /// Prueba la combinación presionada mientras se elige un atajo.
    fn config_combinacion(&mut self, vk: u32, mods: u32) {
        let Some(i) = self.config.as_ref().and_then(|c| c.capturando) else { return };
        let (accion, nombre) = ACCIONES[i];
        let texto = match ajustes::escribir_atajo(mods, vk) {
            Some(t) if mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) != 0 => t,
            _ => {
                self.config_avisar("Usa Ctrl o Alt con una letra, un número o una tecla F.", Tono::Ambar);
                return;
            }
        };
        if let Some((otra, _)) = ACCIONES.iter().find(|(a, _)| *a != accion && self.aj.atajo(a) == texto) {
            let n = ACCIONES.iter().find(|(a, _)| a == otra).map(|(_, n)| *n).unwrap_or("");
            self.config_avisar(&format!("{texto} ya es el atajo de «{n}»."), Tono::Ambar);
            return;
        }
        self.aj.poner_atajo(accion, &texto);
        self.aj.guardar();
        if let Some(c) = self.config.as_mut() {
            c.capturando = None;
        }
        self.registrar_atajos();
        self.config_avisar(&format!("Listo: {nombre} ahora es {texto}."), Tono::Gris);
    }

    fn config_carpeta(&mut self, r: String) {
        self.aj.carpeta_fotos = r;
        self.aj.guardar();
        self.config_repintar();
    }

    fn config_color(&mut self, p: Pedido, c: String) {
        match p {
            Pedido::ColorLaser => self.poner_color_laser(&c),
            Pedido::ColorDibujo(i) => {
                let Some(viejo) = self.aj.colores.get(i).cloned() else { return };
                self.aj.colores[i] = c.clone();
                self.aj.guardar();
                if self.color.eq_ignore_ascii_case(&viejo) {
                    self.elegir_color(&c);
                }
                self.pintar_barra();
                self.seguir_menu();
            }
            Pedido::Resaltador => {
                self.aj.color_resaltador = c;
                self.aj.guardar();
                self.actualizar_dibujo();
            }
            Pedido::Carpeta => {}
        }
        self.config_repintar();
    }
}
