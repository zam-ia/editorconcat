# P4.1 — Routing de canales de audio

El inspector dispone de cinco modos persistentes por clip:

1. Original.
2. Izquierdo en ambos canales.
3. Derecho en ambos canales.
4. Intercambiar L/R.
5. Dual mono, sumando L y R a −6 dB por canal para evitar el aumento automático
   de 6 dB.

El routing se antepone a la cadena de filtros interna compartida por reproducción,
caché y exportación. El archivo fuente nunca se modifica. El campo tiene valor
por defecto `Original`, por lo que los proyectos 0.2.x conservan su sonido.

Las pruebas cubren persistencia, undo/redo y orden de la cadena. Falta una prueba
de exportación con señal L/R conocida y lectura de muestras del archivo final;
no se declara todavía aceptación audiovisual completa.
