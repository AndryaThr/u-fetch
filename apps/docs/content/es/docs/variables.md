---
summary: Escriba un valor una vez y reutilícelo en todas partes. Un entorno cambia los valores según el servidor, y un secreto se queda en el llavero, fuera de los archivos.
next: authentication.md, scripts.md, git.md
---

# Variables y secretos

Escriba `{{nombre}}` en cualquier parte de una solicitud: dirección, parámetros, cabeceras, cuerpo, autenticación. Pase el puntero por encima para ver su valor y su procedencia.

## Orden

Cuando un nombre existe en varios lugares, gana el último de esta lista, como en Postman:

1. **Globales**: comunes a todas sus colecciones, en este ordenador.
2. **Colección**, y luego sus carpetas: gana la carpeta más cercana.
3. **Entorno**: el elegido en la ventana.
4. **Datos**: la línea actual del archivo dado a una ejecución.
5. **Local**: puesta por un script solo para esta solicitud.

En la línea de comandos, `--env-var nombre=valor` y `UFETCH_VAR_nombre` ganan sobre todo lo demás.

## Valor inicial y valor actual

El **valor inicial** se escribe en la colección y se comparte con Git. El **valor actual** se queda en `.ufetch/`, que Git ignora: cámbielo libremente, nadie más lo ve.

## Secretos

Marque una variable como **secreta** y su valor sale del archivo: va al llavero de su sistema (Administrador de credenciales de Windows, o Secret Service en Linux). A un compañero que abra la colección se le pide el suyo.

Para compartir un secreto en un equipo, añada la clave pública de cada persona en **Secretos de equipo**. El valor se guarda entonces cifrado con `age` en `environments/<nombre>.secrets.age`, un archivo que se puede confirmar en Git.

En una tarea de CI, pase el valor en una variable: `UFETCH_VAR_apiKey`. Vea [`ufetch secrets`](cli/secrets.md) y [`ufetch scan`](cli/scan.md), que encuentra los secretos antes de que lleguen a Git.

## Entorno protegido

Un entorno protegido, como el de producción, pide una confirmación antes de cada envío. Los agentes conectados al [servidor MCP](cli/mcp.md) no pueden usarlo, salvo si lo autoriza.

## Valores generados

Los nombres que empiezan por `$` dan un valor nuevo cada vez: `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`, `{{$randomEmail}}`, `{{$randomFullName}}`… Se admiten todas las variables dinámicas de Postman, sin acceso a la red.
