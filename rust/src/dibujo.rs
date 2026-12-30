//! Lo que se dibuja: iconos de la barra, el punto láser, el globo con el
//! nombre de cada botón, la pastilla de ayuda y las piezas redondas con
//! sombra.
//!
//! Las piezas que flotan sobre la pantalla (barra, láser, globo, menú de
//! color) son "capas": ventanas con transparencia por pixel. Aquí se pinta la
//! imagen con sus sombras y bordes suaves y Windows la pone tal cual encima de
//! lo que haya (ver capa.rs). Es el mismo diseño que la versión en Python,
//! pero tiny-skia ya dibuja con bordes suaves y no hace falta pintar cuatro
//! veces más grande y reducir.
//!
//! Todas las medidas se escriben como en el diseño (pixeles al 100 %) y e()
//! las pasa a pixeles reales de la pantalla.

use std::sync::atomic::{AtomicU32, Ordering};

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect,
    Stroke, Transform,
};

use crate::letras::{self, Letra, H, V};

static ESCALA: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0

pub fn fijar_escala(f: f32) {
    ESCALA.store(f.to_bits(), Ordering::Relaxed);
}

pub fn escala() -> f32 {
    f32::from_bits(ESCALA.load(Ordering::Relaxed))
}

/// De pixeles de diseño a pixeles reales (redondeo como el de Python).
pub fn e(n: f32) -> i32 {
    (n * escala()).round_ties_even() as i32
}

pub fn ef(n: f32) -> f32 {
    e(n) as f32
}

// ----------------------------------------------------------------------
//  Colores de la barra (siempre oscura: se ve bien sobre cualquier diapositiva)
// ----------------------------------------------------------------------
pub const B_FONDO: &str = "#1E222C";
pub const B_BORDE: &str = "#3B4457";
pub const B_ENCIMA: &str = "#2F3644";
pub const B_ACTIVO: &str = "#2F6BE0";
pub const B_TINTA: &str = "#C5CCDA";
pub const B_TINTA_FUERTE: &str = "#E8ECF4";
pub const B_GRIS: &str = "#98A3B7";
pub const B_APAGADO: &str = "#5F6B7C";
pub const B_PUNTOS: &str = "#6B7689";
pub const B_GLOBO: &str = "#13161D";
pub const B_TECLA: &str = "#262C38";

pub fn rgb(hexa: &str) -> (u8, u8, u8) {
    let h = hexa.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    (p(0), p(2), p(4))
}

pub fn rgba(hexa: &str, a: u8) -> Color {
    let (r, g, b) = rgb(hexa);
    Color::from_rgba8(r, g, b, a)
}

pub fn c(hexa: &str) -> Color {
    rgba(hexa, 255)
}

/// Color entre a y b (t=0 es a, t=1 es b).
pub fn mezclar(a: &str, b: &str, t: f32) -> String {
    let (ca, cb) = (rgb(a), rgb(b));
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round_ties_even() as u8;
    format!("#{:02X}{:02X}{:02X}", m(ca.0, cb.0), m(ca.1, cb.1), m(ca.2, cb.2))
}

pub fn pintura(color: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color);
    p.anti_alias = true;
    p
}

pub fn pintura_reemplazo(color: Color) -> Paint<'static> {
    let mut p = pintura(color);
    p.blend_mode = BlendMode::Source;
    p
}

pub fn lienzo(w: i32, h: i32) -> Pixmap {
    Pixmap::new(w.max(1) as u32, h.max(1) as u32).expect("tamaño de imagen")
}

