//! Modo --fotos: dibuja cada pieza a un PNG, sin mostrar ventanas, y deja
//! resultado.txt con chequeos, tiempos y RAM. Sirve para mirar el diseño
//! lado a lado con la versión anterior y para medir.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use tiny_skia::{Pixmap, PixmapPaint, Transform};
use windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW;

use crate::ajustes::Ajustes;
use crate::barra::{Barra, Estado, CLASE_BARRA, CLASE_CAPA, CLASE_MENU};
use crate::dibujo::{self as d, Parte};
use crate::{anotacion, config, letras, lupa, win};

struct Informe {
    texto: String,
    fallas: usize,
}

impl Informe {
    fn chequeo(&mut self, bien: bool, que: &str) {
        let _ = writeln!(self.texto, "{}  {que}", if bien { "ok   " } else { "FALLA" });
        if !bien {
            self.fallas += 1;
        }
    }
    fn nota(&mut self, que: &str) {
        let _ = writeln!(self.texto, "      {que}");
    }
}

/// Pega la pieza sobre un fondo gris claro (como una diapositiva) y la guarda.
fn guardar(carpeta: &Path, nombre: &str, im: &Pixmap, inf: &mut Informe) {
    let m = d::e(24.0);
    let Some(mut fondo) = Pixmap::new(im.width() + m as u32 * 2, im.height() + m as u32 * 2) else { return };
    fondo.fill(d::c("#DADDE3"));
    fondo.draw_pixmap(m, m, im.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let ok = fondo.save_png(carpeta.join(format!("{nombre}.png"))).is_ok();
    inf.chequeo(ok && visible(im), &format!("{nombre} ({}x{})", im.width(), im.height()));
}

/// ¿La imagen tiene algo dibujado?
fn visible(im: &Pixmap) -> bool {
    im.pixels().iter().filter(|p| p.alpha() > 0).count() > 10
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

pub fn correr(carpeta: &Path) -> i32 {
    let t0 = Instant::now();
    let _ = std::fs::create_dir_all(carpeta);
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
    d::fijar_escala(dpi as f32 / 96.0);
    for c in [CLASE_BARRA, CLASE_MENU, CLASE_CAPA] {
        win::registrar_clase(c, Some(DefWindowProcW), win::cursor_flecha());
    }
    let mut inf = Informe { texto: String::new(), fallas: 0 };
    let (sw, sh) = win::pantalla();
    let _ = writeln!(inf.texto, "PunteroDidactico {} --fotos", crate::ajustes::VERSION);
    let _ = writeln!(inf.texto, "pantalla {sw}x{sh}, escala {:.2}\n", d::escala());

    let mut aj = Ajustes::de_fabrica();
    let color = aj.colores[0].clone();

    // ---------------------------------------------------------- barra
    let mut barra = Barra::nueva();
    let t = Instant::now();
    let im = barra.imagen(&Estado { aj: &aj, color: &color, herramienta: None, hay_dibujo: false, puede_deshacer: false, puede_rehacer: false, menu_abierto: false });
    let primera = ms(t);
    guardar(carpeta, "01_barra_derecha", &im, &mut inf);

    let mut veces = Vec::new();
    for clave in ["laser", "pen", "highlight", "rect", "arrow", "eraser", "zoom", "color", "config"] {
        barra.encima = Some(clave);
        let t = Instant::now();
        let _ = barra.imagen(&Estado { aj: &aj, color: &color, herramienta: None, hay_dibujo: false, puede_deshacer: false, puede_rehacer: false, menu_abierto: false });
        veces.push(ms(t));
    }
    barra.encima = Some("pen");
    let im = barra.imagen(&Estado { aj: &aj, color: &color, herramienta: None, hay_dibujo: false, puede_deshacer: false, puede_rehacer: false, menu_abierto: false });
    guardar(carpeta, "01b_barra_mouse_en_marcador", &im, &mut inf);
    barra.encima = None;
    let im = barra.imagen(&Estado { aj: &aj, color: &color, herramienta: Some("laser"), hay_dibujo: false, puede_deshacer: false, puede_rehacer: false, menu_abierto: false });
    guardar(carpeta, "01c_barra_laser_prendido", &im, &mut inf);
    let im = barra.imagen(&Estado { aj: &aj, color: "#1E9E5A", herramienta: Some("pen"), hay_dibujo: true, puede_deshacer: true, puede_rehacer: false, menu_abierto: true });
    guardar(carpeta, "01d_barra_dibujando_menu_abierto", &im, &mut inf);
    let peor = veces.iter().cloned().fold(0.0, f64::max);
    inf.chequeo(peor < 5.0, &format!("repintar la barra al pasar el mouse: {peor:.2} ms el peor (antes ~80 ms)"));
    inf.nota(&format!("la primera vez (arma las piezas): {primera:.1} ms"));

    for (lado, tam, nombre) in [
        ("izquierda", "normal", "09_barra_izquierda"),
        ("arriba", "normal", "09_barra_arriba"),
        ("derecha", "grande", "10_barra_grande"),
        ("derecha", "pequeno", "10_barra_pequena"),
    ] {
        aj.barra_lado = lado.into();
        aj.barra_tam = tam.into();
        barra.olvidar_piezas();
        let im = barra.imagen(&Estado { aj: &aj, color: &color, herramienta: None, hay_dibujo: false, puede_deshacer: false, puede_rehacer: false, menu_abierto: false });
        let cabe = (im.width() as i32) <= sw && (im.height() as i32) <= sh;
        guardar(carpeta, nombre, &im, &mut inf);
        aj.dibujo_en_vivo = !aj.dibujo_en_vivo;
        inf.chequeo(cabe, &format!("{nombre} cabe en la pantalla"));
    }
    aj.barra_lado = "derecha".into();
    aj.barra_tam = "normal".into();
    aj.dibujo_en_vivo = false;

    // ---------------------------------------------------------- globo y menú
    let im = d::imagen_globo("Marcador", Some(aj.atajo("pen")));
    guardar(carpeta, "02_globo", &im, &mut inf);
    let t = Instant::now();
    let im = barra.menu.imagen(&aj, &color, 6);
    let t_menu = ms(t);
    guardar(carpeta, "03_menu_color", &im, &mut inf);
    inf.nota(&format!("menú de color: {t_menu:.1} ms"));

    // ---------------------------------------------------------- láser
    let im = d::imagen_laser(d::e(aj.laser_tam as f32), &aj.laser_color);
    guardar(carpeta, "04_laser", &im, &mut inf);

    // ---------------------------------------------------------- dibujo
    if let Some(mut lienzo) = Pixmap::new(d::e(300.0) as u32, d::e(180.0) as u32) {
        lienzo.fill(d::c("#FFFFFF"));
        letras::escribir(
            &mut lienzo.as_mut(),
            d::ef(40.0),
            d::ef(40.0),
            "Texto resaltado",
            letras::Letra::Ui,
            d::ef(16.0),
            d::c("#1E222C"),
            letras::H::Izq,
            letras::V::Medio,
        );
        anotacion::muestra(&mut lienzo, aj.grosor);
        guardar(carpeta, "06_trazos", &lienzo, &mut inf);
    }
    let g = format!("{} px", aj.grosor);
    let partes = [
        Parte::Color(&color),
        Parte::Fuerte(anotacion::nombre_herramienta("pen")),
        Parte::Suave(&g),
        Parte::Sep,
        Parte::Tecla("1-6", "color"),
        Parte::Tecla("Ctrl+Z", "deshacer"),
        Parte::Tecla("Ctrl+Y", "rehacer"),
        Parte::Tecla("Supr", "borrar todo"),
        Parte::Tecla("Ctrl+S", "guardar foto"),
    ];
    let (im, donde, boton) = d::pastilla(sw, &partes, ("Volver al mouse", "Esc"));
    guardar(carpeta, "06b_pastilla_dibujo", &im, &mut inf);
    inf.chequeo(
        boton.0 >= donde.0 && boton.2 <= donde.0 + im.width() as i32,
        &format!("el botón de la pastilla queda dentro de ella ({boton:?})"),
    );

    // ---------------------------------------------------------- lupa
    let f = lupa::texto_factor(aj.zoom_inicial as f32);
    let partes = [
        Parte::Fuerte("Lupa"),
        Parte::Suave(&f),
        Parte::Sep,
        Parte::Tecla("Rueda", "acercar o alejar"),
        Parte::Suave("mueve el mouse para recorrer"),
    ];
    let (im, _, _) = d::pastilla(sw, &partes, ("Salir", "Esc"));
    guardar(carpeta, "08_pastilla_lupa", &im, &mut inf);
    if let (Some(foto), Some(mut vista)) = (win::Dib::foto_de_pantalla(), win::Dib::nuevo(sw, sh)) {
        let (uw, uh) = (sw as usize, sh as usize);
        let mut veces = Vec::new();
        for (i, f) in [2.0f32, 2.5, 3.0, 4.0, 8.0, 1.0].iter().enumerate() {
            let reg = lupa::region(sw, sh, *f, sw / 3 + i as i32 * 40, sh / 3);
            let t = Instant::now();
            lupa::agrandar(foto.bytes_ref(), uw, reg, vista.bytes(), uw, uh);
            veces.push(ms(t));
        }
        // El primero estrena la memoria de la vista: se cuenta aparte.
        let peor = veces[1..].iter().cloned().fold(0.0, f64::max);
        inf.chequeo(peor < 16.0, &format!("lupa: agrandar un cuadro tarda {peor:.1} ms el peor (antes ~70 ms)"));
        let lista: Vec<String> = veces.iter().map(|v| format!("{v:.1}")).collect();
        inf.nota(&format!("cuadros al 2; 2,5; 3; 4; 8 y 1x: {} ms", lista.join(" / ")));
        // Un recorte de un cuadro al 2,5x, para mirar el suavizado.
        let reg = lupa::region(sw, sh, 2.5, sw / 2, sh / 2);
        lupa::agrandar(foto.bytes_ref(), uw, reg, vista.bytes(), uw, uh);
        let (cw, ch) = (uw.min(900), uh.min(600));
        if let Some(mut recorte) = Pixmap::new(cw as u32, ch as u32) {
            let datos = vista.bytes_ref();
            for (y, fila) in recorte.data_mut().chunks_exact_mut(cw * 4).enumerate() {
                for (x, px) in fila.chunks_exact_mut(4).enumerate() {
                    let o = ((y + uh / 2 - ch / 2) * uw + x + uw / 2 - cw / 2) * 4;
                    px.copy_from_slice(&[datos[o + 2], datos[o + 1], datos[o], 255]);
                }
            }
            guardar(carpeta, "08b_lupa_recorte_2_5x", &recorte, &mut inf);
        }
    }

    // ---------------------------------------------------------- aviso
    let im = d::imagen_aviso("PunteroDidactico está listo", "Ctrl+Alt+M muestra la barra · Ctrl+Alt+O la configuración");
    guardar(carpeta, "11_aviso", &im, &mut inf);

    // ---------------------------------------------------------- Configuración
    let nombres = ["general", "atajos", "herramientas", "guia"];
    let (cw, ch) = (crate::ui::e(900.0), crate::ui::e(680.0));
    let mut peor: f64 = 0.0;
    for tema in ["claro", "oscuro"] {
        let mut a = aj.clone();
        a.tema = tema.into();
        // Una con cada opción de «Mientras dibujas, la pantalla».
        a.dibujo_en_vivo = tema == "oscuro";
        for (s, nombre) in nombres.iter().enumerate() {
            let mut c = config::Config::sin_ventana(s);
            let t = Instant::now();
            let im = c.dibujar(&a, &[], cw, ch);
            peor = peor.max(ms(t));
            if let Some(im) = im {
                guardar(carpeta, &format!("20_config_{tema}_{nombre}"), &im, &mut inf);
            }
        }
    }
    {
        let mut a = aj.clone();
        a.tema = "claro".into();
        let mut c = config::Config::sin_ventana(1);
        c.capturando = Some(1);
        // Con un atajo que otro programa ya usa y el mouse sobre un botón.
        if let Some(im) = c.dibujar(&a, &["Ctrl+Alt+Z".to_string()], cw, ch) {
            guardar(carpeta, "21_config_capturando", &im, &mut inf);
        }
        let mut c = config::Config::sin_ventana(0);
        c.raton = Some((crate::ui::e(60.0), crate::ui::e(140.0)));
        let t = Instant::now();
        let _ = c.dibujar(&a, &[], cw, ch);
        // La segunda vez ya tiene las letras guardadas.
        let t2 = Instant::now();
        let im = c.dibujar(&a, &[], cw, ch);
        inf.nota(&format!(
            "Configuración: dibujarla entera {:.1} ms la primera vez, {:.1} ms después (peor sección nueva {:.1} ms)",
            t2.duration_since(t).as_secs_f64() * 1000.0,
            ms(t2),
            peor
        ));
        if let Some(im) = im {
            guardar(carpeta, "22_config_mouse_en_atajos", &im, &mut inf);
        }
    }

    let (ws, privada, pico) = win::memoria();
    let _ = writeln!(inf.texto, "\nRAM: {ws:.1} MB en uso, {privada:.1} MB privada, pico {pico:.1} MB");
    let _ = writeln!(inf.texto, "todo en {:.0} ms", ms(t0));
    let _ = writeln!(inf.texto, "\n{}", if inf.fallas == 0 { "Todo bien".to_string() } else { format!("{} FALLAS", inf.fallas) });
    let _ = std::fs::write(carpeta.join("resultado.txt"), &inf.texto);
    if inf.fallas == 0 {
        0
    } else {
        1
    }
}
