# P4.1 — Movimiento vertical de clips

El movimiento predominantemente vertical conserva el tiempo de inicio y busca
la pista exacta bajo el puntero. No desplaza el clip a un hueco distante ni
fuerza el scroll de vuelta al final de la timeline.

Cuando el destino está vacío, cambia solo de pista. Si existe exactamente un
clip incompatible en el mismo intervalo, intercambia las pistas de ambos sin
alterar sus tiempos. Con colisiones múltiples, pistas bloqueadas o un destino
inválido, la operación se rechaza sin modificar el proyecto.

Las pruebas de `concat-project` cubren colocación exacta, intercambio y rechazo;
la corrida integrada terminó con 164/164 pruebas aprobadas. La UX de elegir
explícitamente “sobrescribir / ripple / nueva pista” para colisiones complejas
queda pendiente y no se expuso como control falso.
