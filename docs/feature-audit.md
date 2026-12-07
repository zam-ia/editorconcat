# Auditoría funcional P0–P1 de Concat Studio

**Fecha:** 14 de noviembre de 2026
**Base examinada:** EditorConcat sobre Concat 0.2.8  
**Especificación:** `CONCAT_STUDIO_Especificacion_Maestra_UX_Funcional_v1.md`

Esta auditoría distingue presencia visual de funcionamiento real. Un módulo solo figura como
`Probado` cuando existe evidencia automatizada del procesamiento; una pantalla o un manifiesto
sin recorrido hasta preview/export queda como `Visual` o `Parcial`.

## Estados

- **Ausente:** no se encontró implementación utilizable.
- **Visual:** existe interfaz, pero no se demostró procesamiento.
- **Parcial:** funciona un subconjunto o falta una parte del contrato.
- **Funcional:** UI, modelo y motor están conectados.
- **Probado:** además tiene prueba automatizada relevante.

`Probado` en la matriz funcional exige que la columna de evidencia identifique
automatización pertinente. La ejecución actual se informa separadamente como
`PASS P0.1`; la presencia de código, UI o un test con cero casos ejecutados no
cuenta como verificación.

## Matriz contractual automatizada P0.1

Runner reproducible: `scripts/ci/qa-contract.ps1`. Limita el build a un trabajo
para que el gran test binario de Slint/Skia no se enlace dos veces en paralelo.

| Contrato | Procesamiento real | Undo/redo | Persistencia | Preview/export | 0.2.x | Evidencia automatizada | Resultado 13-11-2026 |
|---|---|---|---|---|---|---|---|
| Reset atómico de relleno | Sí: aplica un `ClipPatch.shape` real | Sí: un undo restaura el estilo completo; redo repone el reset | Sí: round-trip posterior | Cubierto por la regresión de forma degradada | El campo `shape` persistente ya existía; el patch es opcional | `studio::tests::shape_fill_reset_is_one_atomic_undo_step` | **PASS P0.1** |
| Historial de proyecto | N/A | Sí | N/A | N/A | Sí | `concat_project::tests::undo_and_redo_walk_the_history` | **PASS P0.1** |
| Documento | N/A | N/A | Sí | N/A | Sí | `concat_project::tests::the_document_round_trips` | **PASS P0.1** |
| Documento plano heredado | N/A | N/A | Sí | N/A | Sí | `concat_project::tests::a_legacy_flat_document_loads_as_one_timeline` | **PASS P0.1** |
| Sesión guardada/reabierta | N/A | N/A | Sí | N/A | Sí | `concat_host::session::tests::a_fresh_project_opens_empty_and_round_trips_a_save` | **PASS P0.1** |
| Paridad de fondo | Sí: render y decode del archivo exportado | N/A | Fondo en documento | Sí: monitor y export | Sí | `concat_host/tests/export.rs::a_background_fills_the_bars_in_the_export_and_the_monitor` | **PASS P0.1** |
| Regresión audiovisual | Sí: 35 estados exportados y leídos | Incluye estado deshecho | Sí, a través del documento editado | Sí, H.264 leído después del encode | Incluye timeline alterna y FPS racional | `concat_host/tests/export.rs::every_edit_still_exports` | **PASS P0.1** |

La corrida P0.1 terminó con **7/7 contratos PASS**. El runner P1 añade dos
contratos que además rechazan explícitamente una coincidencia de cero tests:
normalización atómica y medición del archivo de mezcla renderizado.
`every_edit_still_exports`
verificó 35 estados: split, trims, movimientos, velocidades, undo, freeze,
transiciones, efectos y keys, crop/blend/fades, títulos, forma degradada, audio
separado/reunido, mute/visible, 60/1, 30000/1001, 24/1 y segunda timeline.

La corrida P1 del 13-11-2026 ejecutó **8/8 contratos PASS** con `-SkipUi`:
los seis contratos headless/proyecto y los dos de exportación audiovisual. El
reset visual de relleno no se volvió a enlazar localmente porque el test monolítico
Slint/Skia excedió 30 minutos en el linker MSVC; su evidencia P0.1 permanece PASS
y `cargo check -p concat` sí verificó toda la UI modificada en esta rama.

## Mapa de responsabilidades real

