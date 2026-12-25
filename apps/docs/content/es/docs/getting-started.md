# Empezar

## Primera colección

1. Elija **Nueva colección**, un nombre y una carpeta.
2. u-fetch crea la carpeta con su archivo `ufetch.yaml` y la convierte en un repositorio Git.
3. Añada una solicitud desde el menú del árbol.

Cada solicitud es un pequeño archivo YAML. Puede leerlo, revisarlo y compartirlo con Git, como el resto de su código.

## Primera solicitud

1. Escriba una dirección, por ejemplo `https://api.example.com/users`.
2. Pulse `Ctrl+Intro`.
3. Lea el estado, los tiempos, las cabeceras y el cuerpo en el panel de respuesta.

`Ctrl+K` abre la paleta de comandos: encuentra cada herramienta, solicitud y ajuste.

## No repetirse

Ponga la dirección del servidor en un entorno, con el nombre `baseUrl`, y escriba `{{baseUrl}}/users`. Al cambiar de entorno cambia el servidor de todas las solicitudes. Vea [Variables y secretos](variables.md).

## Traer sus colecciones

**Importar…**, en la pantalla de inicio, lee los archivos de Postman, Insomnia, Bruno, SoapUI y muchos otros. Un informe indica lo que no se pudo convertir con exactitud. Vea [Importar y exportar](import-export.md).

## Después

- [Solicitudes y respuestas](requests.md)
- [Autenticación](authentication.md)
- [Scripts y pruebas](scripts.md)
- [Automatizaciones](automations.md)
