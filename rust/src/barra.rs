//! La barra flotante y lo que sale de ella: el menú de color y grosor, el
//! globo con el nombre de cada botón y los avisos.
//!
//! Sigue el diseño del lienzo "PunteroDidactico: rediseño". Es siempre
//! oscura, porque así se distingue sobre cualquier diapositiva, clara u
//! oscura.
//!
//! Toda la barra es una sola imagen que se repinta cuando algo cambia (el
//! mouse pasa por un botón, cambia la herramienta o el color). Para que eso
//! sea instantáneo, las piezas que no cambian (el cuerpo con su sombra, cada
//! icono en cada color, los fondos de botón) se dibujan una vez y se guardan;
//! repintar es pegarlas. Los clics se reparten según la zona de cada botón.

use std::collections::HashMap;

use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::ajustes::Ajustes;
use crate::app::{App, T_GLOBO};
use crate::capa::Capa;
use crate::dibujo::{self as d, c, e, ef, pegar, rgba};
use crate::laser::{poner_zona, ZONA_BARRA, ZONA_MENU};
use crate::letras::{self, Letra, H, V};
use crate::win;

pub const CLASE_BARRA: &str = "PunteroDidacticoBarra";
pub const CLASE_MENU: &str = "PunteroDidacticoMenu";
pub const CLASE_CAPA: &str = "PunteroDidacticoCapa";

pub const HERRAMIENTAS: [&str; 7] = ["laser", "pen", "highlight", "rect", "arrow", "eraser", "zoom"];
const ORDEN: [&str; 17] = [
    "agarre", "laser", "pen", "highlight", "rect", "arrow", "eraser", "zoom", "sep", "modo", "color", "undo", "redo", "clear", "sep",
    "config", "ocultar",
];
const B_VIVO: &str = "#7EE2A8"; // el botón de modo cuando está en vivo
const SOMBRA: f32 = 14.0; // margen para la sombra, en pixeles de diseño

pub fn titulo(clave: &str) -> &'static str {
    match clave {
        "laser" => "Puntero láser",
        "pen" => "Marcador",
        "highlight" => "Resaltador",
        "rect" => "Rectángulo",
        "arrow" => "Flecha",
        "eraser" => "Borrador",
        "zoom" => "Lupa",
        "color" => "Color y grosor",
        "undo" => "Deshacer",
        "redo" => "Rehacer",
        "clear" => "Borrar todo",
        "config" => "Configuración",
        "ocultar" => "Esconder la barra",
        _ => "",
    }
}

fn atajo_de(clave: &str) -> Option<&'static str> {
    match clave {
        "laser" | "pen" | "highlight" | "rect" | "arrow" | "eraser" | "zoom" | "config" => {
            HERRAMIENTAS.iter().chain(["config"].iter()).find(|h| **h == clave).copied()
        }
        "ocultar" => Some("barra"),
        _ => None,
    }
}

fn tamanos(t: &str) -> (f32, f32) {
    match t {
        "pequeno" => (36.0, 18.0),
        "grande" => (52.0, 26.0),
        _ => (44.0, 22.0),
    }
}

/// Lo que ocupa la barra a lo largo, con botones de lado b.
fn largo_total(b: i32) -> i32 {
    let botones = ORDEN.iter().filter(|k| !matches!(**k, "agarre" | "sep" | "ocultar")).count() as i32;
    let seps = ORDEN.iter().filter(|k| **k == "sep").count() as i32;
    let ocultar = (b as f32 * 0.82) as i32;
    e(8.0) * 2 + e(1.0) + e(18.0) + e(9.0) * seps + e(4.0) * (ORDEN.len() as i32 - 1) + b * botones + ocultar
}

/// En pantallas bajas (un portátil de 1080 con escala de 150 %) la barra
/// entera no cabría: los botones se achican lo necesario.
fn que_quepa(b: i32, ic: i32, pantalla: i32) -> (i32, i32) {
    let mut n = b;
    while n > e(20.0) && largo_total(n) > pantalla - e(16.0) {
        n -= 1;
    }
    (n, ic * n / b)
}

type Caja = (i32, i32, i32, i32);