| Área | Implementación actual |
|---|---|
| Proyecto y migraciones | `concat-project`: modelo serializable, migraciones y comandos transaccionales |
| Historial | `concat-project::Editor` y `concat-host::Session`: aplicar, undo y redo |
| Medios | `concat-media`: probe, demux, decode/encode, audio y frames |
| Índice/caché | `concat-host`: proyectos, proxies, thumbnails, waveform, relink y consolidación |
| Timeline y UX | `concat` + Slint: biblioteca, visor, inspector, timeline y diálogos |
| Efectos | `concat-effects`: manifiestos, parámetros, WGSL, FFmpeg y LUT `.cube` |
| Composición | `concat-render`: plan común, compositor WGPU y fallback de referencia |
| Preview | `concat-host::preview` y `playback`: mismo plan semántico del exportador |
| Exportación | `concat-export` + `concat-host::export`: flatten, render y encode |
| Texto y formas | `concat-text` + `concat-host::titles`: raster común para visor/export |
| Voz/visión local | `concat-speech` y `concat-vision`, activados por capacidades/modelos |
| Automatización | `concat-api`, `concat-server` y `concat-mcp` |

El producto es una aplicación nativa en Rust con UI Slint, FFmpeg/libav para medios y WGPU para
composición. No es Electron ni una interfaz web. Introducir WebCodecs o Web Audio no aportaría al
stack actual sin una justificación adicional.

## Matriz funcional

