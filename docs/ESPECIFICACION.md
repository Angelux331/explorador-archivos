# ESPECIFICACIÓN COMPLETA — WINDOWS 11 FILE EXPLORER

## 1. OBJETIVO GENERAL

Desarrollar un explorador de archivos de escritorio inspirado en el Explorador de archivos nativo de Windows 11, 10 y todas las distribuciones de linux.

La aplicación debe ofrecer una experiencia de administración de archivos y carpetas moderna, intuitiva, rápida, organizada y visualmente consistente.

Debe replicar los principales patrones de interacción, navegación, organización, visualización y administración de archivos del Explorador de Windows 11.

No debe ser simplemente un gestor de archivos básico. Debe sentirse como un explorador de archivos de un sistema operativo real.

La aplicación debe contemplar:
- Navegación entre unidades, carpetas y directorios.
- Administración de archivos y carpetas.
- Visualización de diferentes formatos.
- Búsqueda de archivos.
- Selección múltiple.
- Operaciones de copiar, cortar, pegar, mover y eliminar.
- Ordenamiento y agrupación.
- Vistas personalizables.
- Paneles de navegación y detalles.
- Menús contextuales.
- Pestañas.
- Historial de navegación.
- Acceso rápido.
- Integración con almacenamiento local.
- Atajos de teclado.
- Tema claro y oscuro.

---

## 2. ESTRUCTURA GENERAL DE LA INTERFAZ

La interfaz se divide en las siguientes áreas:

### 2.1. Barra superior de título

Ubicada en la parte superior de la ventana.

Contiene:
- Nombre de la ventana o ubicación actual.
- Controles de minimizar.
- Control de maximizar/restaurar.
- Control de cerrar.
- Opcionalmente, controles adicionales de ventana.

La barra debe ser discreta, minimalista y consistente

### 2.2. Barra de pestañas

Debajo de la barra de título.

Permite trabajar con múltiples ubicaciones dentro de una misma ventana.

Características:
- Cada pestaña representa una ubicación o carpeta.
- Mostrar el nombre de la carpeta actual.
- Permitir abrir una nueva pestaña.
- Permitir cerrar pestañas.
- Permitir cambiar entre pestañas.
- Permitir duplicar una pestaña.
- Mantener independiente el historial de navegación de cada pestaña.
- Permitir arrastrar pestañas para reorganizarlas.
- Permitir abrir una carpeta en una nueva pestaña.
- Mostrar una pestaña activa visualmente diferenciada.
- Recordar las pestañas abiertas cuando corresponda.

### 2.3. Barra de navegación

Ubicada debajo de las pestañas.

Incluye:

**Botón atrás:**
Regresa a la ubicación anterior.

**Botón adelante:**
Avanza a la siguiente ubicación del historial.

**Botón subir:**
Navega al directorio padre.

**Botón actualizar:**
Vuelve a cargar el contenido del directorio actual.

**Barra de direcciones:**
Muestra la ruta actual mediante segmentos interactivos.

Ejemplo:

Este equipo > Disco local (C:) > Usuarios > Usuario > Descargas

Cada segmento debe poder seleccionarse para navegar directamente a esa ubicación.

También debe permitir:
- Introducir una ruta manualmente.
- Copiar la ruta.
- Pegar una ruta.
- Navegar mediante Enter.
- Autocompletar directorios cuando sea posible.

**Cuadro de búsqueda:**

Ubicado en el extremo derecho.

Permite buscar archivos y carpetas dentro de la ubicación actual.

Debe contemplar:
- Búsqueda por nombre.
- Extensión.
- Tipo de archivo.
- Fecha de modificación.
- Tamaño.
- Filtros avanzados.
- Sugerencias de búsqueda.
- Historial de búsquedas.

---

## 3. BARRA DE COMANDOS

Es una de las áreas más importantes.

Se ubica debajo de la barra de navegación y contiene acciones contextuales.

### Acciones principales

**Nuevo:**
- Nueva carpeta.
- Nuevo documento de texto.
- Crear elementos adicionales según las aplicaciones disponibles.

**Cortar:**
Prepara los elementos seleccionados para moverlos.

**Copiar:**
Copia los elementos seleccionados.

**Pegar:**
Pega los elementos copiados o cortados.

**Cambiar nombre:**
Permite renombrar el elemento seleccionado.