/// Lo que la barra necesita saber de la app para pintarse.
pub struct Estado<'a> {
    pub aj: &'a Ajustes,
    pub color: &'a str,
    pub herramienta: Option<&'a str>,
    pub hay_dibujo: bool,
    pub puede_deshacer: bool,
    pub puede_rehacer: bool,
    pub menu_abierto: bool,
}

// ----------------------------------------------------------------------
//  Globo
// ----------------------------------------------------------------------
/// Nombre de un botón con su atajo, al lado de la barra. No recibe clics.
pub struct Globo {
    pub capa: Capa,
}

impl Globo {
    pub fn mostrar(&mut self, texto: &str, atajo: Option<&str>, junto_a: Caja, lado: &str) {
        let im = d::imagen_globo(texto, atajo);
        let (w, h) = (im.width() as i32, im.height() as i32);
        let (x0, y0, x1, y1) = junto_a;
        let m = e(10.0);
        let (x, y) = match lado {
            "derecha" => (x0 - w + m - e(6.0), (y0 + y1) / 2 - h / 2),
            "izquierda" => (x1 - m + e(6.0), (y0 + y1) / 2 - h / 2),
            _ => ((x0 + x1) / 2 - w / 2, y1 - m + e(6.0)),
        };
        self.capa.pintar(&im, x, y, 255);
        self.capa.mostrar();
    }

    pub fn esconder(&mut self) {
        if self.capa.visible {
            self.capa.esconder();
        }
    }
}

// ----------------------------------------------------------------------
//  Barra
// ----------------------------------------------------------------------
pub struct Barra {
    pub capa: Capa,
    pub encima: Option<&'static str>,
    pub pulsado: Option<&'static str>,
    pub dentro: bool,
    pub arrastre: Option<(i32, i32, bool)>,
    pub pos: Option<(i32, i32)>,
    items: Vec<(&'static str, Caja)>,
    tam_img: (i32, i32),
    base: Option<((i32, i32), Pixmap)>,
    piezas: HashMap<String, Pixmap>,
    pub globo: Globo,
    pub menu: MenuColor,
    pub globo_para: Option<&'static str>,
}

impl Barra {
    pub fn nueva() -> Barra {
        Barra {
            capa: Capa::nueva(CLASE_BARRA, false),
            encima: None,
            pulsado: None,
            dentro: false,
            arrastre: None,
            pos: None,
            items: Vec::new(),
            tam_img: (0, 0),
            base: None,
            piezas: HashMap::new(),
            globo: Globo { capa: Capa::nueva(CLASE_CAPA, true) },
            menu: MenuColor::nuevo(),
            globo_para: None,
        }
    }

    fn vertical(aj: &Ajustes) -> bool {
        aj.lado() != "arriba"
    }

    fn medidas(aj: &Ajustes) -> (i32, i32) {
        let (b, ic) = tamanos(&aj.barra_tam);
        let (sw, sh) = win::pantalla();
        que_quepa(e(b), e(ic), if Barra::vertical(aj) { sh } else { sw })
    }

    /// Calcula la caja de cada botón dentro de la imagen.
    fn armar(&mut self, aj: &Ajustes) -> (i32, i32) {
        let (b, _) = Barra::medidas(aj);
        let (pad, hueco, sep, agarre) = (e(8.0), e(4.0), e(9.0), e(18.0));
        let m = e(SOMBRA);
        let vert = Barra::vertical(aj);
        let mut items = Vec::with_capacity(ORDEN.len());
        let mut pos = pad + e(1.0);
        for clave in ORDEN {
            let mut largo = match clave {
                "agarre" => agarre,
                "sep" => sep,
                _ => b,
            };
            if clave == "ocultar" {
                largo = (b as f32 * 0.82) as i32;
            }
            let caja = if vert {
                (m + pad, m + pos, m + pad + b, m + pos + largo)
            } else {
                (m + pos, m + pad, m + pos + largo, m + pad + b)
            };
            items.push((clave, caja));
            pos += largo + hueco;
        }
        let total = pos - hueco + pad;
        self.items = items;
        if vert {
            (b + pad * 2, total)
        } else {
            (total, b + pad * 2)
        }
    }

    fn pieza(&mut self, clave: String, hacer: impl FnOnce() -> Pixmap) -> &Pixmap {
        self.piezas.entry(clave).or_insert_with(hacer)
    }