| Herramienta | Estado | Motor | Persistencia | Preview | Export | Prueba/evidencia | Bloqueante principal |
|---|---|---|---|---|---|---|---|
| Crear proyecto y formato | Probado | Modelo racional de FPS y ajustes de video | Sí | Sí | Sí | `concat-project`, `dialogs/project.slint`, pruebas de export | Aspecto de píxel y presets de espacio de trabajo aún no son una UX completa |
| Guardado atómico | Probado | Temporal, flush y rename | Sí | N/A | N/A | `concat-host/src/projects.rs` y pruebas de recuperación | Falta historial visible de versiones para el usuario |
| Autosave y recuperación | Probado | Timer + snapshots con protección de orden | Sí | N/A | N/A | `concat/src/lib.rs`, pruebas de autosave retrasado | Intervalo/configuración y UX de recuperación pueden ampliarse |
| Importación y probe | Probado | FFmpeg/libav y metadata de streams | Sí | Sí | Sí | `concat-media`, pruebas de import/export | La UI no expone cada tag técnico solicitado por la especificación |
| Miniaturas y ondas | Funcional | Trabajos de fondo y caché | Caché | Sí | N/A | `concat-host`, `media-pane.slint` | Falta diagnóstico de colas y uso de caché |
| Preview de biblioteca y marcado “Añadido” | Funcional | Decode separado del timeline | Estado UI | Sí | N/A | `media-pane.slint`, `studio.rs` | Pendiente prueba UI automatizada estable en Windows |
| Duplicados de medios | Funcional | Ruta/identidad de media | Sí | N/A | N/A | `AddMedia` y modelo de media | No existe deduplicación por hash de contenido completa |
| Proxies | Probado | Reencode automático 1/4, cacheado; originales en export | Caché | Sí | Original | `concat-host/src/proxy.rs` y sus pruebas | Calidad 1/2–1/4 no es seleccionable por clip/proyecto |
| Medios faltantes y relink | Probado | Detección + búsqueda recursiva + comando de relink | Sí | Placeholder/diálogo | Tras relink | `panes/relink.rs`, `missing_media` tests | Falta empaquetado portable con informe completo al usuario |
| Pistas y orden Z | Probado | Tracks ordenados, visible/mute/lock | Sí | Sí | Sí | comandos de pista y `concat-host/tests/export.rs` | Solo/buses de audio no alcanzan el contrato profesional |
| Mover, trim y split | Probado | Comandos transaccionales con límites | Sí | Sí | Sí | `concat-project` y export end-to-end | Timing persistido aún usa muchos `f64` segundos |
| Lift y ripple | Probado | `RemoveClips` y trims con `ripple` | Sí | Sí | Sí | pruebas de comandos/export | Falta UX explícita para todos los alcances de ripple en grupos |
| Insertar y sobrescribir | Funcional | Colocación con modo ripple/overlap | Sí | Sí | Sí | `placement.rs`, operaciones de drop | Slip, slide y rolling profesionales no están completos |
| Snapping | Funcional | Clips, playhead y guías de visor/timeline | Preferencia | Sí | N/A | `timeline`, `preview-pane.slint` | Faltan marcadores/keyframes como objetivos universales de snap |
| Audio/video enlazado | Probado | Detach/reattach y edición agrupada | Sí | Sí | Sí | export end-to-end | Falta UI avanzada de grupos arbitrarios y sync-lock por pista |
| Freeze y reverse | Probado | Still derivado y copia invertida cancelable | Sí | Sí | Sí | pruebas de export y `reverse.rs` | Reverse de audio requiere comunicar limitaciones con mayor claridad |
| Transform, crop, flip y blend | Probado | Grafo/compositor WGPU | Sí | Sí | Sí | pruebas de export y compositor | Punto de ancla editable y motion blur aún parciales/ausentes |
| Velocidad constante y rampa | Probado | Speed map con resolución para video/audio | Sí | Sí | Sí | `speed.rs`, `resolve.rs`, export end-to-end | Flujo óptico no está implementado; timing sigue basado en segundos flotantes |
| Máscaras | Probado | Lineal, espejo, círculo, rectángulo, corazón y estrella | Sí | Sí | Sí | `ClipMask`, compositor y tests | Polígono, trazado libre y booleanos suma/resta/intersección ausentes |
| Estabilización | Probado | Análisis + transform/crop compartido | Sí | Sí | Sí | `concat-host/tests/stabilize.rs` | Falta un panel de diagnóstico del análisis y confianza |
| Texto, caja, trazo, sombra y resplandor | Probado | `concat-text`, raster no destructivo | Sí | Sí | Sí | 29 pruebas de texto + `cargo check -p concat`; controles conectados a visor/export | Sombra expone color, intensidad, difusión y distancia; resplandor color, intensidad y difusión. Spread y X/Y separados siguen pendientes |
| Catálogo tipográfico profesional | Probado | `fontdb`/`ttf-parser`: familias, caras reales, metadata y cobertura | Preferencias separadas | Sí | Sí | tests de catálogo, español, favoritos y recientes; `docs/typography-system.md` | Ejes variables editables quedan pendientes; familias sin clase OS/2 quedan como Display |
| Animaciones entrada/salida/bucle | Funcional | Presets convertidos a keys/curvas | Sí | Sí | Sí | `motion.rs`, compositor y tests existentes | Catálogo no cubre aún toda la especificación; falta prueba por cada preset |
| Keyframes y curvas de easing | Probado | Propiedades absolutas, hold/linear/ease/bezier | Sí | Sí | Sí | `KeyProperty`, keyframe pane y tests | No todas las propiedades nuevas son animables; falta multi-selección general |
| Subtítulos locales | Parcial | Speech local; selector 1/2/3 líneas o borrador palabra por palabra; clips `subtitle` explícitos | Sí; generación y estilo usan batch | Sí | Sí/SRT | layout puro P4.3 6/6; `concat-project` integrado 164/164 | El modo por palabra usa tiempos aproximados del segmento Whisper; falta alineación real, GUI Windows y export H.264 del candidato |
| Transiciones | Probado | Resolución A/B con handles y compositor | Sí | Sí | Sí | export end-to-end para catálogo base | Alineación inicio/centro/final y crossfade de audio configurable incompletos |
| Efectos y filtros | Probado | WGSL/FFmpeg parametrizado con bypass/keys | Sí | Sí | Sí | catálogo, render tests y export end-to-end | No todos tienen benchmark o fallback equivalente documentado |
| Ajustes básicos de color | Probado | Shader `concat.adjust` | Sí | Sí | Sí | WGSL, manifests, pruebas del catálogo/render | Falta calibración cuantitativa completa por control y material real |
| Lift/Gamma/Gain | Probado | Ruedas cromáticas + luminancia separada | Sí | Sí | Sí | `grading.slint`, `grading.rs`, shader/tests | Falta RGB parade para comparación |
| Curvas Luma/R/G/B | Probado | Editor de puntos y curva real | Sí | Sí | Sí | `grading.slint`, manifest y tests | Histograma bajo curva no implementado |
| HSL selectivo | Parcial | Funciones/bandas HSL en efectos y presets | Sí | Sí | Sí | WGSL de catálogo | No existe aún el editor universal de ocho bandas con eyedropper |
| Cuentagotas de texto y formas | Funcional, no instalado | Promedio 3×3 del frame compuesto; conserva alpha | Mediante comando diferido, un undo | Sí | El color alimenta el mismo modelo exportado | Slint generado; pruebas unitarias escritas | Check monolítico y aceptación visual pendientes por límite de RAM; no cubre aún colores internos de paquetes |
| LUT `.cube` | Probado | Parser, LUT GPU y cadena FFmpeg | Sí | Sí | Sí | `cube.rs`, `looks.rs`, render tests | Falta advertencia automática Log→Rec.709 y relink UX del LUT |
| Scopes | Probado | Frame procesado display-referred; histograma RGB/Y', waveform Y', RGB parade y vectorscope | Estado UI | Sí | N/A | `concat-host::scopes` 5/5 + `cargo check -p concat`; `docs/color-scopes.md` | HLG/PQ se etiqueta como vista SDR tone-mapped; no es medición HDR en nits |
| Volumen en dB y fades | Probado | Gain lineal persistido, UI logarítmica; fades reales | Sí | Sí | Sí | inspector, mix y export tests | Curvas de fade seleccionables no están completas |
| Denoise/mejora de voz | Parcial | Cadena DSP/FFmpeg y módulos locales | Sí | Sí | Sí | paquetes y host jobs | Falta suite cuantitativa 0/50/100, latencia y artefactos por modo |
| Normalización LUFS | Probado | EBU R128 sobre mezcla renderizada; ganancia constante limitada por dBTP | Sí, usando volumen/keys existentes | Sí | Sí | `rendered_mix_normalization_matches_the_export_signal`; `audio_normalization_is_one_atomic_undo_step_and_persists` | Medición offline, no medidor en vivo; aún no hay buses |
| Mezclador, buses y ducking | Parcial | Mezcla por clips/pistas; helpers de música/voz | Sí | Sí | Sí | playback/export/sounds | No hay mezclador completo A1–An con buses, solo, plugins y automatización |
| Export H.264/AAC | Probado | Render/encode cancelable y lectura de resultado | N/A | Mismo plan | Sí | `concat-host/tests/export.rs` | Cola/pausa/stems y matriz completa de codecs dependen de capacidades |
| Export 4K/FPS/configuración | Funcional | Resolución y tasa configurables | Preset/proyecto | N/A | Sí | diálogo y exporter | Rendimiento/codec depende de hardware; falta benchmark visible por equipo |
| IA local opcional | Parcial | Speech, cutout, enhance y modelos descargables | Sí/caché | Sí | Sí | crates speech/vision y jobs | Cada modelo necesita capability gate, licencia, memoria y QA propio |
| Diagnóstico de RAM/VRAM/jobs | Parcial | Logs y estados internos | Logs | Parcial | Parcial | jobs/crash/logging | Falta panel único visible con métricas y recuperación |

