//! Piezas para dibujar la ventana de Configuración: los colores de los
//! temas claro y oscuro, las letras y los controles (botón, segmentado,
//! interruptor, deslizador, muestra de color, teclas).
//!
//! Es el mismo diseño de piezas_interfaz.py (copia de las piezas de MinerU),
//! con las mismas medidas: se escriben en pixeles de diseño (al 100 %) y e()
//! las pasa a pixeles reales. Todo se dibuja con bordes suaves sobre una
//! imagen que luego se pone en la ventana.

use std::ptr::null_mut;

use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Pixmap, Rect, Stroke, Transform};
use windows_sys::Win32::Foundation::HWND;

use crate::dibujo as d;
use crate::letras::{self, Letra, H, V};
use crate::win;

/// De pixeles de diseño a pixeles reales, como S() de la ventana vieja.
///
/// No es igual a dibujo::e(): Tk daba la escala apenas por encima de la real
/// (1,7500001 en vez de 1,75), así que lo que cae justo en medio pixel
/// siempre subía (14 a 175 % daba 25 y no 24). Con este redondeo la ventana
/// queda con las mismas medidas de antes.
pub fn e(n: f32) -> i32 {
    (n * d::escala()).round() as i32
}

pub fn ef(n: f32) -> f32 {
    e(n) as f32
}

// ----------------------------------------------------------------------
//  Colores
// ----------------------------------------------------------------------
pub struct Paleta {
    pub oscuro: bool,
    pub fondo: &'static str,
    pub panel: &'static str,
    pub sup: &'static str,
    pub boton: &'static str,
    pub boton_h: &'static str,
    pub seg: &'static str,
    pub tinta: &'static str,
    pub tinta2: &'static str,
    pub gris: &'static str,
    pub linea: &'static str,
    pub linea2: &'static str,
    pub borde: &'static str,
    pub acento: &'static str,
    pub acento_h: &'static str,
    pub acento_t: &'static str,
    pub selec: &'static str,
    pub encima: &'static str,
    pub pista: &'static str,
    pub rojo_t: &'static str,
    pub ambar: &'static str,
    pub ambar_t: &'static str,
    pub signo: &'static str,
    pub punteado: &'static str,
}

pub static CLARO: Paleta = Paleta {
    oscuro: false,
    fondo: "#EEF0F3",
    panel: "#F7F8FA",
    sup: "#FFFFFF",
    boton: "#FFFFFF",
    boton_h: "#F1F3F6",
    seg: "#FFFFFF",
    tinta: "#1B2130",
    tinta2: "#3F4A5C",
    gris: "#556070",
    linea: "#D9DEE6",
    linea2: "#E8EBF0",
    borde: "#C5CCD8",
    acento: "#2A63D4",
    acento_h: "#2456BC",
    acento_t: "#2A63D4",
    selec: "#E3EBFA",
    encima: "#ECEFF3",
    pista: "#DDE2EA",
    rojo_t: "#9C1F18",
    ambar: "#8A5A00",
    ambar_t: "#6E4700",
    signo: "#FFFFFF",
    punteado: "#B3BDCC",
};

pub static OSCURO: Paleta = Paleta {
    oscuro: true,
    fondo: "#13161D",
    panel: "#191D26",
    sup: "#1E222C",
    boton: "#262C38",
    boton_h: "#2F3644",
    seg: "#3A4356",
    tinta: "#E8ECF4",
    tinta2: "#C5CCDA",
    gris: "#98A3B7",
    linea: "#2C3341",
    linea2: "#252B37",
    borde: "#3B4457",
    acento: "#2F6BE0",
    acento_h: "#3D7BEA",
    acento_t: "#7FB0FF",
    selec: "#27324B",
    encima: "#212734",
    pista: "#2A3140",
    rojo_t: "#FF8F85",
    ambar: "#D9A02B",
    ambar_t: "#F0C465",
    signo: "#1B2130",
    punteado: "#3F485C",
};

/// El tema que Windows tiene puesto para las aplicaciones.
pub fn tema_de_windows() -> &'static str {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let ruta = win::w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let nombre = win::w("AppsUseLightTheme");
    let mut v: u32 = 1;
    let mut n: u32 = 4;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ruta.as_ptr(),
            nombre.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut v as *mut u32 as *mut _,
            &mut n,
        )
    };
    if r == 0 && v == 0 {
        "oscuro"
    } else {
        "claro"
    }
}