    /// Olvida las piezas guardadas (cambió el tamaño o el lado).
    pub fn olvidar_piezas(&mut self) {
        self.base = None;
        self.piezas.clear();
    }

    pub fn imagen(&mut self, est: &Estado) -> Pixmap {
        let aj = est.aj;
        let (ancho, alto) = self.armar(aj);
        let (_, ic) = Barra::medidas(aj);
        let m = e(SOMBRA);
        let radio = e(16.0);
        if self.base.as_ref().map(|(t, _)| *t != (ancho, alto)).unwrap_or(true) {
            let cuerpo = d::redondo(ancho, alto, radio, Some(c(d::B_FONDO)), Some(c(d::B_BORDE)), e(1.0).max(1));
            self.base = Some(((ancho, alto), d::con_sombra(&cuerpo, m, radio, None, 110)));
        }
        let mut im = self.base.as_ref().unwrap().1.clone();
        let vert = Barra::vertical(aj);
        let lado = aj.lado().to_string();
        let items = self.items.clone();
        for (clave, (x0, y0, x1, y1)) in items {
            let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
            if clave == "agarre" {
                let r = ef(1.4) + 0.5;
                let punto = d::pintura(c(d::B_PUNTOS));
                for i in 0..3 {
                    for j in 0..2 {
                        let (px, py) = if vert {
                            (cx as f32 + (i - 1) as f32 * ef(6.0), cy as f32 + (j as f32 - 0.5) * ef(6.0))
                        } else {
                            (cx as f32 + (j as f32 - 0.5) * ef(6.0), cy as f32 + (i - 1) as f32 * ef(6.0))
                        };
                        if let Some(ruta) = tiny_skia::PathBuilder::from_circle(px + 0.5, py + 0.5, r) {
                            im.fill_path(&ruta, &punto, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
                        }
                    }
                }
                continue;
            }
            if clave == "sep" {
                let g = e(1.0).max(1);
                if vert {
                    d::linea_nitida(&mut im, x0 + e(4.0), cy, x1 - e(4.0), cy, g, c(d::B_BORDE));
                } else {
                    d::linea_nitida(&mut im, cx, y0 + e(4.0), cx, y1 - e(4.0), g, c(d::B_BORDE));
                }
                continue;
            }
            let activo = Some(clave) == est.herramienta || (clave == "color" && est.menu_abierto);
            let apagado = match clave {
                "undo" => !est.puede_deshacer,
                "redo" => !est.puede_rehacer,
                "clear" => !est.hay_dibujo,
                _ => false,
            };
            let fondo = if activo && clave != "color" {
                Some(d::B_ACTIVO)
            } else if (Some(clave) == self.encima && !apagado) || (clave == "color" && activo) {
                Some(d::B_ENCIMA)
            } else {
                None
            };
            if let Some(f) = fondo {
                let (w, h) = (x1 - x0, y1 - y0);
                let p = self.pieza(format!("fondo{w}x{h}{f}"), || d::redondo(w, h, e(10.0), Some(c(f)), None, 0)).clone();
                pegar(&mut im, &p, x0, y0);
            }
            if clave == "color" {
                let diam = (ic as f32 * 1.05) as i32;
                let hueco = if activo || Some(clave) == self.encima { d::B_ENCIMA } else { d::B_FONDO };
                let capas = [
                    d::circulo(diam + e(7.0), c(d::B_GRIS), None, 0),
                    d::circulo(diam + e(4.0), c(hueco), None, 0),
                    d::circulo(diam, c(est.color), None, 0),
                ];
                for capa in capas.iter() {
                    pegar(&mut im, capa, cx - capa.width() as i32 / 2, cy - capa.height() as i32 / 2);
                }
                continue;
            }
            let nombre = match clave {
                "ocultar" => format!("ocultar_{lado}"),
                "modo" if aj.dibujo_en_vivo => "modo_vivo".to_string(),
                "modo" => "modo_quieta".to_string(),
                _ => clave.to_string(),
            };
            let mut tinta = if activo { "#FFFFFF" } else if apagado { d::B_APAGADO } else { d::B_TINTA };
            if clave == "ocultar" {
                tinta = d::B_GRIS;
            } else if clave == "modo" && aj.dibujo_en_vivo {
                tinta = B_VIVO;
            }
            let tam = if clave == "ocultar" { (ic as f32 * 0.9) as i32 } else { ic };
            let p = self.pieza(format!("ic{nombre}{tam}{tinta}"), || d::dibujar_icono(&nombre, tam, tinta, 1.8)).clone();
            pegar(&mut im, &p, cx - tam / 2, cy - tam / 2);
        }
        self.tam_img = (im.width() as i32, im.height() as i32);
        im
    }

    pub fn pintar(&mut self, est: &Estado) {
        if !self.capa.visible {
            return;
        }
        let im = self.imagen(est);
        let (x, y) = self.posicion(est.aj, (im.width() as i32, im.height() as i32));
        let op = self.opacidad(est.aj, est.menu_abierto);
        self.capa.pintar(&im, x, y, op);
        self.anotar_zona();
    }

    pub fn opacidad(&self, aj: &Ajustes, menu_abierto: bool) -> u8 {
        if !aj.barra_transparente || self.dentro || menu_abierto || self.arrastre.is_some() {
            255
        } else {
            215
        }
    }

    pub fn posicion(&mut self, aj: &Ajustes, tam: (i32, i32)) -> (i32, i32) {
        let (w, h) = tam;
        let (sw, sh) = win::pantalla();
        let m = e(SOMBRA);
        if self.pos.is_none() {
            self.pos = Some(match aj.barra_pos {
                Some(p) => p,
                None => match aj.lado() {
                    "derecha" => (sw - w + m - e(16.0), (sh - h) / 2),
                    "izquierda" => (-m + e(16.0), (sh - h) / 2),
                    _ => ((sw - w) / 2, -m + e(10.0)),
                },
            });
        }
        let (x, y) = self.pos.unwrap();
        // Que siempre quede al menos un pedazo dentro de la pantalla.
        let x = x.min(sw - w + m).max(-m);
        let y = y.min(sh - h + m).max(-m);
        self.pos = Some((x, y));
        (x, y)
    }

    pub fn visible(&self) -> bool {
        self.capa.visible
    }

    /// (x0, y0, x1, y1) del cuerpo de la barra, sin la sombra.
    pub fn caja_en_pantalla(&self) -> Option<Caja> {
        if !self.capa.visible || self.tam_img.0 == 0 {
            return None;
        }
        let (x, y) = self.pos?;
        let m = e(SOMBRA);
        let (w, h) = self.tam_img;
        Some((x + m, y + m, x + w - m, y + h - m))
    }

    pub fn anotar_zona(&self) {
        poner_zona(ZONA_BARRA, self.caja_en_pantalla());
    }

    pub fn clave_en(&self, x: i32, y: i32) -> Option<&'static str> {
        self.items
            .iter()
            .find(|(k, (x0, y0, x1, y1))| *k != "sep" && *x0 <= x && x < *x1 && *y0 <= y && y < *y1)
            .map(|(k, _)| *k)
    }