## Hallazgos P0/P1

1. **P0 — reloj del proyecto:** el modelo conserva FPS racional, pero clips, keys y source ranges
   todavía usan numerosos `f64` en segundos. Migrar a ticks/PTS requiere versionado de schema y no
   debe hacerse como parche aislado.
2. **P0 — evidencia por función:** existe una base de pruebas excepcionalmente amplia, pero no una
   matriz que impida declarar una función terminada sin save/reopen/undo/export. Este documento se
   convierte en la fuente inicial y debe actualizarse por slice.
3. **P1.2 — scopes de color:** cerrado para señal de monitor display-referred; queda como evolución futura la medición HDR absoluta.
4. **P1 — audio profesional:** la medición LUFS/true-peak offline y la normalización verificable
   quedan cerradas en este slice. Siguen pendientes buses, solo y routing profesional.
5. **P1 — proxy UX:** el proxy automático funciona y exporta con originales, pero no ofrece la
   elección Completa/1/2/1/4 exigida.
6. **P1 — operaciones avanzadas de timeline:** slip/slide/rolling y sync-lock necesitan diseño y
   comandos propios antes de exponerse.
7. **P1 — controles de forma:** el degradado era funcional, pero el grupo no tenía reset atómico;
   eso incumplía el contrato universal de controles.

## Slice vertical 1 — degradado de formas verificable

Esta entrega cierra el hallazgo 7 sin crear una función decorativa:

- `ShapeStyle` conserva sólido o degradado lineal/radial de 2–4 stops con alpha.
- El inspector ofrece modo, colores, posiciones, ángulo/centro/radio, contorno y tamaño.
- El encabezado **Relleno** ahora tiene reset atómico a sólido blanco, sin contorno y tamaño base;
  todo el gesto es un solo elemento de undo.