**Compartir:**
Abre las opciones de compartir archivos.

**Eliminar:**
Elimina los elementos seleccionados.

**Ordenar:**
Permite organizar el contenido.

**Ver:**
Permite cambiar el modo de visualización.

**Más opciones:**
Abre acciones adicionales.

### Comportamiento contextual

La barra debe adaptarse a la selección.

Por ejemplo:
- Sin selección: mostrar acciones generales.
- Un archivo seleccionado: mostrar acciones disponibles para ese archivo.
- Una carpeta seleccionada: mostrar acciones específicas de carpetas.
- Varios elementos seleccionados: mostrar operaciones compatibles con selección múltiple.

Las acciones no disponibles deben aparecer deshabilitadas.

---

## 4. PANEL LATERAL DE NAVEGACIÓN

Ubicado a la izquierda.

Debe permanecer visible durante la navegación y permitir acceder rápidamente a las principales ubicaciones.

### 4.1. Inicio

Pantalla inicial del explorador.

Incluye:
- Acceso rápido.
- Archivos recientes.
- Archivos recomendados, si existe esta funcionalidad.
- Ubicaciones frecuentes.

### 4.2. Acceso rápido

Permite anclar carpetas importantes.

Ejemplos:
- Escritorio.
- Descargas.
- Documentos.
- Imágenes.
- Música.
- Vídeos.
- Carpetas personalizadas.

Características:
- Anclar carpetas.
- Desanclar carpetas.
- Reordenar accesos.
- Expandir carpetas.
- Mostrar ubicaciones frecuentes.

### 4.3. OneDrive

Si existe integración con OneDrive, mostrar:
- Carpeta personal.
- Estado de sincronización.
- Archivos disponibles localmente.
- Archivos almacenados en la nube.
- Estado de sincronización pendiente.
- Opciones de administración.

### 4.4. Este equipo

Representa el conjunto de ubicaciones y unidades disponibles.

Debe mostrar:
- Disco local (C:).
- Otras particiones.
- Unidades externas.
- Unidades USB.
- Unidades ópticas cuando existan.
- Ubicaciones de red.

Cada unidad puede mostrar:
- Nombre.
- Letra.
- Tipo de unidad.
- Capacidad total.
- Espacio utilizado.
- Espacio disponible.
- Indicador visual de almacenamiento.

### 4.5. Red

Permite visualizar equipos y recursos compartidos disponibles en la red local.

### 4.6. Elementos personalizados

Permitir agregar ubicaciones favoritas y carpetas frecuentes.

El panel debe permitir contraer y expandir secciones.

---

## 5. ÁREA PRINCIPAL DE CONTENIDO

Es el espacio central donde se muestran archivos y carpetas.

Debe adaptarse al directorio seleccionado.

### Información de cada elemento

Cada archivo o carpeta puede presentar:

- Icono representativo.
- Nombre.
- Fecha de modificación.
- Tipo.
- Tamaño.
- Estado de disponibilidad.
- Información adicional cuando corresponda.

### Carpetas

Las carpetas deben identificarse visualmente mediante iconos específicos.

Al abrirlas, el contenido debe reemplazar el directorio actual sin abrir una ventana adicional, salvo que el usuario lo solicite.

### Archivos

Los archivos deben mostrar iconos según su extensión y tipo.

Ejemplos:
- PDF.
- DOCX.
- XLSX.
- PPTX.
- TXT.
- JPG.
- PNG.
- SVG.
- MP3.
- MP4.
- ZIP.
- RAR.
- EXE.
- HTML.
- CSS.
- JS.
- PY.
- JAVA.
- SQL.

Cuando sea posible, utilizar miniaturas para imágenes y vídeos.

---

## 6. MODOS DE VISUALIZACIÓN

El usuario debe poder alternar entre diferentes vistas.

### 6.1. Iconos extragrandes

Muestra miniaturas grandes y nombres debajo.

Ideal para fotografías y contenido multimedia.

### 6.2. Iconos grandes

Presenta iconos grandes en una cuadrícula.

### 6.3. Iconos medianos

Vista equilibrada entre tamaño e información.

### 6.4. Iconos pequeños

Permite visualizar muchos elementos en poco espacio.

### 6.5. Lista

Presenta los archivos en filas compactas.

Cada fila incluye icono y nombre.