    /// Caja de un botón en coordenadas de pantalla.
    pub fn caja_de(&self, clave: &str) -> Caja {
        let (x, y) = self.pos.unwrap_or((0, 0));
        let (x0, y0, x1, y1) = self.items.iter().find(|(k, _)| *k == clave).map(|(_, c)| *c).unwrap_or((0, 0, 0, 0));
        (x + x0, y + y0, x + x1, y + y1)
    }
}

// ----------------------------------------------------------------------
//  Menú de color y grosor
// ----------------------------------------------------------------------
/// Los seis colores y el grosor, al lado del botón de color.
pub struct MenuColor {
    pub capa: Capa,
    pub abierto: bool,
    zonas: Vec<(String, Caja)>,
    pista: Option<(i32, i32, i32, i32)>,
    pub arrastrando: bool,
}

const MENU_ANCHO: f32 = 264.0;

impl MenuColor {
    fn nuevo() -> MenuColor {
        MenuColor { capa: Capa::nueva(CLASE_MENU, false), abierto: false, zonas: Vec::new(), pista: None, arrastrando: false }
    }

    pub fn caja_en_pantalla(&self) -> Option<Caja> {
        if !self.abierto {
            return None;
        }
        let m = e(12.0);
        let (x0, y0, x1, y1) = self.capa.caja();
        Some((x0 + m, y0 + m, x1 - m, y1 - m))
    }

