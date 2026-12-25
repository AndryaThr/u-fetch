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

## Archivos

Un navegador no dice dónde está una carpeta. Cuando u-fetch pida una, escriba su ruta. Los archivos guardados van a las descargas del navegador.

## Opciones

<!-- options -->

Sirve la interfaz web en este ordenador, con todo lo que hace la aplicación de escritorio.

**Opciones**

- `--port <port>`: Puerto del agente. 0 elige uno libre. [7717]
- `--allow-origin <allow-origin>`: Otra dirección web autorizada a usar el agente, como https://fetch.example.com. Repetible.

<!-- /options -->
