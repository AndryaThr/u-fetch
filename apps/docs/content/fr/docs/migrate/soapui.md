# Venir de SoapUI

## 1. Préparer le projet

Prenez le fichier XML du projet. Un projet composite, enregistré comme un dossier, est lu aussi.

## 2. Importer

Choisissez **Importer…** et donnez le fichier, ou passez par la ligne de commande :

```bash
ufetch import shop-soapui-project.xml --directory ./shop
```

Si le projet cite des schémas du réseau, l’aperçu les liste. Ils ne sont téléchargés que si vous le demandez : bouton de l’aperçu, ou `--fetch-schemas`.

## Ce que vous retrouvez

| Dans SoapUI                  | Dans u-fetch                                                       |
| ---------------------------- | ------------------------------------------------------------------ |
| Interface et ses opérations  | Un dossier, avec une requête SOAP par opération                    |
| Cas de test                  | Une [automatisation](../automations.md)                            |
| Assertions XPath et Contains | Les mêmes contrôles : les résultats sont comparés à ceux de SoapUI |
| Transfert de propriété       | Une valeur extraite d’une étape et passée à la suivante            |
| Propriétés du projet         | Variables                                                          |
| Test runner                  | [`ufetch run`](../cli/run.md)                                      |

## Ce qui n’est pas importé

Les interfaces REST, les services mock, les tests de charge et les scripts Groovy. Chacun est listé dans le rapport. Réécrivez un script Groovy en JavaScript : voir [Scripts et tests](../scripts.md). Pour la charge, voir [Tests de charge](../load.md).