    pub fn imagen(&mut self, aj: &Ajustes, color: &str, grosor: i32) -> Pixmap {
        let ancho = e(MENU_ANCHO);
        let pad = e(16.0);
        let f = ef(13.0);
        let tam = e(30.0);
        let hueco = (ancho - pad * 2 - tam * 6) / 5;
        let mut y = e(14.0);
        let alto = e(178.0);
        let mut cuerpo = d::redondo(ancho, alto, e(12.0), Some(c(d::B_FONDO)), Some(c(d::B_BORDE)), e(1.0).max(1));
        letras::escribir(&mut cuerpo.as_mut(), pad as f32, y as f32, "Color", Letra::Ui, f, c(d::B_GRIS), H::Izq, V::Arriba);
        y += e(24.0);
        self.zonas.clear();
        for (i, col) in aj.colores.iter().enumerate() {
            let x = pad + i as i32 * (tam + hueco);
            if col.eq_ignore_ascii_case(color) {
                pegar(&mut cuerpo, &d::circulo(tam + e(8.0), c("#7FB0FF"), None, 0), x - e(4.0), y - e(4.0));
                pegar(&mut cuerpo, &d::circulo(tam + e(4.0), c(d::B_FONDO), None, 0), x - e(2.0), y - e(2.0));
            }
            let punto = d::circulo(tam, c(col), Some(rgba("#FFFFFF", 50)), e(1.0).max(1));
            pegar(&mut cuerpo, &punto, x, y);
            self.zonas.push((col.clone(), (x - e(3.0), y - e(3.0), x + tam + e(3.0), y + tam + e(3.0))));
        }
        y += tam + e(18.0);
        letras::escribir(&mut cuerpo.as_mut(), pad as f32, y as f32, "Grosor", Letra::Ui, f, c(d::B_GRIS), H::Izq, V::Arriba);
        let g = format!("{grosor} px");
        letras::escribir(&mut cuerpo.as_mut(), (ancho - pad) as f32, y as f32, &g, Letra::Ui, f, c(d::B_TINTA), H::Der, V::Arriba);
        y += e(30.0);
        let (x0, x1) = (pad + e(14.0), ancho - pad - e(22.0));
        let t = (grosor - 1) as f32 / 19.0;
        let gris = d::pintura(c(d::B_GRIS));
        let id = tiny_skia::Transform::identity();
        let r1 = ef(2.0);
        if let Some(o) = tiny_skia::Rect::from_ltrb(pad as f32, y as f32 - r1, pad as f32 + r1 * 2.0, y as f32 + r1) {
            if let Some(ruta) = tiny_skia::PathBuilder::from_oval(o) {
                cuerpo.fill_path(&ruta, &gris, tiny_skia::FillRule::Winding, id, None);
            }
        }
        let r2 = ef(7.0);
        if let Some(o) = tiny_skia::Rect::from_ltrb((ancho - pad) as f32 - r2 * 2.0, y as f32 - r2, (ancho - pad) as f32, y as f32 + r2) {
            if let Some(ruta) = tiny_skia::PathBuilder::from_oval(o) {
                cuerpo.fill_path(&ruta, &gris, tiny_skia::FillRule::Winding, id, None);
            }
        }
        let pista = |xa: i32, xb: i32, col: &str, pm: &mut Pixmap| {
            if let Some(ruta) = d::ruta_redonda(xa as f32, (y - e(2.0)) as f32, (xb - xa).max(1) as f32, ef(4.0), ef(2.0)) {
                pm.fill_path(&ruta, &d::pintura(c(col)), tiny_skia::FillRule::Winding, id, None);
            }
        };
        pista(x0, x1, "#2A3140", &mut cuerpo);
        let xm = x0 + ((x1 - x0) as f32 * t) as i32;
        pista(x0, xm, d::B_ACTIVO, &mut cuerpo);
        pegar(&mut cuerpo, &d::circulo(e(16.0), c(d::B_TINTA_FUERTE), None, 0), xm - e(8.0), y - e(8.0));
        self.pista = Some((x0, x1, y - e(12.0), y + e(12.0)));
        y += e(22.0);
        letras::escribir(
            &mut cuerpo.as_mut(),
            pad as f32,
            y as f32,
            "La estela y el borrador usan el mismo grosor.",
            Letra::Ui,
            ef(12.0),
            c(d::B_GRIS),
            H::Izq,
            V::Arriba,
        );
        d::con_sombra(&cuerpo, e(12.0), e(12.0), Some(e(4.0)), 120)
    }

