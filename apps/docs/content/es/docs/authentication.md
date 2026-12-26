---
summary: Configure la autenticación una vez, en la colección o en una carpeta: las peticiones que contienen la heredan. Los tokens y contraseñas van al llavero.
next: variables.md, requests.md, settings.md
---

# Autenticación

Elija la autenticación en la colección, una carpeta o una solicitud. **Heredar del padre**, la opción por defecto de una solicitud, toma la más cercana por encima de ella.

| Tipo                  | `type` en el archivo | Observaciones                                                                                     |
| --------------------- | -------------------- | ------------------------------------------------------------------------------------------------- |
| Clave de API          | `apikey`             | En una cabecera o en la dirección                                                                 |
| Token Bearer          | `bearer`             | El prefijo se puede cambiar                                                                       |
| Basic, Digest         | `basic`, `digest`    |                                                                                                   |
| OAuth 2.0             | `oauth2`             | Código de autorización con PKCE, client credentials, contraseña, código de dispositivo, implícito |
| OAuth 1.0a            | `oauth1`             |                                                                                                   |
| AWS Signature v4      | `awsv4`              |                                                                                                   |
| JWT Bearer, ASAP      | `jwt`, `asap`        | El token se firma en cada solicitud                                                               |
| Hawk, Akamai EdgeGrid | `hawk`, `edgegrid`   |                                                                                                   |
| NTLM, Negotiate       | `ntlm`, `negotiate`  | Negotiate usa Kerberos                                                                            |

Un [plugin](plugins.md) puede añadir otro tipo.

## Mantener las contraseñas fuera de los archivos

Escriba `{{password}}` en el campo y marque `password` como secreta en el entorno. El archivo contiene entonces solo el nombre.

## OAuth 2.0

La autorización se abre en su navegador y la respuesta vuelve a un puerto de este ordenador. El token se guarda cifrado, en este ordenador, y se renueva cuando caduca.

## Certificados y proxies

- Una **autoridad privada** se añade en los ajustes, con los certificados.
- Un **certificado de cliente** (PEM o PKCS#12) sirve para los hosts que indique.
- El **proxy** es por defecto el del sistema. Se puede elegir otro para todo, para una colección o para una sola solicitud.