// ----------------------------------------------------------------------
//  Figuras
// ----------------------------------------------------------------------
pub fn ruta_redonda(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r <= 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    let k = 0.552_284_8 * r;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

fn anillo_redondo(w: f32, h: f32, r: f32, g: f32) -> Option<Path> {
    let mut b = PathBuilder::new();
    b.push_path(&ruta_redonda(0.0, 0.0, w, h, r)?);
    if w > 2.0 * g && h > 2.0 * g {
        b.push_path(&ruta_redonda(g, g, w - 2.0 * g, h - 2.0 * g, (r - g).max(0.0))?);
    }
    b.finish()
}

/// Rectángulo de esquinas redondas suavizado. El borde va por dentro, como
/// en Pillow, y reemplaza lo que haya debajo.
pub fn redondo(w: i32, h: i32, r: i32, relleno: Option<Color>, borde: Option<Color>, grosor: i32) -> Pixmap {
    let mut pm = lienzo(w, h);
    let (wf, hf, rf) = (w as f32, h as f32, r as f32);
    if let (Some(col), Some(ruta)) = (relleno, ruta_redonda(0.0, 0.0, wf, hf, rf)) {
        pm.fill_path(&ruta, &pintura(col), FillRule::Winding, Transform::identity(), None);
    }
    if let Some(col) = borde {
        if let Some(a) = anillo_redondo(wf, hf, rf, grosor as f32) {
            pm.fill_path(&a, &pintura_reemplazo(col), FillRule::EvenOdd, Transform::identity(), None);
        }
    }
    pm
}

pub fn circulo(diam: i32, relleno: Color, borde: Option<Color>, grosor: i32) -> Pixmap {
    let mut pm = lienzo(diam, diam);
    let r = diam as f32 / 2.0;
    if let Some(ruta) = PathBuilder::from_circle(r, r, r) {
        pm.fill_path(&ruta, &pintura(relleno), FillRule::Winding, Transform::identity(), None);
    }
    if let Some(col) = borde {
        let mut b = PathBuilder::new();
        b.push_circle(r, r, r);
        if r > grosor as f32 {
            b.push_circle(r, r, r - grosor as f32);
        }
        if let Some(a) = b.finish() {
            pm.fill_path(&a, &pintura_reemplazo(col), FillRule::EvenOdd, Transform::identity(), None);
        }
    }
    pm
}

/// Pega src encima de dst en (x, y), mezclando por la transparencia.
pub fn pegar(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32) {
    dst.draw_pixmap(x, y, src.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Línea recta nítida de grosor entero (horizontal o vertical), sin
/// medios pixeles borrosos.
pub fn linea_nitida(pm: &mut Pixmap, x0: i32, y0: i32, x1: i32, y1: i32, g: i32, col: Color) {
    let r = if y0 == y1 {
        Rect::from_xywh(x0.min(x1) as f32, (y0 - g / 2) as f32, ((x1 - x0).abs() + 1) as f32, g as f32)
    } else {
        Rect::from_xywh((x0 - g / 2) as f32, y0.min(y1) as f32, g as f32, ((y1 - y0).abs() + 1) as f32)
    };
    if let Some(r) = r {
        pm.fill_rect(r, &pintura(col), Transform::identity(), None);
    }
}

// ----------------------------------------------------------------------
//  Desenfoque (el GaussianBlur de Pillow: tres cajas con radio fraccionario)
// ----------------------------------------------------------------------
fn radio_caja(sigma: f32, pasadas: i32) -> f32 {
    let sigma2 = sigma * sigma / pasadas as f32;
    let l_grande = (12.0 * sigma2 + 1.0).sqrt();
    let l = ((l_grande - 1.0) / 2.0).floor();
    let mut a = (2.0 * l + 1.0) * (l * (l + 1.0) - 3.0 * sigma2);
    a /= 6.0 * (sigma2 - (l + 1.0) * (l + 1.0));
    l + a
}

fn caja_1d(entra: &[f32], sale: &mut [f32], n: usize, paso: usize, radio: f32) {
    let l = radio.floor() as isize;
    let a = radio - l as f32;
    let peso = 1.0 / (2.0 * radio + 1.0);
    let ni = n as isize;
    let en = |i: isize| entra[(i.clamp(0, ni - 1) as usize) * paso];
    let mut suma = 0.0f32;
    for i in -l..=l {
        suma += en(i);
    }
    for i in 0..ni {
        let borde = en(i - l - 1) + en(i + l + 1);
        sale[(i as usize) * paso] = (suma + a * borde) * peso;
        suma += en(i + l + 1) - en(i - l);
    }
}

/// Desenfoca un canal (0..255) en su lugar.
pub fn desenfocar(datos: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma <= 0.0 || w == 0 || h == 0 {
        return;
    }
    let radio = radio_caja(sigma, 3);
    let mut a: Vec<f32> = datos.iter().map(|&v| v as f32).collect();
    let mut b = vec![0.0f32; a.len()];
    for _ in 0..3 {
        for y in 0..h {
            let fila = y * w;
            caja_1d(&a[fila..fila + w], &mut b[fila..fila + w], w, 1, radio);
        }
        std::mem::swap(&mut a, &mut b);
    }
    for _ in 0..3 {
        for x in 0..w {
            caja_1d(&a[x..], &mut b[x..], h, w, radio);
        }
        std::mem::swap(&mut a, &mut b);
    }
    for (d, v) in datos.iter_mut().zip(a) {
        *d = v.round().clamp(0.0, 255.0) as u8;
    }
}

/// Pone el cuerpo (RGBA) sobre una sombra difusa. El resultado mide el
/// cuerpo más el margen por cada lado.
pub fn con_sombra(cuerpo: &Pixmap, margen: i32, radio: i32, desplazar: Option<i32>, fuerza: u8) -> Pixmap {
    let (w, h) = (cuerpo.width() as i32, cuerpo.height() as i32);
    let d = desplazar.unwrap_or_else(|| e(4.0));
    let (tw, th) = (w + margen * 2, h + margen * 2);
    let mut total = lienzo(tw, th);
    if let Some(mut m) = Mask::new(tw as u32, th as u32) {
        if let Some(r) = ruta_redonda(margen as f32, (margen + d) as f32, w as f32, h as f32, radio as f32) {
            m.fill_path(&r, FillRule::Winding, false, Transform::identity());
        }
        let datos = m.data_mut();
        for v in datos.iter_mut() {
            *v = ((*v as u32 * fuerza as u32 + 127) / 255) as u8;
        }
        // Difuminado menor que el margen: si no, la sombra se corta en el
        // borde de la imagen y se ve una raya.
        desenfocar(datos, tw as usize, th as usize, (margen / 3).max(1) as f32);
        let px = total.data_mut();
        for (i, &a) in datos.iter().enumerate() {
            px[i * 4 + 3] = a;
        }
    }
    pegar(&mut total, cuerpo, margen, margen);
    total
}

// ----------------------------------------------------------------------
//  Iconos de la barra: trazos en una cuadrícula de 24, como en el diseño
// ----------------------------------------------------------------------
// L = línea abierta, Z = figura cerrada, C = círculo (cx, cy, r),
// A = arco (cx, cy, r, desde, hasta) en grados, Y = línea amarilla
enum Op {
    L(&'static [(f32, f32)]),
    Z(&'static [(f32, f32)]),
    Y(&'static [(f32, f32)]),
    C(f32, f32, f32),
    A(f32, f32, f32, f32, f32),
}

fn icono_ops(nombre: &str) -> &'static [Op] {
    use Op::*;
    match nombre {
        "laser" => &[
            C(12.0, 12.0, 3.0),
            L(&[(12.0, 3.0), (12.0, 5.5)]),
            L(&[(12.0, 18.5), (12.0, 21.0)]),
            L(&[(3.0, 12.0), (5.5, 12.0)]),
            L(&[(18.5, 12.0), (21.0, 12.0)]),
        ],
        "pen" => &[
            Z(&[(5.0, 19.0), (6.2, 14.8), (15.5, 5.5), (18.5, 8.5), (9.2, 17.8)]),
            L(&[(13.5, 7.5), (16.5, 10.5)]),
        ],
        "highlight" => &[
            Z(&[(7.5, 14.5), (14.5, 5.0), (19.0, 8.5), (12.0, 17.5)]),
            L(&[(7.5, 14.5), (6.0, 17.0), (9.5, 18.0), (12.0, 17.5)]),
            Y(&[(4.0, 21.0), (20.0, 21.0)]),
        ],
        "rect" => &[Z(&[(4.0, 6.5), (20.0, 6.5), (20.0, 17.5), (4.0, 17.5)])],
        "arrow" => &[L(&[(5.0, 19.0), (19.0, 5.0)]), L(&[(10.0, 5.0), (19.0, 5.0), (19.0, 14.0)])],
        "eraser" => &[
            Z(&[(4.5, 15.5), (13.5, 6.5), (19.0, 12.0), (12.0, 19.0), (8.0, 19.0)]),
            L(&[(9.0, 11.0), (14.5, 16.5)]),
            L(&[(14.0, 20.0), (20.0, 20.0)]),
        ],
        "zoom" => &[
            C(11.0, 11.0, 6.0),
            L(&[(15.5, 15.5), (20.0, 20.0)]),
            L(&[(8.5, 11.0), (13.5, 11.0)]),
            L(&[(11.0, 8.5), (11.0, 13.5)]),
        ],
        // Una pantalla con el signo de reproducir (en vivo) o de pausa.
        "modo_vivo" => &[
            Z(&[(3.5, 5.0), (20.5, 5.0), (20.5, 16.5), (3.5, 16.5)]),
            L(&[(8.5, 20.0), (15.5, 20.0)]),
            Z(&[(10.2, 8.2), (14.6, 10.75), (10.2, 13.3)]),
        ],
        "modo_quieta" => &[
            Z(&[(3.5, 5.0), (20.5, 5.0), (20.5, 16.5), (3.5, 16.5)]),
            L(&[(8.5, 20.0), (15.5, 20.0)]),
            L(&[(10.2, 8.5), (10.2, 13.0)]),
            L(&[(13.8, 8.5), (13.8, 13.0)]),
        ],
        "undo" => &[
            L(&[(9.0, 6.0), (5.0, 10.0), (9.0, 14.0)]),
            L(&[(5.0, 10.0), (14.0, 10.0)]),
            A(14.0, 14.5, 4.5, -90.0, 90.0),
            L(&[(14.0, 19.0), (11.0, 19.0)]),
        ],
        "redo" => &[
            L(&[(15.0, 6.0), (19.0, 10.0), (15.0, 14.0)]),
            L(&[(19.0, 10.0), (10.0, 10.0)]),
            A(10.0, 14.5, 4.5, 90.0, 270.0),
            L(&[(10.0, 19.0), (13.0, 19.0)]),
        ],
        "clear" => &[
            L(&[(5.0, 7.0), (19.0, 7.0)]),
            L(&[(9.5, 7.0), (9.5, 5.0), (14.5, 5.0), (14.5, 7.0)]),
            L(&[(7.0, 7.0), (8.0, 20.0), (16.0, 20.0), (17.0, 7.0)]),
            L(&[(10.5, 11.0), (10.5, 16.0)]),
            L(&[(13.5, 11.0), (13.5, 16.0)]),
        ],
        "config" => &[
            L(&[(4.0, 7.0), (13.0, 7.0)]),
            L(&[(17.0, 7.0), (20.0, 7.0)]),
            L(&[(4.0, 17.0), (7.0, 17.0)]),
            L(&[(11.0, 17.0), (20.0, 17.0)]),
            C(15.0, 7.0, 2.0),
            C(9.0, 17.0, 2.0),
        ],
        "teclado" => &[
            Z(&[(3.5, 6.5), (20.5, 6.5), (20.5, 17.5), (3.5, 17.5)]),
            L(&[(7.0, 10.0), (8.0, 10.0)]),
            L(&[(11.0, 10.0), (13.0, 10.0)]),
            L(&[(16.0, 10.0), (17.0, 10.0)]),
            L(&[(8.0, 14.0), (16.0, 14.0)]),
        ],
        "guia" => &[
            Z(&[(5.0, 4.5), (19.0, 4.5), (19.0, 19.5), (5.0, 19.5)]),
            L(&[(8.5, 9.0), (15.5, 9.0)]),
            L(&[(8.5, 12.5), (15.5, 12.5)]),
            L(&[(8.5, 16.0), (12.5, 16.0)]),
        ],
        "ocultar_derecha" => &[L(&[(10.0, 7.0), (15.0, 12.0), (10.0, 17.0)])],
        "ocultar_izquierda" => &[L(&[(14.0, 7.0), (9.0, 12.0), (14.0, 17.0)])],
        "ocultar_arriba" => &[L(&[(7.0, 14.0), (12.0, 9.0), (17.0, 14.0)])],
        _ => &[],
    }
}

fn polilinea(pts: &[(f32, f32)], k: f32, cerrada: bool) -> Option<Path> {
    let mut b = PathBuilder::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        if i == 0 {
            b.move_to(x * k, y * k);
        } else {
            b.line_to(x * k, y * k);
        }
    }
    if cerrada {
        b.close();
    }
    b.finish()
}

/// Un icono de la cuadrícula de 24 en px pixeles, del color dado.
pub fn dibujar_icono(nombre: &str, px: i32, color: &str, grueso: f32) -> Pixmap {
    let mut pm = lienzo(px, px);
    let k = px as f32 / 24.0;
    let w = (grueso * k).max(0.5);
    let redondo = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    let plano = Stroke { width: w, line_cap: LineCap::Butt, ..Stroke::default() };
    let tinta = pintura(c(color));
    let amarillo = pintura(c("#FFE24A"));
    let t = Transform::identity();
    for op in icono_ops(nombre) {
        match op {
            Op::L(p) => {
                if let Some(r) = polilinea(p, k, false) {
                    pm.stroke_path(&r, &tinta, &redondo, t, None);
                }
            }
            Op::Z(p) => {
                if let Some(r) = polilinea(p, k, true) {
                    pm.stroke_path(&r, &tinta, &redondo, t, None);
                }
            }
            Op::Y(p) => {
                if let Some(r) = polilinea(p, k, false) {
                    pm.stroke_path(&r, &amarillo, &redondo, t, None);
                }
            }
            Op::C(cx, cy, rr) => {
                if let Some(r) = PathBuilder::from_circle(cx * k, cy * k, (rr * k - w / 2.0).max(0.1)) {
                    pm.stroke_path(&r, &tinta, &plano, t, None);
                }
            }
            Op::A(cx, cy, rr, a0, a1) => {
                let radio = (rr * k - w / 2.0).max(0.1);
                let mut b = PathBuilder::new();
                let pasos = 24;
                for i in 0..=pasos {
                    let ang = (a0 + (a1 - a0) * i as f32 / pasos as f32).to_radians();
                    let (x, y) = (cx * k + radio * ang.cos(), cy * k + radio * ang.sin());
                    if i == 0 {
                        b.move_to(x, y);
                    } else {
                        b.line_to(x, y);
                    }
                }
                if let Some(r) = b.finish() {
                    pm.stroke_path(&r, &tinta, &plano, t, None);
                }
            }
        }
    }
    pm
}

// ----------------------------------------------------------------------
//  El punto láser
// ----------------------------------------------------------------------
/// Punto con brillo alrededor. La imagen mide el triple del punto, para que
/// quepa el brillo entero; el centro de la imagen es la punta del mouse.
pub fn imagen_laser(diam: i32, color: &str) -> Pixmap {
    let lado = diam * 3;
    let mut pm = lienzo(lado, lado);
    let cc = lado as f32 / 2.0;
    let r = diam as f32 / 2.0;
    // Se difumina solo la transparencia: si se difumina el color, el brillo
    // se mezcla con el negro de los pixeles vacíos y sale un borde oscuro.
    if let Some(mut m) = Mask::new(lado as u32, lado as u32) {
        if let Some(ruta) = PathBuilder::from_circle(cc, cc, r * 1.35) {
            m.fill_path(&ruta, FillRule::Winding, true, Transform::identity());
        }
        let datos = m.data_mut();
        for v in datos.iter_mut() {
            *v = ((*v as u32 * 150 + 127) / 255) as u8;
        }
        desenfocar(datos, lado as usize, lado as usize, r * 0.45);
        let (cr, cg, cb) = rgb(color);
        let px = pm.data_mut();
        for (i, &a) in datos.iter().enumerate() {
            let pre = |v: u8| ((v as u32 * a as u32 + 127) / 255) as u8;
            px[i * 4] = pre(cr);
            px[i * 4 + 1] = pre(cg);
            px[i * 4 + 2] = pre(cb);
            px[i * 4 + 3] = a;
        }
    }
    let t = Transform::identity();
    if let Some(ruta) = PathBuilder::from_circle(cc, cc, r) {
        pm.fill_path(&ruta, &pintura(c(color)), FillRule::Winding, t, None);
    }
    let claro = mezclar(color, "#FFFFFF", 0.55);
    if let Some(ov) = Rect::from_ltrb(cc - r * 0.42, cc - r * 0.52, cc + r * 0.08, cc - r * 0.02) {
        if let Some(ruta) = PathBuilder::from_oval(ov) {
            pm.fill_path(&ruta, &pintura_reemplazo(rgba(&claro, 200)), FillRule::Winding, t, None);
        }
    }
    let g = (r * 0.12).max(0.25);
    let mut b = PathBuilder::new();
    b.push_circle(cc, cc, r);
    b.push_circle(cc, cc, r - g);
    if let Some(a) = b.finish() {
        let borde = rgba(&mezclar(color, "#FFFFFF", 0.35), 230);
        pm.fill_path(&a, &pintura_reemplazo(borde), FillRule::EvenOdd, t, None);
    }
    pm
}

// ----------------------------------------------------------------------
//  Globo con el nombre de un botón y su atajo
// ----------------------------------------------------------------------
pub fn imagen_globo(texto: &str, atajo: Option<&str>) -> Pixmap {
    let (f, fm) = (ef(14.0), ef(12.0));
    let alto = e(32.0);
    let pad = e(12.0);
    let tw = letras::medir(Letra::Ui, f, texto) as i32;
    let kw = atajo.map(|a| letras::medir(Letra::Mono, fm, a) as i32 + e(14.0)).unwrap_or(0);
    let hueco = if atajo.is_some() { e(10.0) } else { 0 };
    let ancho = pad + tw + hueco + kw + e(10.0);
    let mut cuerpo = redondo(ancho, alto, e(8.0), Some(c(B_GLOBO)), None, 0);
    let cy = (alto / 2) as f32;
    letras::escribir(&mut cuerpo.as_mut(), pad as f32, cy, texto, Letra::Ui, f, c(B_TINTA_FUERTE), H::Izq, V::Medio);
    if let Some(a) = atajo {
        let x0 = pad + tw + hueco;
        let chip = redondo(kw, e(20.0), e(4.0), Some(c(B_TECLA)), Some(c(B_BORDE)), e(1.0).max(1));
        pegar(&mut cuerpo, &chip, x0, (alto - e(20.0)) / 2);
        letras::escribir(&mut cuerpo.as_mut(), (x0 + kw / 2) as f32, cy, a, Letra::Mono, fm, c(B_TINTA), H::Centro, V::Medio);
    }
    con_sombra(&cuerpo, e(10.0), e(8.0), Some(e(3.0)), 90)
}

// ----------------------------------------------------------------------
//  Pastilla de arriba (dibujo y lupa)
// ----------------------------------------------------------------------
pub enum Parte<'a> {
    Color(&'a str),
    Fuerte(&'a str),
    Suave(&'a str),
    Tecla(&'a str, &'a str),
    Sep,
}

/// La pastilla de ayuda con su sombra, transparente alrededor. Devuelve la
/// imagen, dónde va en la pantalla y la caja del botón (en la pantalla).
pub fn pastilla(ancho_pantalla: i32, partes: &[Parte], boton: (&str, &str)) -> (Pixmap, (i32, i32), (i32, i32, i32, i32)) {
    let (ft, f, fm) = (ef(14.0), ef(14.0), ef(12.0));
    let alto = e(44.0);
    let pad = e(14.0);
    let medir = |l: Letra, px: f32, t: &str| letras::medir(l, px, t) as i32;
    let medidas: Vec<i32> = partes
        .iter()
        .map(|p| match p {
            Parte::Color(_) => e(14.0),
            Parte::Fuerte(t) => medir(Letra::UiSemi, ft, t),
            Parte::Suave(t) => medir(Letra::Ui, f, t),
            Parte::Tecla(t, ex) => medir(Letra::Mono, fm, t) + e(5.0) + medir(Letra::Ui, f, ex),
            Parte::Sep => e(1.0),
        })
        .collect();
    let (bt_texto, bt_tecla) = boton;
    let bw = medir(Letra::UiSemi, ft, bt_texto) + e(8.0) + medir(Letra::Mono, fm, bt_tecla) + e(28.0);
    let n = partes.len() as i32;
    let ancho = pad + medidas.iter().sum::<i32>() + e(12.0) * (n - 1).max(0) + e(16.0) + bw + e(6.0);
    let mut cuerpo = redondo(ancho, alto, alto / 2, Some(c(B_FONDO)), Some(c(B_BORDE)), e(1.0).max(1));
    let mut x = pad;
    let cy = alto / 2;
    for (p, w) in partes.iter().zip(&medidas) {
        match p {
            Parte::Color(col) => {
                let punto = circulo(e(14.0), c(col), Some(rgba("#FFFFFF", 70)), e(1.0).max(1));
                pegar(&mut cuerpo, &punto, x, cy - e(7.0));
            }
            Parte::Fuerte(t) => {
                letras::escribir(&mut cuerpo.as_mut(), x as f32, cy as f32, t, Letra::UiSemi, ft, c(B_TINTA_FUERTE), H::Izq, V::Medio);
            }
            Parte::Suave(t) => {
                letras::escribir(&mut cuerpo.as_mut(), x as f32, cy as f32, t, Letra::Ui, f, c(B_GRIS), H::Izq, V::Medio);
            }
            Parte::Tecla(t, ex) => {
                letras::escribir(&mut cuerpo.as_mut(), x as f32, cy as f32, t, Letra::Mono, fm, c(B_TINTA_FUERTE), H::Izq, V::Medio);
                let x2 = x + medir(Letra::Mono, fm, t) + e(5.0);
                letras::escribir(&mut cuerpo.as_mut(), x2 as f32, cy as f32, ex, Letra::Ui, f, c(B_TINTA), H::Izq, V::Medio);
            }
            Parte::Sep => linea_nitida(&mut cuerpo, x, cy - e(10.0), x, cy + e(10.0), e(1.0).max(1), c(B_BORDE)),
        }
        x += w + e(12.0);
    }
    let bx0 = ancho - e(6.0) - bw;
    let fondo_boton = redondo(bw, e(32.0), e(16.0), Some(c(B_ACTIVO)), None, 0);
    pegar(&mut cuerpo, &fondo_boton, bx0, cy - e(16.0));
    let xt = (bx0 + e(14.0)) as f32;
    letras::escribir(&mut cuerpo.as_mut(), xt, cy as f32, bt_texto, Letra::UiSemi, ft, Color::WHITE, H::Izq, V::Medio);
    let xk = xt + medir(Letra::UiSemi, ft, bt_texto) as f32 + ef(8.0);
    letras::escribir(&mut cuerpo.as_mut(), xk, cy as f32, bt_tecla, Letra::Mono, fm, Color::from_rgba8(255, 255, 255, 215), H::Izq, V::Medio);
    let m = e(14.0);
    let im = con_sombra(&cuerpo, m, alto / 2, Some(e(4.0)), 100);
    let caja = (m + bx0, m + cy - e(16.0), m + bx0 + bw, m + cy + e(16.0));
    let x0 = (ancho_pantalla - im.width() as i32) / 2;
    let y0 = (e(14.0) - m).max(0);
    (im, (x0, y0), (x0 + caja.0, y0 + caja.1, x0 + caja.2, y0 + caja.3))
}

// ----------------------------------------------------------------------
//  Aviso de abajo a la derecha
// ----------------------------------------------------------------------
pub fn imagen_aviso(titulo: &str, texto: &str) -> Pixmap {
    let (ft, f) = (ef(14.0), ef(13.0));
    let pad = e(16.0);
    let ancho = (letras::medir(Letra::UiSemi, ft, titulo) as i32).max(letras::medir(Letra::Ui, f, texto) as i32) + pad * 2 + e(30.0);
    let alto = e(64.0);
    let mut cuerpo = redondo(ancho, alto, e(12.0), Some(c(B_FONDO)), Some(c(B_BORDE)), e(1.0).max(1));
    let punto = imagen_laser(e(10.0), "#FF3B30");
    pegar(&mut cuerpo, &punto, pad - e(5.0), alto / 2 - e(10.0));
    let x = (pad + e(22.0)) as f32;
    letras::escribir(&mut cuerpo.as_mut(), x, ef(14.0), titulo, Letra::UiSemi, ft, c(B_TINTA_FUERTE), H::Izq, V::Arriba);
    letras::escribir(&mut cuerpo.as_mut(), x, ef(36.0), texto, Letra::Ui, f, c(B_GRIS), H::Izq, V::Arriba);
    con_sombra(&cuerpo, e(14.0), e(12.0), None, 110)
}

/// Distancia del punto p al segmento a-b.
pub fn distancia_a_segmento(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    if dx == 0.0 && dy == 0.0 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn distancia() {
        assert!((distancia_a_segmento(5.0, 5.0, 0.0, 0.0, 10.0, 0.0) - 5.0).abs() < 1e-5);
        assert!((distancia_a_segmento(-3.0, 4.0, 0.0, 0.0, 10.0, 0.0) - 5.0).abs() < 1e-5);
        assert!((distancia_a_segmento(1.0, 1.0, 0.0, 0.0, 0.0, 0.0) - 2f32.sqrt()).abs() < 1e-5);
    }

    #[test]
    fn desenfoque_conserva_la_suma() {
        let (w, h) = (40, 40);
        let mut d = vec![0u8; w * h];
        for y in 15..25 {
            for x in 15..25 {
                d[y * w + x] = 200;
            }
        }
        let antes: u32 = d.iter().map(|&v| v as u32).sum();
        desenfocar(&mut d, w, h, 3.0);
        let despues: u32 = d.iter().map(|&v| v as u32).sum();
        assert!((antes as i64 - despues as i64).abs() < (antes as i64) / 50);
        assert!(d[20 * w + 20] < 200 && d[20 * w + 20] > 100);
    }

    #[test]
    fn escala_redondea_como_python() {
        fijar_escala(1.75);
        assert_eq!(e(1.4), 2);
        assert_eq!(e(14.0), 24);
        assert_eq!(e(2.0), 4); // 3.5 -> 4 (par)
        assert_eq!(e(6.0), 10); // 10.5 -> 10 (par)
        fijar_escala(1.0);
    }
}