    /// Pinta el menú al lado del botón de color, hacia el centro de la pantalla.
    pub fn pintar(&mut self, aj: &Ajustes, color: &str, grosor: i32, boton: Caja) {
        let im = self.imagen(aj, color, grosor);
        let (bx0, by0, bx1, by1) = boton;
        let (w, h) = (im.width() as i32, im.height() as i32);
        let sep = e(10.0);
        let m = e(12.0);
        let (x, y) = match aj.lado() {
            "derecha" => (bx0 - e(SOMBRA) - w + m - sep, (by0 + by1) / 2 - h / 2),
            "izquierda" => (bx1 + e(SOMBRA) - m + sep, (by0 + by1) / 2 - h / 2),
            _ => ((bx0 + bx1) / 2 - w / 2, by1 + e(SOMBRA) - m + sep),
        };
        let (sw, sh) = win::pantalla();
        let x = x.min(sw - w + m).max(-m);
        let y = y.min(sh - h + m).max(-m);
        self.capa.pintar(&im, x, y, 255);
        poner_zona(ZONA_MENU, self.caja_en_pantalla());
    }

    /// Qué hay bajo el mouse (en coordenadas de la imagen).
    pub fn color_en(&self, x: i32, y: i32) -> Option<String> {
        let m = e(12.0);
        let (x, y) = (x - m, y - m);
        self.zonas.iter().find(|(_, (x0, y0, x1, y1))| *x0 <= x && x < *x1 && *y0 <= y && y < *y1).map(|(c, _)| c.clone())
    }

    pub fn en_pista(&self, x: i32, y: i32) -> bool {
        let m = e(12.0);
        let (x, y) = (x - m, y - m);
        self.pista.map(|(x0, x1, y0, y1)| x0 - e(10.0) <= x && x <= x1 + e(10.0) && y0 <= y && y <= y1).unwrap_or(false)
    }

    pub fn grosor_en(&self, x: i32) -> Option<i32> {
        let m = e(12.0);
        let (x0, x1, _, _) = self.pista?;
        let t = ((x - m - x0) as f32 / (x1 - x0).max(1) as f32).clamp(0.0, 1.0);
        Some(1 + (t * 19.0).round_ties_even() as i32)
    }
}

// ----------------------------------------------------------------------
//  Lo que hace la app con la barra y el menú
// ----------------------------------------------------------------------
impl App {
    pub fn pintar_barra(&mut self) {
        let est = Estado {
            aj: &self.aj,
            color: &self.color,
            herramienta: self.herramienta_activa(),
            hay_dibujo: self.dibujo_abierto(),
            puede_deshacer: self.dibujo.as_ref().is_some_and(|a| a.puede_deshacer()),
            puede_rehacer: self.dibujo.as_ref().is_some_and(|a| a.puede_rehacer()),
            menu_abierto: self.barra.menu.abierto,
        };
        self.barra.pintar(&est);
    }

    pub fn mostrar_barra(&mut self) {
        // Se pinta antes de mostrarla, para que no salga un cuadro vacío.
        self.barra.capa.visible = true;
        self.pintar_barra();
        self.barra.capa.mostrar();
    }

    pub fn esconder_barra(&mut self) {
        self.cerrar_menu();
        self.barra.globo.esconder();
        self.barra.capa.esconder();
        self.barra.dentro = false;
        self.barra.encima = None;
        self.barra.anotar_zona();
    }

    pub fn abrir_menu(&mut self) {
        self.barra.menu.abierto = true;
        self.pintar_menu();
        self.barra.menu.capa.mostrar();
    }

