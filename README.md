# Explorador de archivos

Explorador de archivos de escritorio inspirado en el Explorador de Windows 11, pensado para funcionar en Windows 10/11 y en distribuciones Linux. Trabaja sobre el sistema de archivos real: nada de operaciones simuladas.

La especificación completa está en [docs/ESPECIFICACION.md](docs/ESPECIFICACION.md).

## Stack

**Tauri 2** (backend en Rust) con **React 19 + TypeScript** (Vite) en la interfaz. Iconos de interfaz: Fluent UI System Icons. Pruebas: `cargo test` y Vitest.

## Puesta en marcha

Requisitos en Ubuntu/Debian (una sola vez):

```bash
sudo apt update && sudo apt install -y libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev pkg-config
```

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

En Windows: Microsoft C++ Build Tools, WebView2 (ya viene en Windows 11) y Rust. Ver <https://tauri.app/start/prerequisites/>.

| Comando | Qué hace |
|---|---|
| `npm install` | Instala las dependencias de la interfaz |
| `npm run tauri dev` | Abre la aplicación de escritorio con recarga en caliente |
| `npm run tauri build` | Genera el instalador (`.deb`, `.AppImage`, `.msi`…) |
| `npm test` | Pruebas de la interfaz (historial, selección, rectángulo, ordenación, formato) |
| `npm run test:rust` | Pruebas del backend (listado, rutas, unidades, operaciones, copias, miniaturas) |
| `npm run dev` | Solo la interfaz en el navegador; sin acceso a disco, lo indica en pantalla |

## Estado: fase 2 en curso

Funciona de verdad (no es maqueta):