/// "windows" se vuelve el tema que Windows tenga puesto.
pub fn paleta(tema: &str) -> &'static Paleta {
    let t = if tema == "windows" { tema_de_windows() } else { tema };
    if t == "oscuro" {
        &OSCURO
    } else {
        &CLARO
    }
}

/// Pone clara u oscura la barra de título de Windows.
pub fn barra_de_titulo(h: HWND, oscura: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let v: i32 = oscura as i32;
    for atributo in [20u32, 19] {
        // 20 en Windows 11 y 10 reciente; 19 en el 10 viejo.
        let r = unsafe { DwmSetWindowAttribute(h, atributo, &v as *const i32 as *const _, 4) };
        if r == 0 {
            break;
        }
    }
}

// ----------------------------------------------------------------------
//  Letras
// ----------------------------------------------------------------------
/// Una letra con su tamaño en pixeles reales.
pub type Fuente = (Letra, f32);

/// Letra de la interfaz (Source Sans 3). px es el tamaño del diseño.
pub fn fuente(px: f32, semi: bool) -> Fuente {
    (if semi { Letra::SourceSemi } else { Letra::Source }, e(px) as f32)
}

pub fn mono(px: f32) -> Fuente {
    (Letra::Mono, e(px) as f32)
}

/// Alto de un renglón (el de la letra en Tk) y dónde va la base.
pub fn renglon(f: Fuente) -> (i32, i32) {
    let (asc, desc) = letras::metricas_windows(f.0, f.1);
    ((asc - desc) as i32, asc as i32)
}

/// Alto de una etiqueta de una línea de Tk: el renglón más 3 pixeles arriba
/// y 3 abajo (2 de borde y 1 de margen). El texto empieza 3 más abajo.
pub fn etiqueta(f: Fuente) -> i32 {
    renglon(f).0 + 6
}

pub fn medir(f: Fuente, texto: &str) -> i32 {
    letras::medir(f.0, f.1, texto).ceil() as i32
}

/// Parte el texto en renglones que quepan en `ancho`.
pub fn partir(texto: &str, f: Fuente, ancho: i32) -> Vec<String> {
    let mut lineas = Vec::new();
    let mut actual = String::new();
    for palabra in texto.split(' ') {
        let prueba = if actual.is_empty() { palabra.to_string() } else { format!("{actual} {palabra}") };
        if actual.is_empty() || medir(f, &prueba) <= ancho {
            actual = prueba;
        } else {
            lineas.push(std::mem::take(&mut actual));
            actual = palabra.to_string();
        }
    }
    if !actual.is_empty() {
        lineas.push(actual);
    }
    lineas
}

/// Grosor de una línea fina, en pixeles reales.
pub fn lpx() -> i32 {
    e(1.0).max(1)
}

// ----------------------------------------------------------------------
//  Controles
// ----------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq)]
pub enum Estilo {
    Primario,
    Secundario,
    Enlace,
}

pub type Caja = (i32, i32, i32, i32);

pub struct Pintor<'a> {
    pub pm: &'a mut Pixmap,
    pub p: &'static Paleta,
}