    pub fn cerrar_menu(&mut self) {
        if self.barra.menu.abierto {
            self.barra.menu.abierto = false;
            self.barra.menu.capa.esconder();
            poner_zona(ZONA_MENU, None);
        }
    }

    pub fn pintar_menu(&mut self) {
        let boton = self.barra.caja_de("color");
        self.barra.menu.pintar(&self.aj, &self.color, self.grosor, boton);
    }

    /// El menú sigue a la barra o se repinta tras un cambio.
    pub fn seguir_menu(&mut self) {
        if self.barra.menu.abierto {
            self.pintar_menu();
        }
    }

    pub fn barra_al_frente(&mut self) {
        if self.barra.visible() {
            self.barra.capa.encima_de_todo();
            if self.barra.menu.abierto {
                self.barra.menu.capa.encima_de_todo();
            }
        }
    }

    /// Tras cambiar el lado o el tamaño: vuelve a su sitio por defecto.
    pub fn recolocar_barra(&mut self) {
        self.barra.pos = None;
        self.aj.barra_pos = None;
        self.barra.olvidar_piezas();
        self.pintar_barra();
        self.seguir_menu();
    }

    fn programar_globo(&mut self, clave: Option<&'static str>) {
        unsafe {
            KillTimer(self.principal, T_GLOBO);
        }
        self.barra.globo_para = None;
        self.barra.globo.esconder();
        if let Some(k) = clave {
            if k != "agarre" && !self.barra.menu.abierto {
                self.barra.globo_para = Some(k);
                unsafe {
                    SetTimer(self.principal, T_GLOBO, 450, None);
                }
            }
        }
    }

    pub fn mostrar_globo(&mut self) {
        unsafe {
            KillTimer(self.principal, T_GLOBO);
        }
        let Some(clave) = self.barra.globo_para.take() else { return };
        if Some(clave) != self.barra.encima || !self.barra.visible() {
            return;
        }
        let junto = self.barra.caja_de(clave);
        let atajo = atajo_de(clave).map(|a| self.aj.atajo(a).to_string()).filter(|s| !s.is_empty());
        let lado = self.aj.lado().to_string();
        let texto = match clave {
            "modo" if self.aj.dibujo_en_vivo => "Al dibujar: en vivo",
            "modo" => "Al dibujar: pantalla quieta",
            _ => titulo(clave),
        };
        self.barra.globo.mostrar(texto, atajo.as_deref(), junto, &lado);
    }