- Ventana sin marco con barra de título propia: pestañas, arrastre, doble clic para maximizar y botones de ventana.
- Pestañas con historial independiente: nueva, cerrar (clic central incluido), duplicar, cambiar con Ctrl+Tab. La app siempre arranca en Inicio.
- La ventana recuerda su tamaño, posición y si estaba maximizada (en Wayland el compositor decide la posición, así que allí solo se restauran el tamaño y el maximizado).
- Navegación: atrás, adelante (también con los botones laterales del ratón), subir, actualizar, migas de pan clicables y barra de direcciones editable (acepta `~`, rutas pegadas, «Este equipo» e «Inicio»; si la ruta es un archivo, lo abre).
- Inicio con las carpetas del usuario (cada una con su icono de color) y Este equipo con las unidades reales y su espacio libre.
- Vistas Iconos muy grandes, grandes, medianos y Detalles (Ctrl+Mayús+1/2/3/6, o Ctrl + rueda del ratón, que recorre 15 tamaños de 32 a 256 px y por debajo pasa a Detalles; el menú Ver mantiene sus tres tamaños); ordenar por columna; elementos ocultos. En las vistas de iconos cada elemento tiene su hueco y las fotos apaisadas se apoyan justo encima de su nombre, como en el Explorador.
- **Propiedades** (Alt+Entrar, menú contextual o «Ver más»): tipo, ubicación, tamaño real, contenido de carpetas, fechas y atributos; sin selección, las de la carpeta abierta. En Windows, el botón «Propiedades de Windows…» abre además la ventana del sistema (Seguridad, Detalles, versiones anteriores…).
- El tipo de cada archivo para miniaturas y giros se deduce de su contenido, no de la extensión (hay SVG guardados como «.webp»). Los fallos de miniatura transitorios no se recuerdan y los demás caducan a las 24 h.
- **Miniaturas reales** en las vistas de iconos y, en pequeño, también en Detalles. En Windows las da el Shell, igual que en el Explorador: fotos (también HEIC o RAW si hay códec), vídeo, PDF, documentos de Office, carátulas de música y lo que añadan los programas instalados. En Linux se reutiliza la caché del escritorio y, si no hay miniatura, se generan con los generadores instalados (imágenes, SVG, WebP, PDF, vídeo, fuentes) dentro de un entorno aislado con bubblewrap, con los mismos nombres de archivo que usa GNOME para que los perfiles de AppArmor de Ubuntu los permitan (si bubblewrap no está o el sistema no le deja crear su entorno —contenedores, Debian con los espacios de nombres sin privilegios desactivados— los generadores se ejecutan directamente, como en KDE, con el mismo límite de tiempo); si hay varios generadores para un tipo y el primero falla, se prueba el siguiente. Las miniaturas se piden solo para lo que está a la vista (lo que sale de la vista deja la cola) y un «sin miniatura» se vuelve a preguntar al rato, por si era pasajero. Diagnóstico en Linux: `EXPLORADOR_THUMB_DEBUG=1 npm run tauri dev` muestra la orden y los errores de cada generador.
- **Iconos propios de los programas**: los .exe (y .scr, .cpl) muestran su icono en todas las vistas, también en Detalles. En Windows lo da el Shell, que también cubre accesos directos (.lnk, .url) e instaladores (.msi); en Linux se lee directamente del ejecutable (formato PE), sin depender de Wine. Los lanzadores .desktop de Linux muestran el icono que declaran, sacado del tema de iconos.
- **Vista previa de las carpetas**, como en Windows 11: en las vistas de iconos cada carpeta deja asomar hasta dos miniaturas de lo que contiene (fotos, vídeos, PDF…; la de detrás algo girada) o, si solo tiene otros archivos, una hoja con renglones; las vacías se ven cerradas. Se calcula solo para las carpetas a la vista, mirando como mucho sus primeros 400 elementos.
- **Copiar, cortar y pegar con otras aplicaciones** (Ctrl+C / Ctrl+X / Ctrl+V o el menú): los archivos van al portapapeles del sistema. En Windows con los formatos del Explorador (`CF_HDROP` y «Preferred DropEffect»); en Linux mediante GTK, en X11 y Wayland, con los de GNOME (`x-special/gnome-copied-files`), KDE (`text/uri-list` y `application/x-kde-cutselection`) y las rutas como texto. Lo copiado en otra aplicación se pega aquí; tras pegar lo cortado, el portapapeles se vacía como en el Explorador. Lo de dentro de un comprimido solo se pega dentro de la app.
- **ZIP y RAR como carpetas** (solo lectura, como en Windows 11): doble clic para entrar, navegar por dentro con migas de pan, abrir un archivo suelto (se extrae a una carpeta temporal), **Extraer todo** a una carpeta nueva junto al comprimido y copiar elementos hacia fuera con Ctrl+C / Ctrl+V, con progreso y conflictos. Las rutas con `..` dentro del comprimido se ignoran al extraer. RAR usa la biblioteca oficial UnRAR de RARLAB (solo extrae; crear RAR no es posible sin WinRAR).
- Selección con clic, Ctrl, Mayús, Ctrl+A, teclado y **rectángulo arrastrando con el ratón** desde una zona vacía (con desplazamiento automático y Ctrl para alternar).
- **Operaciones con archivos**: nueva carpeta y nuevo documento de texto (con el nombre listo para editar), cambiar nombre en el sitio (F2; avisa si cambia la extensión), cortar, copiar y pegar (Ctrl+X/C/V, también entre pestañas), papelera (Supr) y eliminación permanente con confirmación (Mayús+Supr).
- Copiar y mover con **progreso real** y cancelación, en segundo plano. Conflictos: reemplazar (combina carpetas), omitir o conservar ambos. Pegar en la misma carpeta crea «nombre - copia». Mover entre unidades copia y borra solo si todo salió bien.
- **Arrastrar y soltar** con el arrastre del sistema: saca archivos a cualquier aplicación (escritorio, navegador, Explorador de Windows, gestor de archivos de Linux), suéltalos desde otra aplicación o muévelos a una subcarpeta o a la barra lateral. Como en el Explorador, en la misma unidad se mueve y a otra se copia; Ctrl copia y Mayús mueve.
- **La carpeta abierta se actualiza sola** cuando otra aplicación la cambia (borrar una foto en el Visor de fotos, una descarga que termina, el Explorador de Windows…): se vigila con `ReadDirectoryChangesW` en Windows e `inotify` en Linux, y además se relee al volver a la ventana. Si la carpeta abierta se borra, se pasa a la que la contenía.
- Abrir archivos con la aplicación predeterminada del sistema; carpetas en la misma pestaña o en otra (clic central). Si el **Visor de fotos** (`../visor-fotos`) es la aplicación predeterminada de fotos o vídeos, el explorador lo abre pasándole el orden de la vista, y el visor recorre la carpeta en ese mismo orden; si la predeterminada es otra aplicación, se respeta.
- Filtro por nombre dentro de la carpeta actual (la búsqueda en subcarpetas es la fase 5).
- **Menú contextual de archivos al estilo Windows 11**: barra de acciones rápidas (Cortar, Copiar, Cambiar nombre, Compartir, Eliminar) y debajo Abrir, **Abrir con** (aplicaciones instaladas y compatibles, la predeterminada primero. En Linux, «Elegir otra aplicación…» abre la lista completa con búsqueda, la opción «Usar siempre» —que fija la predeterminada con xdg-mime— y «Buscar otra aplicación en el equipo…» para elegir un programa, una AppImage o un .desktop; en Windows abre el diálogo del propio sistema, con todas las aplicaciones y «Usar siempre esta aplicación»), **Compartir con** (en Windows, la hoja Compartir del sistema; en Linux, Bluetooth, o correo si hay un cliente que admita adjuntos; también desde el botón Compartir de la barra), **Establecer como fondo de escritorio** y **Rotar** (imágenes), **Añadir a favoritos** (aparecen en Inicio), **Comprimir en** (ZIP propio; RAR y 7z si su programa está instalado; «Más formatos» abre el diálogo del Gestor de archivadores si está instalado), Copiar como ruta, **Propiedades** y «Mostrar más opciones» con el menú completo (también con Mayús+clic derecho). Si WinRAR (o, en Linux, las herramientas `rar`/`unrar` de RARLAB) está instalado, aparece el submenú **WinRAR**: Extraer ficheros… (eligiendo carpeta), Extraer aquí, Extraer en «nombre/», Añadir al archivo… (nombre y formato), Añadir a «nombre.rar» y Añadir a «nombre.zip». Se adapta al tipo y a la selección múltiple. Atajos: Alt+Entrar (Propiedades), Mayús+F10 o tecla de menú.
- **Estilo Boreal**, el mismo de Respiro: grafito con costuras de 1 px, un único color de señal (selección, pestaña activa, progreso, unidades) y rosa solo para lo destructivo. Tamaños, fechas, espacio libre y barra de estado van en **JetBrains Mono** (incluida, licencia SIL OFL 1.1 en `src/assets/fonts`).
- **Opciones** (Ver más → Opciones…, o `Ctrl+,`):
  - **Modo**: sistema, claro u oscuro.
  - **Color**: Boreal (el verde de serie), **el del sistema** o **uno personalizado** (paleta, código #RRGGBB o selector de color). El del sistema es el color de énfasis de Windows o el de acento del escritorio en Linux (GNOME 47+ o KDE). Del color elegido se derivan los demás tonos con contraste suficiente en claro y oscuro.
  - Se guarda entre sesiones y se aplica antes del primer pintado, sin destellos.
- Columnas y panel lateral que se compactan en ventanas estrechas.
- Animaciones breves con el ratón (cambios de fondo, contenido que aparece, miniaturas en fundido, menús que crecen desde el cursor, nombre completo que se despliega sin mover la cuadrícula) e instantáneas al usar el teclado. Con «movimiento reducido» en el sistema se quedan solo los fundidos.

Visible pero deshabilitado, con un tooltip que dice en qué fase llega: Red.

Limitaciones conocidas de esta fase:

- Todavía no hay deshacer (Ctrl+Z), arrastrar y soltar, ni vista de la Papelera para restaurar.
- «Abrir con» en Linux muestra los nombres de las aplicaciones tal como vienen en sus archivos .desktop (en Ubuntu muchas traducciones están aparte, así que algunas salen en inglés). En Windows, «Elegir otra aplicación…» trabaja con un archivo cada vez (es el diálogo del sistema) y la aplicación predeterminada solo se puede fijar desde ese diálogo: Windows no deja hacerlo a los programas.
- Crear RAR necesita el programa `rar` de RARLAB (`sudo apt install rar`, repositorio multiverse); `unrar` solo sirve para extraer. Girar WebP guarda sin pérdida, así que el archivo puede crecer.
- Comprimidos: aún no se admiten 7z, TAR ni archivos protegidos con contraseña (se avisa con un mensaje claro); tampoco se puede añadir nada a un comprimido.

## Hoja de ruta

| Fase | Contenido |
|---|---|
| 2 (resto) | Deshacer, arrastrar y soltar, vista de la Papelera con restaurar y vaciar |
| 3 | Panel de detalles, ventana de Propiedades, vista previa (imágenes, texto, PDF, vídeo) |
| 4 | Resto de vistas (iconos pequeños, lista, mosaicos, contenido), agrupación, columnas configurables, virtualización para carpetas enormes, recientes, anclar en Acceso rápido, reordenar pestañas arrastrando, varias ventanas |
| 5 | Búsqueda en subcarpetas con filtros avanzados e historial |
| 6 | Integraciones de nivel B y C: red, OneDrive, permisos |

## Estructura

```
explorador-archivos/
├── docs/ESPECIFICACION.md   especificación funcional completa
├── src-tauri/               backend en Rust
│   ├── capabilities/        permisos de la ventana (mínimos)
│   └── src/
│       ├── commands.rs      comandos que invoca la interfaz; E/S en hilos aparte
│       ├── listing.rs       lectura de carpetas y metadatos
│       ├── paths.rs         migas de pan y resolución de rutas escritas
│       ├── places.rs        carpetas del usuario y unidades
│       ├── ops.rs           crear, renombrar, papelera, borrado permanente
│       ├── transfer.rs      copiar y mover con progreso, conflictos y cancelación
│       ├── clipboard.rs     archivos en el portapapeles del sistema (Windows y Linux)
│       ├── thumbs.rs        miniaturas e iconos de programas: Shell, caché del sistema, generadores aislados
│       ├── pe_icon.rs       icono incrustado en un .exe (formato PE), para Linux
│       ├── win.rs           Shell de Windows: miniaturas, iconos, «Abrir con», fondo, Compartir
│       ├── viewer.rs        Abrir fotos y vídeos en el Visor de fotos con el orden de la vista
│       ├── watcher.rs       Vigilar la carpeta abierta para que se actualice sola
│       ├── dragdrop.rs      Arrastrar archivos fuera y decidir mover o copiar al soltar
│       ├── archive.rs       ZIP y RAR: listar, extraer, abrir sueltos; crear ZIP/RAR/7z
│       ├── apps.rs          «Abrir con»: .desktop, tipos MIME y mimeapps.list (Linux); Shell (Windows)
│       ├── system.rs        compartir, fondo de pantalla, compresores disponibles
│       ├── images.rs        girar imágenes conservando EXIF
│       ├── props.rs         propiedades: tamaños, fechas, permisos
│       ├── xdg.rs           utilidades freedesktop compartidas
│       └── error.rs         errores con mensajes para el usuario
└── src/                     interfaz en React
    ├── App.tsx              composición, atajos y menús contextuales
    ├── components/          barra de título, navegación, comandos, panel lateral…
    ├── views/               Inicio, Este equipo y contenido de carpeta
    ├── state/               pestañas e historial, ubicaciones, portapapeles y copias
    ├── hooks/               carga de carpetas
    ├── lib/                 API, tipos, selección, ordenación, formato, preferencias
    ├── lib/appearance.ts    modo claro/oscuro y color de la luz (Boreal, del sistema o personalizado)
    ├── assets/fonts/        JetBrains Mono y su licencia
    └── styles.css           tokens Boreal (estilo de Respiro) y estilos
```

## Alcance: qué es nativo y qué necesita integración

La especificación exige no presentar como implementado algo que solo sea visual. Esta clasificación sirve de guía para eso: cada función de la interfaz que dependa de los niveles B o C tiene que comprobar si está disponible y, si no lo está, mostrarse deshabilitada o con un aviso, nunca como un botón que no hace nada.

### Nivel A: multiplataforma con APIs estándar

Se implementa una vez y funciona igual en Windows y Linux.

- Listar directorios; crear, copiar, mover, renombrar y duplicar archivos y carpetas; borrado permanente.
- Metadatos básicos: tamaño, fecha de modificación y de acceso. La fecha de creación depende del sistema de archivos (en Linux requiere `statx` y un FS que la guarde, como ext4 o btrfs).
- Vigilar cambios en carpetas (inotify en Linux, ReadDirectoryChangesW en Windows, ambos detrás de una sola librería).
- Progreso y cancelación de copias, conflictos de nombres, deshacer/rehacer de las operaciones propias.
- Pestañas, historial, vistas, ordenamiento, agrupación, selección, atajos, temas y preferencias persistentes.
- Búsqueda recorriendo el árbol de carpetas, con filtros por nombre, extensión, tamaño y fechas.
- Vista previa de imágenes, texto y PDF (con pdf.js); vídeo según los códecs del webview.
- Miniaturas de imágenes; metadatos ricos (EXIF, duración, dimensiones) mediante librerías.
- Comprimir y extraer ZIP. RAR solo extraer; crear RAR exige el software propietario de WinRAR.

### Nivel B: implementable, pero con código distinto por sistema

| Función | Windows | Linux |
|---|---|---|
| Papelera (enviar, listar, restaurar, vaciar) | Shell API (`IFileOperation`), `$Recycle.Bin` | Especificación freedesktop Trash (`~/.local/share/Trash`) |
| Unidades y espacio libre | `GetLogicalDrives`, `GetDiskFreeSpaceEx` | `/proc/mounts` + `statvfs`; udisks2 (D-Bus) para USB, ópticas y montaje |
| Carpetas conocidas (Escritorio, Descargas…) | `SHGetKnownFolderPath` | `xdg-user-dirs` |
| Archivos recientes | Carpeta Recent del usuario | `recently-used.xbel` |
| Abrir / Abrir con | `ShellExecute` y asociaciones del registro | `xdg-open`, `xdg-mime`, archivos `.desktop` |
| Iconos de aplicaciones y tipos | `SHGetFileInfo` | Tema de iconos freedesktop |
| Miniaturas de vídeo | Caché de miniaturas del sistema o ffmpeg | `~/.cache/thumbnails` o ffmpeg |
| Permisos (pestaña Seguridad) | ACL de NTFS | Permisos POSIX y ACL (`getfacl`): otro modelo, otra interfaz |
| Atributos (oculto, solo lectura…) | Atributos de archivo de Windows | Archivos con punto, bits de permiso |
| Imprimir | Verbo `print` de `ShellExecute` | CUPS (`lp`) |
| Establecer como fondo de pantalla | `SystemParametersInfo` | Distinto en cada escritorio (GNOME, KDE, XFCE…) |
| Red: recursos compartidos | Rutas UNC, APIs `WNet` | gvfs/smbclient; descubrimiento con Avahi |
| Rutas largas | Prefijo `\\?\` y manifiesto `longPathAware` | Sin límite práctico |

### Nivel C: depende de servicios externos o puede no existir

Se muestran solo si se detecta soporte; si no, aparecen como no disponibles.

- **OneDrive**: en Windows el estado de sincronización se lee de los atributos de marcador de posición (Cloud Files API). En Linux no hay cliente oficial ni estado estándar.
- **Versiones anteriores**: Windows usa instantáneas VSS o el Historial de archivos; en Linux dependería de snapshots de Btrfs/ZFS o Timeshift. Fuera del alcance inicial.
- **Compartir**: Windows tiene el panel de compartir del sistema (WinRT); en Linux, xdg-desktop-portal ofrece muy poco. Probablemente parcial.
- **"Mostrar más opciones"** (menú clásico con extensiones de terceros): en Windows exige alojar `IContextMenu` del Shell; en Linux no existe un equivalente estándar. Posiblemente no se implemente.
- **Personalizar carpeta** (icono, imagen): `desktop.ini` en Windows; en Linux solo hay metadatos propios de cada escritorio.
- **Búsqueda indexada**: Windows Search o Tracker/Baloo en Linux. La primera versión usa búsqueda por recorrido (nivel A).

## Notas de diseño

- Iconografía: usar [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (licencia MIT). Los iconos del Shell de Windows y Segoe Fluent Icons no son redistribuibles.
- Tipografía: Segoe UI Variable en Windows (ya instalada en el sistema, no se empaqueta). En Linux, la fuente del sistema con alternativa a Inter o Noto Sans. Las cifras usan JetBrains Mono, incluida.
- Estilo: Boreal, el sistema visual de Respiro (`Respiro/DESIGN.md`). En claro el botón principal es tinta y el color se reserva para la señal. El color del sistema lo lee el comando `system_accent` (`src-tauri/src/system.rs`): en Windows, `AccentColor` de DWM; en Linux, `kdeglobals` o `gsettings … accent-color`.
- Barra de título propia: ventana sin marco, con los controles de ventana dibujados por la app y sus zonas de arrastre.
