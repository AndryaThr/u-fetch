# Venir de SoapUI

## 1. Preparar el proyecto

Tome el archivo XML del proyecto. También se lee un proyecto compuesto, guardado como carpeta.

## 2. Importar

Elija **Importar…** e indique el archivo, o use la línea de comandos:

```bash
ufetch import shop-soapui-project.xml --directory ./shop
```

Si el proyecto cita esquemas de la red, la vista previa los indica. Solo se descargan si lo pide: botón de la vista previa, o `--fetch-schemas`.

## Lo que encontrará

| En SoapUI                   | En u-fetch                                                         |
| --------------------------- | ------------------------------------------------------------------ |
| Interfaz y sus operaciones  | Una carpeta, con una solicitud SOAP por operación                  |
| Caso de prueba              | Una [automatización](../automations.md)                            |
| Aserciones XPath y Contains | Los mismos controles: los resultados se comparan con los de SoapUI |
| Transferencia de propiedad  | Un valor extraído de un paso y pasado al siguiente                 |
| Propiedades del proyecto    | Variables                                                          |
| Test runner                 | [`ufetch run`](../cli/run.md)                                      |

## Lo que no se importa

Las interfaces REST, los servicios mock, las pruebas de carga y los scripts Groovy. Cada uno aparece en el informe. Reescriba un script Groovy en JavaScript: vea [Scripts y pruebas](../scripts.md). Para la carga, vea [Pruebas de carga](../load.md).
