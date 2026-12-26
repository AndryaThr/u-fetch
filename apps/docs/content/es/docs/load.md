---
summary: Envíe sus peticiones con muchos usuarios virtuales y lea caudal, fallos y latencias. Pruebe solo servidores que le pertenezcan.
badge: desktop
next: cli/load.md, automations.md
---

# Pruebas de carga

Una prueba de carga envía sus solicitudes con varios usuarios virtuales y mide lo que soporta el servidor: tasa, fallos y latencias.

Pruebe solo un servidor que esté a su cargo. Una prueba puede ralentizarlo o detenerlo.

## Ejecutar una prueba

1. Abra una colección y luego la herramienta **Prueba de carga**.
2. En **Qué enviar**, elija una solicitud, una carpeta, una automatización o toda la colección.
3. Elija el ritmo:
   - **Usuarios virtuales en bucle**: cada uno repite el escenario y espera sus respuestas. Sirve para saber cuántas personas acepta el servidor a la vez.
   - **Tasa fija**: las solicitudes salen al ritmo pedido, aunque el servidor se ralentice. Sirve para comprobar un objetivo de solicitudes por segundo.
4. Elija una duración, un número de pasadas o etapas, y luego **Iniciar**.

Las curvas avanzan durante la prueba. Una prueba en curso no modifica ni el historial ni las variables de la colección.

## Qué se envía

Las solicitudes salen igual que desde su pestaña: entorno activo, autenticación, scripts y pruebas incluidos. Cada usuario virtual conserva sus propias variables y sus propias conexiones.

Una solicitud sin script ni valor generado se prepara solo una vez por segundo. Los scripts hacen más pesado cada envío: para medir la tasa máxima de un servidor, prefiera una solicitud sin script.

Con una solicitud WebSocket, cada usuario virtual abre una conexión, envía un mensaje y mide el tiempo hasta su acuse. Con una solicitud SSE, abre la conexión y cuenta los mensajes recibidos.

## Leer el resultado

- **p50**, **p90**, **p99**: la mitad, el 90 % y el 99 % de las respuestas llegaron en ese tiempo.
- **Tasa de fallos**: respuestas con una prueba fallida, o con un estado 400 o superior si no hay pruebas, y solicitudes sin respuesta.
- **Inicios descartados**: con una tasa fija, todos los usuarios virtuales estaban ocupados. Aumente su número.

Los límites convierten estas medidas en éxito o fallo. Sin límites, cualquier fallo hace fallar la prueba.

## Comparar dos versiones

Escriba el nombre de la versión en **Versión medida** antes de cada prueba. Abra después el informe reciente y elija el antiguo en **Comparar con**. Una diferencia de más del 10 % en el mal sentido se indica como una regresión.

Compare pruebas hechas en el mismo equipo, con los mismos ajustes.

## Compartir y automatizar

**Guardar la prueba** escribe un archivo en la carpeta `loads` de la colección, que se comparte con ella:

```yaml
format: 1
id: PEAK
name: Hora punta
scenario: collection/users
vus: 1
stages:
  - durationSecs: 30
    target: 50
  - durationSecs: 60
    target: 50
thresholds:
  maxErrorRate: 0.01
  maxP99Ms: 300
```

Ejecute este archivo en un job de CI con [`ufetch load`](cli/load.md). Un informe se exporta en HTML o JSON, y una prueba de solicitudes HTTP como script de k6.
