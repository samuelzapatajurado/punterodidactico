//! Letras para escribir sobre las imágenes (globo, pastillas, avisos y la
//! ventana de Configuración).
//!
//! Los contornos de cada letra salen del archivo de la fuente (ttf-parser) y
//! se rellenan con tiny-skia como cualquier otra figura, con bordes suaves.
//! Las de Windows (Segoe UI, Consolas) se abren mapeadas desde
//! C:\Windows\Fonts la primera vez que se usan: Windows solo trae a la RAM
//! los pedazos que se leen. Source Sans 3 (la del diseño de Configuración)
//! va dentro del .exe.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use tiny_skia::{Color, FillRule, Paint, Path as Ruta, PathBuilder, PixmapMut, Transform};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Letra {
    Ui,
    UiSemi,
    Mono,
    Source,
    SourceSemi,
}

const N: usize = 5;

fn indice(l: Letra) -> usize {
    l as usize
}

static SOURCE_REGULAR: &[u8] = include_bytes!("../../fuentes/SourceSans3-Regular.ttf");
static SOURCE_SEMI: &[u8] = include_bytes!("../../fuentes/SourceSans3-Semibold.ttf");

thread_local! {
    static CARAS: RefCell<[Option<Option<Face<'static>>>; N]> = const { RefCell::new([None, None, None, None, None]) };
    static GLIFOS: RefCell<HashMap<(Letra, u16), Option<Ruta>>> = RefCell::new(HashMap::new());
}

/// Abre el archivo como memoria compartida de solo lectura (no se copia).
fn mapear(ruta: &Path) -> Option<&'static [u8]> {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileSizeEx, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, PAGE_READONLY};
    let n = crate::win::w(&ruta.to_string_lossy());
    unsafe {
        let h = CreateFileW(
            n.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return None;
        }
        let mut tam: i64 = 0;
        if GetFileSizeEx(h, &mut tam) == 0 || tam <= 0 {
            CloseHandle(h);
            return None;
        }
        let m = CreateFileMappingW(h, std::ptr::null(), PAGE_READONLY, 0, 0, std::ptr::null());
        CloseHandle(h);
        if m.is_null() {
            return None;
        }
        let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(m);
        if v.Value.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(v.Value as *const u8, tam as usize))
    }
}

fn datos_de(l: Letra) -> Option<&'static [u8]> {
    let fonts = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let probar = |nombres: &[&str]| nombres.iter().find_map(|n| mapear(&fonts.join(n)));
    match l {
        Letra::Ui => probar(&["segoeui.ttf", "arial.ttf"]),
        Letra::UiSemi => probar(&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]),
        Letra::Mono => probar(&["consola.ttf", "cour.ttf"]),
        Letra::Source => Some(SOURCE_REGULAR),
        Letra::SourceSemi => Some(SOURCE_SEMI),
    }
}

fn con_cara<R>(l: Letra, f: impl FnOnce(&Face<'static>) -> R) -> Option<R> {
    CARAS.with(|c| {
        let mut c = c.borrow_mut();
        let i = indice(l);
        if c[i].is_none() {
            c[i] = Some(datos_de(l).and_then(|d| Face::parse(d, 0).ok()));
        }
        c[i].as_ref().unwrap().as_ref().map(f)
    })
}

struct Constructor(PathBuilder);

impl OutlineBuilder for Constructor {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn ruta_glifo(l: Letra, cara: &Face, g: GlyphId) -> Option<Ruta> {
    GLIFOS.with(|c| {
        c.borrow_mut()
            .entry((l, g.0))
            .or_insert_with(|| {
                let mut b = Constructor(PathBuilder::new());
                cara.outline_glyph(g, &mut b)?;
                b.0.finish()
            })
            .clone()
    })
}

/// Suelta los contornos guardados (al cerrar Configuración). Si el programa
/// ya está terminando y la caché no existe, no hay nada que soltar.
pub fn soltar_cache() {
    let _ = GLIFOS.try_with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            c.clear();
            c.shrink_to_fit();
        }
    });
}

fn kerning(cara: &Face, a: GlyphId, b: GlyphId) -> i16 {
    if let Some(k) = cara.tables().kern {
        for st in k.subtables {
            if st.horizontal && !st.variable {
                if let Some(v) = st.glyphs_kerning(a, b) {
                    return v;
                }
            }
        }
    }
    0
}