### 6.6. Detalles

Muestra una tabla con columnas.

Columnas predeterminadas:
- Nombre.
- Fecha de modificación.
- Tipo.
- Tamaño.

Permitir:
- Ordenar por columna.
- Redimensionar columnas.
- Ocultar columnas.
- Mostrar columnas adicionales.
- Cambiar el orden de las columnas.

### 6.7. Mosaicos

Presenta los elementos mediante bloques con información adicional.

### 6.8. Contenido

Muestra información más detallada de cada elemento, incluyendo metadatos disponibles.

El sistema debe recordar la vista elegida por ubicación o carpeta, cuando sea posible.

---

## 7. ORDENAMIENTO Y AGRUPACIÓN

Permitir ordenar por:

- Nombre.
- Fecha de modificación.
- Tipo.
- Tamaño.
- Fecha de creación.
- Fecha de acceso, si está disponible.

Cada criterio debe permitir orden ascendente y descendente.

### Agrupar por

- Nombre.
- Fecha de modificación.
- Tipo.
- Tamaño.

Ejemplo:

Hoy
- archivo1.pdf
- imagen.png

Ayer
- documento.docx
- proyecto.zip

La agrupación debe separar visualmente las categorías mediante encabezados.

---

## 8. SELECCIÓN DE ELEMENTOS

Implementar diferentes formas de selección.

- Clic izquierdo: seleccionar un elemento.
- Ctrl + clic: seleccionar elementos individuales.
- Shift + clic: seleccionar un rango.
- Ctrl + A: seleccionar todos.
- Clic y arrastrar: selección mediante rectángulo.
- Escape: cancelar selección cuando corresponda.

Los elementos seleccionados deben tener un fondo diferenciado y un borde o indicador visual.

Mostrar información contextual de selección.

Ejemplo:

3 elementos seleccionados.

---

## 9. MENÚ CONTEXTUAL

Al hacer clic derecho sobre un archivo, carpeta o espacio vacío, mostrar un menú contextual.

Debe ser moderno, compacto y visualmente coherente con Windows 11.

### Menú contextual de archivos

Opciones:
- Abrir.
- Abrir con.
- Copiar.
- Cortar.
- Compartir.
- Cambiar nombre.
- Eliminar.
- Propiedades.
- Mostrar más opciones.

Acciones adicionales según el tipo de archivo:
- Vista previa.
- Editar.
- Imprimir.
- Comprimir.
- Extraer.
- Reproducir.
- Establecer como fondo de pantalla.

### Menú contextual de carpetas

- Abrir.
- Abrir en nueva pestaña.
- Copiar.
- Cortar.
- Cambiar nombre.
- Eliminar.
- Anclar a Acceso rápido.
- Copiar como ruta.
- Propiedades.

### Menú contextual del espacio vacío

- Ver.
- Ordenar por.
- Agrupar por.
- Actualizar.
- Nuevo.
- Propiedades.

Los menús deben aparecer cerca del cursor sin salirse de los límites de la ventana.

---

## 10. OPERACIONES CON ARCHIVOS

Implementar operaciones reales sobre el sistema de archivos.

### Crear

- Crear carpetas.
- Crear archivos compatibles.
- Permitir nombrarlos.
- Validar nombres.
- Evitar nombres duplicados mediante advertencias.

### Copiar

Copiar uno o varios archivos o carpetas.

### Cortar y pegar

Mover archivos entre directorios.

### Arrastrar y soltar

Permitir arrastrar elementos:
- Entre carpetas.
- Entre pestañas.
- Hacia ubicaciones del panel lateral.
- Hacia unidades diferentes.

### Cambiar nombre

Permitir editar nombres sin alterar accidentalmente sus extensiones.

### Eliminar

Ofrecer:
- Eliminar a la papelera.
- Eliminación permanente cuando corresponda.

Solicitar confirmación para operaciones destructivas.

### Restaurar

Permitir recuperar elementos desde la papelera cuando exista integración con ella.

### Duplicar

Crear una copia de un archivo o carpeta.

---

## 11. PAPELERA DE RECICLAJE

Implementar una ubicación especial para elementos eliminados.

Mostrar:
- Nombre.
- Ubicación original.
- Fecha de eliminación.
- Tipo.
- Tamaño.