- La prueba de proyecto confirma undo/redo y round-trip del documento.
- La prueba del host muestrea píxeles distintos del degradado en el frame usado por el visor.
- La prueba end-to-end exporta H.264 y lee el archivo resultante para demostrar que el lado
  izquierdo sigue rojo y el derecho azul después del encoder.

### Criterios de aceptación del slice

| Criterio | Evidencia |
|---|---|
| Cambio perceptible | Muestreo rojo→azul en `concat-host::titles` |
| Undo/redo | `studio::tests::shape_fill_reset_is_one_atomic_undo_step` |
| Save/reopen | Round-trip explícito dentro de `shape_fill_reset_is_one_atomic_undo_step` y `the_document_round_trips` |
| Preview/export match | Raster del host + export H.264 leído de vuelta |
| Compatibilidad | `gradient: None` mantiene proyectos anteriores como sólidos |
| Reset | `ResetButton` del grupo Relleno → `ClipPatch.shape`; un `Command::Batch`, un undo |

## Siguientes slices recomendados

1. **QA contractual automatizado:** tabla ejecutable que enlace funciones con pruebas reales.
2. **Proxy quality:** selector Completa/1/2/1/4, persistencia y prueba export-original.
3. **Audio mixer:** buses, solo, routing y automatización de pista sobre la medición ya cerrada.
4. **Scopes P1:** histograma y waveform Luma primero; RGB Parade y vectorscope después.
5. **Timeline profesional:** implementar rolling edit como comando transaccional antes de UI.
6. **Timing P0:** diseñar migración gradual a ticks racionales sin romper documentos 0.2.x.

Cada slice debe actualizar esta matriz y aportar las cuatro pruebas mínimas: cambio medible,
undo/redo, save/reopen y coincidencia de exportación.

## Slice P1 — medición y normalización profesional

- Analiza clips o mezcla final después de volumen, automatización, fades, filtros y suma.
- Expone LUFS integrados, momentáneos y de corto plazo, LRA, sample peak dBFS, true-peak dBTP
  y clipping sin confundir máximo de muestra con pico reconstruido.
- Ofrece objetivo editable (preset inicial −16 LUFS / −1 dBTP) y modos **LUFS + límite dBTP**
  y **Solo atenuar**.
- Ejecuta mezcla y análisis fuera del hilo Slint, con progreso, cancelación e invalidación al
  cambiar el sonido, revisión o selección.
- Aplica una sola operación transaccional a escalares y curvas de volumen, permite undo/redo,
  conserva el esquema 0.2.x y vuelve a medir el archivo resultante.

| Contrato P1 | Procesamiento | Undo/redo | Persistencia | Exportación real | Evidencia |
|---|---|---|---|---|---|
| Medidor de referencia | Mezcla multipista con gain, fades y filtro | N/A | N/A | AAC generado y decodificado de vuelta | `rendered_mix_normalization_matches_the_export_signal` |
| Normalización atómica | Gain aplicado a constante y ride | Un undo/redo para todo | Round-trip sin campo nuevo | Reanálisis automático posterior | `audio_normalization_is_one_atomic_undo_step_and_persists` |
| Señales patrón | Silencio, seno mono/estéreo, 44.1/48 kHz e inter-sample peak | N/A | N/A | Decodificación FFmpeg real | tests de `concat_media::audio_meter` |
| Cancelación | Mezcla y análisis cooperativos | No crea edición | N/A | Trabajo abortable | `a_cancelled_analysis_mix_stops_before_creating_output`; `cancellation_is_observed_before_decode` |

La arquitectura, tolerancias, valores de referencia y limitaciones están documentados en
`docs/audio-metering.md`.

## Slice P1.3 — tipografía, títulos y subtítulos

| Contrato P1.3 | Estado | Evidencia |
|---|---|---|
| Familias/variantes reales | Probado | Catálogo `fontdb` agrupado sin variantes duplicadas |
| Español `¿¡ÁÉÍÓÚÜÑ` | Probado | Render con fuente embebida y bloque no vacío |
| Favoritos separados | Probado | Persistencia JSON independiente de efectos |
| Fuentes recientes | Probado | Unicidad case-insensitive y límite de 12 |
| Importación y missing font | Funcional | Catálogo cacheado + registro del archivo existente; indicador missing conservado |
| Galería de títulos | Funcional | 4 looks originales Wedding/Documentary/Commercial/Social, todos editables |
| Sombra y resplandor de preset | Probado por parser/render existente | El schema de preset acepta color, intensidad, difusión y distancia/halo |
| Identidad de subtítulos | Probado | Título y subtítulo simultáneos; SRT solo toma el cue explícito |
| Estilo de pista | Probado | Batch de dos cues; un undo restaura ambos y redo los repone |
| Compatibilidad 0.2.x | Conservada | Rol guardado en `Clip.extra`; export usa heurística heredada si no existe rol |

