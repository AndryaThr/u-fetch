# Venir de Postman

## 1. Exportar desde Postman

- **Todo**: en los ajustes de su cuenta de Postman, exporte sus datos. Obtiene un archivo ZIP o JSON con sus colecciones y entornos.
- **Una colección**: en su menú, expórtela en formato v2.1. Exporte también sus entornos.

## 2. Importar

Elija **Importar…** e indique el archivo. Una exportación de cuenta crea una colección por cada una de las suyas. Importe los entornos en la colección que los usa.

## Lo que encontrará

| En Postman                       | En u-fetch                                               |
| -------------------------------- | -------------------------------------------------------- |
| Colección, carpetas, solicitudes | Lo mismo, un archivo por solicitud                       |
| Scripts pre-request y de prueba  | Los mismos scripts, sin cambios                          |
| Ejemplos                         | Ejemplos de la solicitud                                 |
| Entornos, variables globales     | Lo mismo; los secretos van al llavero                    |
| Valor inicial y actual           | Igual: solo se comparte el valor inicial                 |
| Collection Runner, Newman        | **Ejecutar la colección**, [`ufetch run`](../cli/run.md) |
| Workspace, compartir             | Un repositorio Git                                       |
| Servidor mock                    | [Servidor mock](../mock.md), en su ordenador             |
| Monitor                          | [`ufetch schedule`](../cli/schedule.md) o su CI          |
| Visualizer                       | `pm.visualizer`                                          |

## Qué comprobar

1. Lea el informe de la importación.
2. Lea los scripts y elija **Aprobar scripts**. Hasta entonces, no se ejecutan.
3. Rellene los secretos que se le pidan: Postman no siempre los exporta.

No disponibles: `pm.vault`, los paquetes descargados por un script (`npm:`, `jsr:`) y las funciones ligadas a la nube de Postman.

## Probar antes de cambiar

`ufetch run` lee una colección de Postman sin convertirla, en lugar de Newman:

```bash
ufetch run shop.postman_collection.json -e staging.postman_environment.json
```

Para volver atrás, exporte la colección en formato Postman v2.1.