impl Pintor<'_> {
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: &str) {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            self.pm.fill_rect(r, &d::pintura(d::c(col)), Transform::identity(), None);
        }
    }

    /// Rectángulo de esquinas redondas; el borde va por dentro.
    pub fn redondo(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, relleno: Option<&str>, borde: Option<&str>, g: i32) {
        let (xf, yf, wf, hf, rf, gf) = (x as f32, y as f32, w as f32, h as f32, r as f32, g as f32);
        let Some(fuera) = d::ruta_redonda(xf, yf, wf, hf, rf) else { return };
        let dentro = if wf > 2.0 * gf && hf > 2.0 * gf {
            d::ruta_redonda(xf + gf, yf + gf, wf - 2.0 * gf, hf - 2.0 * gf, (rf - gf).max(0.0))
        } else {
            None
        };
        let t = Transform::identity();
        match (relleno, borde) {
            (Some(f), Some(b)) => {
                self.pm.fill_path(&fuera, &d::pintura(d::c(b)), FillRule::Winding, t, None);
                if let Some(di) = &dentro {
                    self.pm.fill_path(di, &d::pintura(d::c(f)), FillRule::Winding, t, None);
                }
            }
            (Some(f), None) => self.pm.fill_path(&fuera, &d::pintura(d::c(f)), FillRule::Winding, t, None),
            (None, Some(b)) => {
                let mut pb = PathBuilder::new();
                pb.push_path(&fuera);
                if let Some(di) = &dentro {
                    pb.push_path(di);
                }
                if let Some(anillo) = pb.finish() {
                    self.pm.fill_path(&anillo, &d::pintura(d::c(b)), FillRule::EvenOdd, t, None);
                }
            }
            (None, None) => {}
        }
    }

    /// Escribe un renglón con su parte de arriba en `arriba`. Devuelve el ancho.
    pub fn texto(&mut self, x: i32, arriba: i32, texto: &str, f: Fuente, col: &str, h: H) -> i32 {
        let (_, base) = renglon(f);
        letras::escribir(&mut self.pm.as_mut(), x as f32, (arriba + base) as f32, texto, f.0, f.1, d::c(col), h, V::Base)
            as i32
    }

    /// Escribe un renglón centrado en alto en `cy`.
    pub fn texto_medio(&mut self, x: i32, cy: i32, texto: &str, f: Fuente, col: &str, h: H) -> i32 {
        let (alto, _) = renglon(f);
        self.texto(x, cy - alto / 2, texto, f, col, h)
    }

    pub fn icono(&mut self, nombre: &str, x: i32, y: i32, px: i32, col: &str) {
        let im = d::dibujar_icono(nombre, px, col, 1.8);
        d::pegar(self.pm, &im, x, y);
    }

    /// El triángulo de aviso (ámbar con signo de admiración), de lado px.
    pub fn icono_aviso(&mut self, x: i32, y: i32, px: i32) {
        let k = px as f32 / 18.0;
        let (xf, yf) = (x as f32, y as f32);
        let mut pb = PathBuilder::new();
        pb.move_to(xf + 9.0 * k, yf + 1.6 * k);
        pb.line_to(xf + 16.8 * k, yf + 15.4 * k);
        pb.line_to(xf + 1.2 * k, yf + 15.4 * k);
        pb.close();
        let t = Transform::identity();
        if let Some(r) = pb.finish() {
            self.pm.fill_path(&r, &d::pintura(d::c(self.p.ambar)), FillRule::Winding, t, None);
        }
        let mut l = PathBuilder::new();
        l.move_to(xf + 9.0 * k, yf + 6.8 * k);
        l.line_to(xf + 9.0 * k, yf + 10.6 * k);
        let s = Stroke { width: 1.8 * k, line_cap: LineCap::Round, ..Stroke::default() };
        if let Some(r) = l.finish() {
            self.pm.stroke_path(&r, &d::pintura(d::c(self.p.signo)), &s, t, None);
        }
        if let Some(r) = PathBuilder::from_circle(xf + 9.0 * k, yf + 13.0 * k, k) {
            self.pm.fill_path(&r, &d::pintura(d::c(self.p.signo)), FillRule::Winding, t, None);
        }
    }

    /// Ancho de un botón.
    pub fn ancho_boton(texto: &str, estilo: Estilo, alto: f32, tam: f32, margen: Option<f32>) -> i32 {
        let f = fuente(tam, estilo == Estilo::Primario);
        let alto = e(alto);
        let m = match (margen, estilo) {
            (Some(m), _) => e(m),
            (None, Estilo::Enlace) => 0,
            _ => {
                if alto <= e(34.0) {
                    e(12.0)
                } else {
                    e(18.0)
                }
            }
        };
        (m * 2 + medir(f, texto)).max(1)
    }

    /// Botón de esquinas redondas en (x, y). Devuelve su ancho.
    #[allow(clippy::too_many_arguments)]
    pub fn boton(&mut self, x: i32, y: i32, texto: &str, estilo: Estilo, alto: f32, tam: f32, margen: Option<f32>, encima: bool) -> i32 {
        let p = self.p;
        let w = Pintor::ancho_boton(texto, estilo, alto, tam, margen);
        let m = (w - medir(fuente(tam, estilo == Estilo::Primario), texto)) / 2;
        let alto = e(alto);
        let (relleno, borde, tinta) = match estilo {
            Estilo::Primario => (Some(if encima { p.acento_h } else { p.acento }), None, "#FFFFFF"),
            Estilo::Secundario => (Some(if encima { p.boton_h } else { p.boton }), Some(p.borde), p.tinta),
            Estilo::Enlace => (None, None, if encima { p.tinta } else { p.acento_t }),
        };
        if relleno.is_some() || borde.is_some() {
            self.redondo(x, y, w, alto, e(6.0), relleno, borde, lpx());
        }
        self.texto_medio(x + m, y + alto / 2, texto, fuente(tam, estilo == Estilo::Primario), tinta, H::Izq);
        w
    }

    /// Opciones excluyentes en una sola pieza. Devuelve el ancho total y
    /// dónde empieza y termina cada opción.
    pub fn segmentado(&mut self, x: i32, y: i32, opciones: &[&str], elegida: usize) -> (i32, Vec<(i32, i32)>) {
        let p = self.p;
        let anchos: Vec<i32> = opciones.iter().map(|t| medir(fuente(14.0, true), t) + e(26.0)).collect();
        let pad = e(2.0);
        let w: i32 = anchos.iter().sum::<i32>() + pad * 2;
        let alto = e(32.0);
        self.redondo(x, y, w, alto, e(6.0), Some(p.pista), None, 0);
        let mut cx = x + pad;
        let mut zonas = Vec::new();
        for (i, (t, a)) in opciones.iter().zip(anchos.iter()).enumerate() {
            let el = i == elegida;
            if el {
                self.redondo(cx, y + pad, *a, alto - pad * 2, e(4.0), Some(p.seg), None, 0);
            }
            self.texto_medio(cx + a / 2, y + alto / 2, t, fuente(14.0, el), if el { p.tinta } else { p.tinta2 }, H::Centro);
            zonas.push((cx, cx + a));
            cx += a;
        }
        (w, zonas)
    }

    /// Interruptor de prendido y apagado (40 x 22).
    pub fn interruptor(&mut self, x: i32, y: i32, valor: bool) {
        let p = self.p;
        self.redondo(x, y, e(40.0), e(22.0), e(11.0), Some(if valor { p.acento } else { p.punteado }), None, 0);
        let bx = if valor { e(21.0) } else { e(3.0) };
        self.redondo(x + bx, y + e(3.0), e(16.0), e(16.0), e(8.0), Some("#FFFFFF"), None, 0);
    }

    /// Deslizador de ancho `ancho` (pixeles reales) con el valor en t (0 a
    /// 1). Devuelve los extremos de la pista, para saber el valor de un clic.
    pub fn deslizador(&mut self, x: i32, y: i32, ancho: i32, t: f32) -> (i32, i32) {
        let p = self.p;
        let (x0, x1) = (x + e(8.0), x + ancho - e(8.0));
        let xm = x0 + ((x1 - x0) as f32 * t.clamp(0.0, 1.0)) as i32;
        let cy = y + e(12.0);
        self.redondo(x0, cy - e(2.0), x1 - x0, e(4.0), e(2.0), Some(p.pista), None, 0);
        if xm > x0 {
            self.redondo(x0, cy - e(2.0), xm - x0, e(4.0), e(2.0), Some(p.acento), None, 0);
        }
        self.redondo(xm - e(8.0), cy - e(8.0), e(16.0), e(16.0), e(8.0), Some(p.sup), Some(p.acento), e(1.5).max(1));
        (x0, x1)
    }

    /// Tamaño de una muestra de color.
    pub fn tam_muestra(tam: f32, numero: bool) -> (i32, i32) {
        (e(tam + 8.0), e(tam + 8.0 + if numero { 12.0 } else { 0.0 }))
    }

    /// Un color que se puede elegir o cambiar.
    #[allow(clippy::too_many_arguments)]
    pub fn muestra(&mut self, x: i32, y: i32, color: &str, tam: f32, elegida: bool, cuadrada: bool, numero: Option<usize>) {
        let p = self.p;
        let t = e(tam);
        let r = if cuadrada { e(6.0) } else { t / 2 };
        if elegida {
            self.redondo(x, y, t + e(8.0), t + e(8.0), r + e(4.0), Some(p.acento_t), None, 0);
            self.redondo(x + e(2.0), y + e(2.0), t + e(4.0), t + e(4.0), r + e(2.0), Some(p.sup), None, 0);
        }
        self.redondo(x + e(4.0), y + e(4.0), t, t, r, Some(color), Some(p.borde), lpx());
        if let Some(n) = numero {
            let f = fuente(12.0, false);
            self.texto_medio(x + e(4.0) + t / 2, y + t + e(13.0), &n.to_string(), f, p.gris, H::Centro);
        }
    }

    /// Medidas de una tecla dibujada: (ancho, alto).
    fn tam_tecla(parte: &str) -> (i32, i32) {
        let f = mono(12.0);
        let (alto, _) = renglon(f);
        (medir(f, parte) + e(7.0) * 2 + 4 + lpx() * 2, alto + e(2.0) * 2 + 4 + lpx() * 3)
    }

    /// Ancho total de un atajo dibujado como teclas.
    pub fn ancho_teclas(texto: &str) -> i32 {
        let partes = crate::ajustes::partes_atajo(texto);
        let n = partes.len() as i32;
        partes.iter().map(|p| Pintor::tam_tecla(p).0).sum::<i32>() + e(4.0) * (n - 1).max(0)
    }

    pub fn alto_teclas() -> i32 {
        Pintor::tam_tecla("M").1
    }

    /// Dibuja un atajo como teclitas: Ctrl  Alt  L.
    pub fn teclas(&mut self, x: i32, y: i32, texto: &str) {
        let p = self.p;
        let f = mono(12.0);
        let g = lpx();
        let mut cx = x;
        for parte in crate::ajustes::partes_atajo(texto) {
            let (w, h) = Pintor::tam_tecla(&parte);
            self.rect(cx, y, w, h, p.borde);
            self.rect(cx + g, y + g, w - g * 2, h - g * 3, p.panel);
            self.texto_medio(cx + w / 2, y + g + (h - g * 3) / 2, &parte, f, p.tinta, H::Centro);
            cx += w + e(4.0);
        }
    }

    /// La vista del láser en Configuración: un trazo de estela y el punto.
    pub fn vista_laser(&mut self, x: i32, y: i32, w: i32, h: i32, color: &str, tam: i32) {
        let p = self.p;
        let Some(mut im) = Pixmap::new(w.max(1) as u32, h.max(1) as u32) else { return };
        {
            let mut pt = Pintor { pm: &mut im, p };
            let fondo = if p.oscuro { "#2A2F3A" } else { "#FBFBF8" };
            pt.redondo(0, 0, w, h, e(8.0), Some(fondo), Some(p.linea2), lpx());
        }
        // Mismo dibujo que antes, centrado como lo centraba la ventana vieja.
        let dx = (w - e(300.0)) as f32 / 2.0;
        let pts: Vec<(f32, f32)> = (0..140)
            .map(|i| {
                let i = i as f32;
                (e(30.0) as f32 + i * ef(1.2).round() + dx, h as f32 - e(24.0) as f32 - (i / 22.0).sin() * e(22.0) as f32)
            })
            .collect();
        let mut pb = PathBuilder::new();
        pb.move_to(pts[0].0, pts[0].1);
        for q in &pts[1..] {
            pb.line_to(q.0, q.1);
        }
        if let Some(r) = pb.finish() {
            let s = Stroke { width: e(5.0) as f32, line_join: LineJoin::Round, ..Stroke::default() };
            im.stroke_path(&r, &d::pintura(d::rgba(color, 110)), &s, Transform::identity(), None);
        }
        let mut laser = d::imagen_laser(e(tam as f32).max(8), color);
        let mut lado = laser.width() as i32;
        if lado > h {
            let mut chico = d::lienzo(h, h);
            let k = h as f32 / lado as f32;
            chico.draw_pixmap(
                0,
                0,
                laser.as_ref(),
                &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() },
                Transform::from_scale(k, k),
                None,
            );
            laser = chico;
            lado = h;
        }
        let (lx, ly) = pts[pts.len() - 1];
        let px = ((lx - lado as f32 / 2.0).max(0.0) as i32).min(w - lado);
        let py = ((ly - lado as f32 / 2.0).min((h - lado) as f32) as i32).max(0);
        d::pegar(&mut im, &laser, px, py);
        d::pegar(self.pm, &im, x, y);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn partir_respeta_el_ancho() {
        let f = fuente(14.0, false);
        let r = partir("con el láser, mantenlo para dibujar una estela", f, 150);
        assert!(r.len() >= 2);
        for l in &r {
            assert!(medir(f, l) <= 150 || !l.contains(' '), "{l}");
        }
        assert_eq!(r.join(" "), "con el láser, mantenlo para dibujar una estela");
    }
}
