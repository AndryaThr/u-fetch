# `ufetch serve`

Usa u-fetch en su navegador: el comando sirve la interfaz web en este ordenador y trabaja para ella. Las peticiones, git por SSH, gRPC, MQTT, los certificados de cliente, los proxies, los scripts y el llavero del sistema funcionan como en la aplicación de escritorio.

```bash
ufetch serve
ufetch serve --port 8080
```

Abra el enlace que aparece en el terminal. Contiene un token, nuevo en cada inicio.

## Seguridad

- El agente solo escucha en `127.0.0.1`: ningún otro ordenador puede alcanzarlo.
- Una página de otra dirección se rechaza, aunque conozca el token.
- Quien tiene el enlace puede actuar en su lugar, con sus archivos y sus secretos. No lo comparta.

## Versión web alojada en otro lugar

Si su equipo aloja la versión web, autorice su dirección:

```bash
ufetch serve --allow-origin https://fetch.example.com
```

## Relé de equipo

Por sí solo, un navegador solo alcanza las API que lo autorizan (CORS). Cuando no todos pueden iniciar un agente, un servidor puede transmitir las peticiones de todo el equipo:

```bash
ufetch serve --relay --port 7717 --allowed-hosts "api.example.com,*.interno.example.com" --tokens equipo.txt
```

`equipo.txt` contiene un miembro por línea, un nombre y un token de al menos 20 caracteres:

```text
# openssl rand -hex 24
ada 3f9c1d0b7a5e4c2f8d6b1a0e9c7f5d3b
```

Cada miembro abre una vez `https://rele.example.com/#relay=<su token>`; el navegador lo recuerda.

- El relé solo transmite peticiones HTTP, incluido git por HTTPS. No ejecuta ningún comando, no lee ningún archivo y no guarda ningún secreto del equipo. WebSocket, gRPC y MQTT no pasan por él.
- Solo alcanza los hosts de `--allowed-hosts`, incluidas las redirecciones. Un host sin puerto autoriza 80 y 443.
- Escribe una línea por petición: la fecha, el miembro, el método, la dirección sin sus parámetros y el resultado.
- Habla HTTP sin cifrar. Ponga un proxy HTTPS delante: sin HTTPS, los navegadores rechazan la versión web, y los tokens no deben circular en claro.
- Para retirar a un miembro, borre su línea y reinicie el relé.

## Archivos

Un navegador no dice dónde está una carpeta. Cuando u-fetch pida una, escriba su ruta. Los archivos guardados van a las descargas del navegador.

## Opciones

<!-- options -->

Sirve la interfaz web en este ordenador, con todo lo que hace la aplicación de escritorio.

**Opciones**

- `--port <port>`: Puerto del agente. 0 elige uno libre. [7717]
- `--allow-origin <allow-origin>`: Otra dirección web autorizada a usar el agente, como https://fetch.example.com. Repetible.
- `--relay`: Inicia en su lugar un relé de equipo: solo transmite peticiones HTTP, para los miembros con un token y hacia los hosts de --allowed-hosts.
- `--host <host>`: Dirección en la que escucha el relé. [0.0.0.0]
- `--allowed-hosts <allowed-hosts>`: Host que el relé puede alcanzar: api.example.com, *.example.com o host:puerto. Repetible, o separados por comas.
- `--tokens <tokens>`: Archivo de los miembros del equipo, uno por línea: un nombre, un espacio, un token de al menos 20 caracteres.

<!-- /options -->