Acciones:
- Restaurar.
- Eliminar permanentemente.
- Vaciar papelera.
- Seleccionar varios elementos.

---

## 12. PANEL DE DETALLES

Permitir activar un panel lateral derecho.

Cuando se seleccione un elemento, mostrar:

- Nombre.
- Tipo.
- Tamaño.
- Ubicación.
- Fecha de creación.
- Fecha de modificación.
- Dimensiones para imágenes.
- Duración para vídeos.
- Autor cuando esté disponible.
- Metadatos adicionales según el formato.

Cuando no exista selección, mostrar información general del directorio actual.

---

## 13. PANEL DE VISTA PREVIA

Permitir visualizar el contenido de determinados archivos sin abrir aplicaciones externas.

Formatos recomendados:
- JPG.
- PNG.
- WEBP.
- GIF.
- PDF.
- TXT.
- MP4, si el reproductor lo permite.

El panel debe mostrar una vista previa a la derecha y mantener la lista de archivos visible.

---

## 14. SISTEMA DE BÚSQUEDA

Implementar búsqueda rápida y avanzada.

### Búsqueda básica

Buscar por nombre parcial o completo.

### Búsqueda avanzada

Permitir filtros por:
- Tipo.
- Extensión.
- Tamaño.
- Fecha de modificación.
- Fecha de creación.
- Ubicación.

Ejemplos:
- Buscar todos los PDF.
- Buscar imágenes JPG.
- Archivos modificados esta semana.
- Archivos superiores a 100 MB.
- Carpetas que contengan determinada palabra.

Mostrar resultados con su ubicación original.

Permitir abrir la ubicación del archivo encontrado.

---

## 15. PROPIEDADES DE ARCHIVOS Y CARPETAS

Al abrir Propiedades, mostrar una ventana con pestañas.

### General

- Nombre.
- Tipo.
- Ubicación.
- Tamaño.
- Tamaño en disco.
- Fecha de creación.
- Fecha de modificación.
- Fecha de último acceso.
- Atributos.

### Seguridad

Cuando el sistema lo permita:
- Usuarios.
- Permisos.
- Lectura.
- Escritura.
- Ejecución.
- Control de acceso.

### Detalles

Metadatos adicionales según el formato.

### Versiones anteriores

Cuando exista soporte del sistema operativo o del almacenamiento.

### Personalizar

Para carpetas:
- Icono.
- Tipo de contenido.
- Imagen de carpeta cuando sea compatible.

---

## 16. ATAJOS DE TECLADO

Implementar los atajos más importantes:

| Atajo | Acción |
|---|---|
| Ctrl + N | Nueva ventana |
| Ctrl + T | Nueva pestaña |
| Ctrl + W | Cerrar pestaña |
| Ctrl + Shift + N | Nueva carpeta |
| Ctrl + C | Copiar |
| Ctrl + X | Cortar |
| Ctrl + V | Pegar |
| Ctrl + Z | Deshacer |
| Ctrl + Y | Rehacer |
| Ctrl + A | Seleccionar todo |
| Ctrl + F | Buscar |
| Alt + Flecha izquierda | Atrás |
| Alt + Flecha derecha | Adelante |
| Alt + Flecha arriba | Directorio padre |
| F2 | Cambiar nombre |
| F5 | Actualizar |
| Delete | Eliminar |
| Shift + Delete | Eliminar permanentemente |
| Alt + Enter | Propiedades |
| Ctrl + L | Seleccionar barra de direcciones |
| Ctrl + Shift + E | Expandir árbol de navegación |
| Enter | Abrir elemento |
| Backspace | Volver a la ubicación anterior, según contexto |

---

## 17. DISEÑO VISUAL Y EXPERIENCIA UX/UI

El diseño debe seguir el lenguaje visual de Windows 11.

### Características visuales

- Diseño limpio.
- Bordes redondeados moderados.
- Esquinas suaves.
- Espaciado equilibrado.
- Iconografía consistente.
- Tipografía moderna.
- Jerarquía visual clara.
- Colores neutros.
- Transparencias sutiles cuando sean apropiadas.
- Sombras discretas.
- Animaciones cortas y naturales.

### Tema claro

- Fondo blanco o gris muy claro.
- Paneles secundarios ligeramente diferenciados.
- Texto oscuro.
- Iconos con colores originales.
- Selección azul suave.

### Tema oscuro