Quedan deliberadamente fuera de la condición `Probado`: contenedor de título
multi-elemento, ejes variables arbitrarios, VTT, karaoke por palabra y gestión
de color scene-referred. No se añadieron controles visuales falsos para ellos.

## Slice P1.4 — color, timeline tipada y clips compuestos

| Contrato P1.4 | Estado | Evidencia |
|---|---|---|
| Fuente Rec.709/S-Log3 persistente | Probado | `source_colour_interpretation_is_undoable_and_persists` |
| Conversión técnica antes del look | Funcional | `flatten` antepone `concat.slog3-to-rec709`; fixtures del shader |
| Proyectos 0.2.x sin cambio visual | Probado | defaults `Auto`/`Legacy` y suite histórica `concat-project` |
| V1, overlays y audio con roles | Probado | `new_timelines_expose_audio_spine_and_overlay_roles_without_a_track_limit` |
| Migración de proyectos antiguos a A1/V1 | Probado | `an_unambiguous_legacy_stack_reopens_as_a1_v1_and_visual_overlays` |
| Audio superpuesto en A2–A6 | Probado | `overlapping_sounds_open_a2_through_a6_and_visual_tracks_refuse_audio` |
| Sync-lock de overlays | Funcional | ripple de V1 expande el conjunto de pistas sincronizadas |
| Compuesto crear/reabrir/editar/descomponer | Probado | `compound_clip_round_trips_edits_and_decomposes_atomically` |
| Expansión en preview/export | Funcional | plan de exportación aplana timeline interna y evita doble mezcla |
| Comparación dedicada de planos | Parcial | scopes existentes; falta visor dividido específico |
| Estrés 1.000 clips medido | Pendiente | no se declara sin métricas reproducibles |

Detalles y límites: `docs/cinematic-color-pipeline.md`,
`docs/professional-timeline.md`, `docs/compound-clips.md` y
`docs/p1-4-validation.md`.

## Slice P1.4.1 — recuperación de exportación y timeline de producción

| Contrato P1.4.1 | Estado | Evidencia |
|---|---|---|
| H.264 acelerado en Windows | Probado | `windows_h264_hardware_mode_leads_with_qsv_and_keeps_x264_fallback`; prueba local de apertura QSV/MF a 1440×2560 |
| Fallback compatible por CPU | Probado | La lista termina en `libx264`; modo no acelerado continúa encabezado por `libx264` |
| Codificador real diagnosticable | Funcional | Log de exportación registra encoder, codec, hardware, tamaño, FPS, preset y CRF |
| Audio superpuesto sin límite artificial | Probado | Seis clips simultáneos crean A1–A6; la pista visual rechaza audio |
| Compilación de la aplicación Windows | Probado | `cargo check -p concat` con FFmpeg/ORT/Sherpa empaquetados |
| Benchmark audiovisual completo de G&A | Pendiente | Requiere exportación controlada del proyecto real y comparación VMAF/SSIM antes de afirmar equivalencia |

Resultados, límites y reproducción: `docs/p1-4-1-production-hardening.md`.

## Slice P1.4.2 — rendimiento real y calidad

| Contrato P1.4.2 | Estado | Evidencia |
|---|---|---|
| Exportación G&A completa | Probado | 1.988 frames; QSV 189.884 s; CPU 252.832 s |
| Compositor hardware | Probado | Intel UHD/DX12 en log y smoke instalado |
| Diagnóstico por etapa | Probado | perfiles prepare/compose/encode/audio/mux/total |
| Progreso útil y monotónico | Compila | frames, fps, transcurrido, ETA móvil y etapa |
| Calidad visual | Probado | VMAF 98.602; blackdetect sin hallazgos |
| Audio/sincronía | Probado | métricas EBU iguales; delta final menor a un frame |
| Instalación P1.4.2 | Pendiente | build release cancelado para liberar la laptop; P1.4.1 optimizado permanece |

Detalles: `docs/p1-4-2-end-to-end-performance.md`,
`docs/p1-4-2-quality-validation.md` y `docs/p1-4-2-acceptance.md`.