/// Cada letra con su lugar en x (desde 0) y el ancho total, en pixeles.
/// Los avances se redondean a pixel entero, como al dibujar con FreeType.
fn acomodar(cara: &Face, px: f32, texto: &str) -> (Vec<(GlyphId, f32)>, f32) {
    let s = px / cara.units_per_em() as f32;
    let mut x = 0.0f32;
    let mut out = Vec::with_capacity(texto.len());
    let mut previo: Option<GlyphId> = None;
    for ch in texto.chars() {
        let g = cara.glyph_index(ch).unwrap_or(GlyphId(0));
        if let Some(p) = previo {
            x += (kerning(cara, p, g) as f32 * s).round();
        }
        out.push((g, x));
        x += (cara.glyph_hor_advance(g).unwrap_or(0) as f32 * s).round();
        previo = Some(g);
    }
    (out, x)
}

/// Ancho del texto en pixeles (como getlength de Pillow).
pub fn medir(l: Letra, px: f32, texto: &str) -> f32 {
    con_cara(l, |c| acomodar(c, px, texto).1).unwrap_or(texto.chars().count() as f32 * px * 0.5)
}

/// Ascendente y descendente (negativo) como los da Windows a un programa
/// (GetTextMetrics): las medidas "win" de la letra, redondeadas. Son las que
/// usaba Tk para el alto de cada renglón en la ventana vieja.
pub fn metricas_windows(l: Letra, px: f32) -> (f32, f32) {
    con_cara(l, |c| {
        let s = px / c.units_per_em() as f32;
        match c.tables().os2 {
            Some(o) => ((o.windows_ascender() as f32 * s).round(), (o.windows_descender() as f32 * s).round()),
            None => {
                let h = c.tables().hhea;
                ((h.ascender as f32 * s).round(), (h.descender as f32 * s).round())
            }
        }
    })
    .unwrap_or((px * 0.9, -px * 0.25))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum H {
    Izq,
    Centro,
    Der,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum V {
    /// Lo más alto de las letras escritas (el "t" de Pillow).
    Arriba,
    /// Entre el ascendente y el descendente (el "m" de Pillow).
    Medio,
    /// La línea de base (el "s" de Pillow).
    Base,
}

/// Escribe el texto anclado en (x, y), como d.text((x, y), texto, anchor=..)
/// de Pillow. Devuelve el ancho.
#[allow(clippy::too_many_arguments)]
pub fn escribir(pm: &mut PixmapMut, x: f32, y: f32, texto: &str, l: Letra, px: f32, color: Color, h: H, v: V) -> f32 {
    con_cara(l, |cara| {
        let s = px / cara.units_per_em() as f32;
        let (letras, ancho) = acomodar(cara, px, texto);
        let x0 = match h {
            H::Izq => x,
            H::Centro => x - (ancho / 2.0).floor(),
            H::Der => x - ancho,
        };
        let hh = cara.tables().hhea;
        let asc = (hh.ascender as f32 * s).ceil();
        let desc = (hh.descender as f32 * s).floor();
        let base = match v {
            V::Base => y,
            V::Medio => y + ((asc + desc) / 2.0).floor(),
            V::Arriba => {
                let tope = letras
                    .iter()
                    .filter_map(|(g, _)| cara.glyph_bounding_box(*g))
                    .map(|r| r.y_max as f32 * s)
                    .fold(0.0f32, f32::max);
                y + tope.ceil()
            }
        };
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        for (g, gx) in letras {
            if let Some(r) = ruta_glifo(l, cara, g) {
                let t = Transform::from_row(s, 0.0, 0.0, -s, x0.round() + gx, base.round());
                pm.fill_path(&r, &paint, FillRule::Winding, t, None);
            }
        }
        ancho
    })
    .unwrap_or(0.0)
}

/// Recorta el texto con "..." al final para que quepa en el ancho.
pub fn recortar(texto: &str, l: Letra, px: f32, ancho: f32) -> String {
    if medir(l, px, texto) <= ancho {
        return texto.to_string();
    }
    let cs: Vec<char> = texto.chars().collect();
    let mut n = cs.len();
    while n > 0 {
        n -= 1;
        let t: String = cs[..n].iter().collect::<String>() + "…";
        if medir(l, px, &t) <= ancho {
            return t;
        }
    }
    "…".into()
}

/// Recorta por el medio ("C:\Users\...\Imágenes"), para rutas.
pub fn recortar_medio(texto: &str, l: Letra, px: f32, ancho: f32, cola: usize) -> String {
    if medir(l, px, texto) <= ancho {
        return texto.to_string();
    }
    let cs: Vec<char> = texto.chars().collect();
    let cola = cola.min(cs.len());
    let fin: String = cs[cs.len() - cola..].iter().collect();
    let mut n = cs.len() - cola;
    while n > 0 {
        n -= 1;
        let t: String = cs[..n].iter().collect::<String>() + "…" + &fin;
        if medir(l, px, &t) <= ancho {
            return t;
        }
    }
    recortar(texto, l, px, ancho)
}