    pub fn barra_msg(&mut self, msg: u32, _w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_MOUSEMOVE => {
                if !self.barra.dentro {
                    self.barra.dentro = true;
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.barra.capa.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        TrackMouseEvent(&mut t);
                    }
                    self.pintar_barra();
                }
                if let Some((dx, dy, _)) = self.barra.arrastre {
                    let (sx, sy) = win::raton();
                    self.barra.arrastre = Some((dx, dy, true));
                    let (sw, sh) = win::pantalla();
                    let (w, h) = self.barra.tam_img;
                    let m = e(SOMBRA);
                    let nx = (sx - dx).min(sw - w + m).max(-m);
                    let ny = (sy - dy).min(sh - h + m).max(-m);
                    self.barra.pos = Some((nx, ny));
                    self.barra.capa.mover(nx, ny);
                    self.barra.anotar_zona();
                    self.seguir_menu();
                    return Some(0);
                }
                let (x, y) = win::xy(l);
                let clave = self.barra.clave_en(x, y);
                if clave != self.barra.encima {
                    self.barra.encima = clave;
                    self.pintar_barra();
                    self.programar_globo(clave);
                }
                Some(0)
            }
            WM_MOUSELEAVE => {
                self.barra.dentro = false;
                self.barra.encima = None;
                self.programar_globo(None);
                self.pintar_barra();
                Some(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = win::xy(l);
                let clave = self.barra.clave_en(x, y);
                self.barra.globo.esconder();
                if clave.is_none() || clave == Some("agarre") {
                    let (sx, sy) = win::raton();
                    let (px, py) = self.barra.pos.unwrap_or((0, 0));
                    self.barra.arrastre = Some((sx - px, sy - py, false));
                }
                self.barra.pulsado = clave;
                unsafe {
                    SetCapture(self.barra.capa.hwnd);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let habia = self.barra.arrastre.is_some() || self.barra.pulsado.is_some();
                if habia {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if let Some((_, _, movio)) = self.barra.arrastre.take() {
                    self.barra.pulsado = None;
                    if movio {
                        self.aj.barra_pos = self.barra.pos;
                        self.aj.guardar();
                    }
                    self.pintar_barra();
                    return Some(0);
                }
                let (x, y) = win::xy(l);
                let clave = self.barra.clave_en(x, y);
                if clave.is_some() && clave == self.barra.pulsado {
                    self.accion_barra(clave.unwrap());
                }
                self.barra.pulsado = None;
                Some(0)
            }
            WM_CAPTURECHANGED => {
                if let Some((_, _, movio)) = self.barra.arrastre.take() {
                    if movio {
                        self.aj.barra_pos = self.barra.pos;
                        self.aj.guardar();
                    }
                    self.pintar_barra();
                }
                self.barra.pulsado = None;
                Some(0)
            }
            _ => None,
        }
    }

    fn accion_barra(&mut self, clave: &str) {
        if HERRAMIENTAS.contains(&clave) {
            self.cerrar_menu();
            self.manejar(clave);
        } else {
            match clave {
                "color" => {
                    if self.barra.menu.abierto {
                        self.cerrar_menu();
                    } else {
                        self.abrir_menu();
                    }
                }
                "modo" => {
                    self.poner_en_vivo(!self.aj.dibujo_en_vivo);
                    // El globo dice de una vez cómo quedó.
                    self.barra.globo_para = Some("modo");
                    self.mostrar_globo();
                }
                "undo" => self.deshacer(),
                "redo" => self.rehacer(),
                "clear" => self.borrar_todo(),
                "config" => {
                    self.cerrar_menu();
                    self.manejar("config");
                }
                "ocultar" => self.manejar("barra"),
                _ => {}
            }
        }
        self.pintar_barra();
    }

    pub fn menu_msg(&mut self, msg: u32, _w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_LBUTTONDOWN => {
                let (x, y) = win::xy(l);
                if let Some(col) = self.barra.menu.color_en(x, y) {
                    self.elegir_color(&col);
                    self.pintar_menu();
                    self.pintar_barra();
                    return Some(0);
                }
                if self.barra.menu.en_pista(x, y) {
                    self.barra.menu.arrastrando = true;
                    unsafe {
                        SetCapture(self.barra.menu.capa.hwnd);
                    }
                    self.menu_mover(x);
                }
                Some(0)
            }
            WM_MOUSEMOVE => {
                if self.barra.menu.arrastrando {
                    self.menu_mover(win::xy(l).0);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                if self.barra.menu.arrastrando {
                    self.barra.menu.arrastrando = false;
                    unsafe {
                        ReleaseCapture();
                    }
                }
                Some(0)
            }
            WM_CAPTURECHANGED => {
                self.barra.menu.arrastrando = false;
                Some(0)
            }
            _ => None,
        }
    }

    fn menu_mover(&mut self, x: i32) {
        if let Some(g) = self.barra.menu.grosor_en(x) {
            if g != self.grosor {
                self.elegir_grosor(g);
                self.pintar_menu();
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_barra_cabe_en_pantallas_bajas() {
        let mut aj = Ajustes::de_fabrica();
        let mut barra = Barra::nueva();
        for lado in ["derecha", "arriba"] {
            aj.barra_lado = lado.into();
            let (w, h) = barra.armar(&aj);
            assert_eq!(w.max(h), largo_total(Barra::medidas(&aj).0), "la cuenta es la de la barra de verdad");
        }
        for tam in ["pequeno", "normal", "grande"] {
            let (b, ic) = tamanos(tam);
            let (b, ic) = (e(b), e(ic));
            assert_eq!(que_quepa(b, ic, 5000), (b, ic), "si hay espacio no cambia");
            for alto in [e(1080.0), e(768.0), e(720.0), e(600.0)] {
                let (n, i) = que_quepa(b, ic, alto);
                assert!(largo_total(n) <= alto, "{tam} en {alto}: {}", largo_total(n));
                assert!(n >= e(28.0) && i >= e(12.0), "{tam} en {alto}: quedó de {n} e icono de {i}");
            }
        }
    }
}
