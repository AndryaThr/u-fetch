---
summary: Instale u-fetch, envíe una petición y guárdela en una colección que su equipo pueda compartir. Calcule diez minutos. Marque cada paso al terminarlo; su progreso se queda en este navegador.
next: requests.md, scripts.md, automations.md, import-export.md
---

# Inicio rápido

:::prerequisites

- Un ordenador con Windows o Linux. Para probar sin instalar nada, abra la [versión web](web.md): los cuatro primeros pasos también funcionan allí.
- [Git](https://git-scm.com/downloads), solo para el último paso.

:::

:::steps

### Instalar u-fetch

:::tabs

### Windows

Descargue el instalador desde la [página de descargas](/es/downloads/) y ejecútelo. El archivo portátil no necesita instalación: extráigalo y abra `u-fetch.exe`.

### Linux

Descargue el paquete de su distribución desde la [página de descargas](/es/downloads/) y luego:

```sh
sudo apt install ./u-fetch.deb   # Debian, Ubuntu
sudo dnf install ./u-fetch.rpm   # Fedora
```

:::

### Crear una colección

En la pantalla de inicio, elija **Nueva colección**, dele un nombre y una carpeta. La colección es esa carpeta: u-fetch escribe en ella un archivo `ufetch.yaml` y un pequeño archivo por petición.

### Enviar su primera petición

1. Junto al nombre de la colección, pulse **+** y luego **Nueva petición**. Llámela `Users`.
2. Escriba esta dirección:

```text
https://jsonplaceholder.typicode.com/users
```

3. Pulse **Enviar** o `Ctrl+Intro`.

La respuesta aparece debajo: su estado, su duración, sus cabeceras y su contenido.

:::tip

`Ctrl+K` abre la paleta de comandos. Encuentra cada herramienta, petición y ajuste.

:::

### Poner el servidor en un entorno

En lugar de repetir la dirección del servidor, póngale nombre una sola vez.

1. Abra **Variables y entornos**, en la barra izquierda.
2. Cree un entorno llamado `Test`, con una variable `baseUrl` que vale `https://jsonplaceholder.typicode.com`.
3. Elija `Test` arriba de la petición y cambie su dirección por `{{baseUrl}}/users`.

Con un segundo entorno, las mismas peticiones van a otro servidor. Pase el ratón sobre una variable para ver su valor.

### Comprobar la respuesta automáticamente

En la pestaña **Scripts** de la petición, bajo **Después de la respuesta**, escriba:

```js
pm.test("diez usuarios", () => {
  pm.expect(pm.response.json()).to.have.lengthOf(10);
});
```

Envíe de nuevo: la pestaña **Tests** de la respuesta muestra el resultado. Si u-fetch le pide aprobar los scripts de la colección, léalos y acepte.

### Compartir la colección con git

1. Abra **Git**, en la barra izquierda.
2. En los remotos, añada la dirección de un repositorio vacío de su equipo.
3. Elija **Preparar todo**, escriba un mensaje y luego **Commit** y **Push**.

Sus colegas clonan el repositorio desde la pantalla de inicio de u-fetch. Los secretos no están en él: se quedan en el llavero de cada persona.

:::

:::success

Tiene una colección que se prueba y se revisa. La misma carpeta también se ejecuta en un terminal, con [`ufetch run`](cli/run.md).

:::
