# Avisos de terceros

PunteroDidactico es de Samuel Zapata Jurado y se distribuye bajo la licencia MIT
(archivo `LICENSE`). El ejecutable `PunteroDidactico.exe` incluye además piezas
de terceros con licencias permisivas, cuyos textos completos están en la carpeta
`licencias/`.

## Piezas incluidas en PunteroDidactico 4.0 (Rust)

| Pieza | Uso en la aplicación | Licencia | Texto |
|---|---|---|---|
| Biblioteca estándar de Rust | Lenguaje y biblioteca estándar | MIT (o Apache-2.0) | `licencias/Rust_y_librerias.txt` |
| tiny-skia 0.11 | Renderizado de la barra, iconos, láser, trazos y Configuración | BSD de 3 cláusulas | `licencias/Rust_y_librerias.txt` |
| ttf-parser 0.25 | Lectura de contornos tipográficos | MIT (o Apache-2.0) | `licencias/Rust_y_librerias.txt` |
| windows y windows-sys (Microsoft) | Llamadas nativas de Windows (ventanas, atajos, mouse, COM, pantalla) | MIT (o Apache-2.0) | `licencias/Rust_y_librerias.txt` |
| serde_json y dependencias | Lectura y guardado de `ajustes.json` | MIT (o Apache-2.0) | `licencias/Rust_y_librerias.txt` |
| png, flate2, miniz_oxide y dependencias | Guardado de capturas anotadas en PNG | MIT, Zlib o BSD-2-Clause | `licencias/Rust_y_librerias.txt` |
| Rutinas de arranque de MinGW-w64 y libgcc | Arranque nativo del ejecutable Windows | Dominio público, Zope 2.1 y GPL 3 con excepción de runtime de GCC 3.1 | `licencias/Rust_y_librerias.txt` |
| Source Sans 3 (Adobe) | Tipografía de la ventana de Configuración (incrustada en el `.exe`) | SIL Open Font License 1.1 | `licencias/SourceSans3_OFL.txt` |

En `licencias/Rust_y_librerias.txt` figura el listado completo de crates con su
versión exacta y el texto de cada licencia. Cuando una biblioteca ofrece doble
licencia (por ejemplo MIT o Apache-2.0), se elige la licencia MIT.

## Tipografías

La fuente **Source Sans 3** se incluye sin modificaciones (en `fuentes/` y
compilada dentro del `.exe`). La licencia SIL OFL 1.1 permite redistribuirla con
el programa, pero no venderla por separado. «Source» es una marca registrada de
Adobe.

Las tipografías usadas al escribir sobre las capas flotantes (Segoe UI y
Consolas) son las del propio sistema operativo Windows y no se distribuyen con
el programa.