- Fondo gris carbón.
- Paneles oscuros.
- Texto claro.
- Bordes discretos.
- Selección con contraste suficiente.

### Interacciones

- Hover sobre elementos.
- Estados activos.
- Indicadores de selección.
- Animaciones de apertura.
- Transiciones entre vistas.
- Indicadores de carga.
- Mensajes de confirmación.
- Notificaciones de operaciones.

Evitar animaciones exageradas o elementos decorativos innecesarios.

---

## 18. DISEÑO RESPONSIVE Y REDIMENSIONAMIENTO

La aplicación debe adaptarse al tamaño de la ventana.

Cuando se reduzca el espacio:
- El panel lateral puede contraerse.
- La barra de comandos puede compactarse.
- Las columnas pueden ocultarse.
- Los elementos deben reorganizarse.
- Los menús deben adaptarse a los límites disponibles.

No debe perder funcionalidad por cambiar el tamaño de la ventana.

---

## 19. RENDIMIENTO Y ARQUITECTURA

El explorador debe trabajar con el sistema de archivos real.

Requisitos:
- Lectura real de directorios.
- Escritura real de archivos.
- Manejo de permisos.
- Detección de errores.
- Manejo de archivos grandes.
- Carga progresiva.
- Miniaturas bajo demanda.
- Caché de metadatos.
- Evitar bloquear la interfaz.
- Operaciones asíncronas.
- Manejo de rutas largas.
- Compatibilidad con diferentes unidades.

Para directorios con miles de elementos, implementar virtualización o paginación cuando sea necesario.

Las operaciones deben informar su progreso.

Ejemplo:

Copiando archivos...
45 de 120 elementos.

No simular operaciones que no estén realmente implementadas.

---

## 20. SEGURIDAD Y ESTABILIDAD

- Respetar permisos del sistema operativo.
- Evitar acceder a ubicaciones restringidas sin autorización.
- Validar rutas.
- Prevenir operaciones fuera de los directorios permitidos cuando exista un entorno aislado.
- Evitar sobrescrituras accidentales.
- Gestionar conflictos de nombres.
- No ejecutar archivos automáticamente al seleccionarlos.
- Solicitar confirmación en operaciones irreversibles.
- Informar claramente los errores.

---

## 21. DETALLES QUE HACEN QUE PAREZCA UN EXPLORADOR REAL

Incorporar comportamientos pequeños que mejoran significativamente la experiencia:

1. Mostrar la cantidad de elementos de una carpeta en la barra inferior.
2. Mostrar la cantidad de elementos seleccionados.
3. Mostrar el tamaño total de la selección cuando sea posible.
4. Recordar la última ubicación abierta.
5. Mantener el historial de navegación.
6. Recordar las pestañas abiertas.
7. Mantener la posición de desplazamiento al regresar a una carpeta.
8. Permitir arrastrar archivos sobre carpetas para moverlos.
9. Mostrar tooltips sobre elementos.
10. Diferenciar visualmente archivos y carpetas.
11. Mostrar iconos y miniaturas adecuados.
12. Indicar cuándo una carpeta está vacía.
13. Mostrar mensajes de error comprensibles.
14. Mostrar el estado de operaciones en curso.
15. Permitir cancelar operaciones compatibles.
16. Mantener la selección cuando se actualice el contenido, siempre que sea posible.
17. Permitir copiar la ruta completa de un archivo.
18. Mostrar rutas de acceso mediante breadcrumbs.
19. Permitir abrir varias ventanas independientes.
20. Recordar preferencias de visualización.

---

## 22. RESULTADO ESPERADO

El resultado debe ser una aplicación de escritorio que reproduzca la experiencia del Explorador de archivos de Windows 11, tanto visual como funcionalmente.

Debe priorizar:

1. Fidelidad de navegación.
2. Experiencia de usuario.
3. Operaciones reales.
4. Organización de archivos.
5. Rendimiento.
6. Accesibilidad.
7. Consistencia visual.
8. Estabilidad.

La aplicación debe sentirse como un componente nativo del sistema operativo y no como una página web convencional.

IMPORTANTE: Diferenciar claramente las funcionalidades que pueden implementarse de forma nativa de aquellas que requieren permisos, APIs o integración específica con Windows y linux. No presentar como funcionalidad implementada algo que únicamente sea una representación visual.
