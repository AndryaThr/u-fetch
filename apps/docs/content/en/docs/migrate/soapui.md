# Move from SoapUI

## 1. Prepare the project

Take the XML file of the project. A composite project, saved as a folder, is read too.

## 2. Import

Choose **Import…** and give the file, or use the command line:

```bash
ufetch import shop-soapui-project.xml --directory ./shop
```

If the project refers to schemas on the network, the preview lists them. They are downloaded only if you ask: button of the preview, or `--fetch-schemas`.

## What you find again

| In SoapUI                     | In u-fetch                                                     |
| ----------------------------- | -------------------------------------------------------------- |
| Interface and its operations  | A folder, with one SOAP request per operation                  |
| Test case                     | An [automation](../automations.md)                             |
| XPath and Contains assertions | The same checks: the results are compared with those of SoapUI |
| Property transfer             | A value extracted from a step and passed to the next           |
| Project properties            | Variables                                                      |
| Test runner                   | [`ufetch run`](../cli/run.md)                                  |

## What is not imported

REST interfaces, mock services, load tests and Groovy scripts. Each one is listed in the report. Rewrite a Groovy script in JavaScript: see [Scripts and tests](../scripts.md). For load, see [Load tests](../load.md).
