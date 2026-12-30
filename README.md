# PunteroDidactico

Puntero láser con estela, marcador, resaltador, figuras y lupa para dar clase o presentar sobre cualquier programa de Windows (PowerPoint, navegador, PDF, aulas virtuales).

Aplicación gratuita, 100 % local, sin cuentas ni conexión a internet, escrita en **Rust** con Win32 directo y `tiny-skia`: un solo ejecutable nativo (~2,5 MB) que abre en ~50 ms y consume menos de 4 MB de memoria en reposo.

## Descarga (Windows 10 y 11 de 64 bits)

Descarga la versión más reciente desde la página de [Releases](https://github.com/samuelzapatajurado/punterodidactico/releases/latest):

- **Instalador (`PunteroDidactico_Setup_v4.1.0.exe`):** instala la app en tu cuenta de usuario (no requiere permisos de administrador) y crea los accesos directos en el Menú Inicio y el Escritorio.
- **Versión portable (`PunteroDidactico_v4.1.0_Portable.zip`):** descomprime y ejecuta `PunteroDidactico.exe` sin instalar nada (ideal para computadores compartidos en salones de clase).

Más información en [menteconciencia.com/apps/punterodidactico](https://menteconciencia.com/apps/punterodidactico).

> **Aviso de Windows SmartScreen:** como es software libre independiente sin certificado comercial de pago, Windows Defender SmartScreen puede mostrar una alerta preventiva la primera vez. Si descargaste el archivo desde este repositorio o desde `menteconciencia.com`, haz clic en **Más información** y luego en **Ejecutar de todas formas**.

## Funciones principales

- **Barra flotante discreta:** siempre visible sin robar el foco a PowerPoint; se ubica a la derecha, a la izquierda o arriba, en tres tamaños, se atenúa cuando no la usas y recuerda dónde la arrastraste.
- **Puntero láser con estela:** punto luminoso en vivo (los clics pasan a la presentación si apagas la estela); con la estela activa, mantener clic izquierdo dibuja un rastro que se borra solo, igual que en PowerPoint.
- **Dibujo sobre cualquier pantalla:** marcador, resaltador con mezcla multiplicativa (el texto debajo sigue siendo legible), rectángulo, flecha, borrador, deshacer y rehacer (también lo borrado), borrar todo y guardado de captura anotada en PNG (`Imágenes\PunteroDidactico`). Desde la 4.1 se elige si la pantalla se queda quieta mientras dibujas o sigue en vivo, para rayar sobre un video sin detenerlo; se cambia con un botón de la barra, y en vivo la rueda y el clic derecho siguen funcionando en el programa de abajo.
- **Lupa fluida:** aumento inicial configurable (2×, 3× o 4×) con zoom continuo mediante la rueda del mouse (1× a 8×).
- **Configuración instantánea:** tema claro, oscuro o según Windows, personalización de colores, grosores, atajos globales (capturados presionando la combinación) y opción de inicio automático con Windows.

## Atajos de teclado por defecto

Todos los atajos globales se pueden personalizar desde **Configuración › Atajos de teclado**:

| Atajo | Acción |
|---|---|
| `Ctrl+Alt+M` | Mostrar o esconder la barra |
| `Ctrl+Alt+L` | Puntero láser (mantén el clic izquierdo para la estela) |
| `Ctrl+Alt+P` | Marcador |
| `Ctrl+Alt+H` | Resaltador |
| `Ctrl+Alt+R` | Rectángulo |
| `Ctrl+Alt+F` | Flecha |
| `Ctrl+Alt+B` | Borrador |
| `Ctrl+Alt+Z` | Lupa |
| `Ctrl+Alt+O` | Abrir la configuración |
| `Ctrl+Alt+Q` | Cerrar el programa |

**Mientras dibujas:** `1` a `6` cambian el color, `+` y `-` el grosor, `P H R F B` cambian de herramienta, `Ctrl+Z` deshace, `Ctrl+Y` rehace, `Supr` borra todo, `Ctrl+S` guarda una foto en PNG y `Esc` vuelve al mouse. En la lupa, la rueda del mouse acerca o aleja y `Esc` sale.

## Requisitos y notas

- **Sistema operativo:** Windows 10 (1903 o superior) o Windows 11 de 64 bits. No requiere GPU ni dependencias externas.
- **Proyectores y monitores múltiples:** la versión 4.1.0 opera sobre el **monitor principal**. Si presentas con proyector o pantalla externa, usa Windows en modo **Duplicar** (`Win+P`).
- **Ajustes y registros:** los ajustes se guardan en `%APPDATA%\PunteroDidactico\ajustes.json` y cualquier error inesperado en `%APPDATA%\PunteroDidactico\errores.log`.

## Compilar desde el código fuente

Requiere Rust (toolchain `stable-x86_64-pc-windows-gnu` o `stable-x86_64-pc-windows-msvc`):

```powershell
cd rust
cargo test --release
cargo build --release
```

El ejecutable queda en `rust/target/release/PunteroDidactico.exe` con su icono, metadatos de versión y manifiesto DPI incrustados automáticamente por `rust/build.rs`.

### Pruebas automatizadas

- Pruebas unitarias: `cargo test --release`
- Renderizado de componentes y tiempos sin abrir ventanas: `PunteroDidactico.exe --fotos <carpeta>`
- Pruebas de interfaz en escritorio oculto de Windows (requiere Python + Pillow): `python pruebas/prueba_rust_oculta.py <ruta_exe> <carpeta>`
- Los dos modos de dibujar, la rueda, deshacer y rehacer, en la pantalla real (usa el mouse unos 20 segundos): `python pruebas/prueba_rust_en_vivo.py <ruta_exe> <carpeta>`

## Licencia y atribución

Distribuido bajo licencia **MIT** (ver [LICENSE](LICENSE)). Las licencias de las bibliotecas de terceros y la tipografía Source Sans 3 están documentadas en [AVISOS_DE_TERCEROS.md](AVISOS_DE_TERCEROS.md) y en la carpeta `licencias/`.

## Cómo citar

Ver [CITATION.cff](CITATION.cff):

> Zapata-Jurado, S. (2026). *PunteroDidactico: puntero láser, marcador, resaltador y lupa para dar clase en Windows* (Versión 4.1.0) [Software de computación]. https://github.com/samuelzapatajurado/punterodidactico
