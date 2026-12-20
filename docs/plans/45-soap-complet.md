# 45 : SOAP complet

> SOAP en type de requête guidé par le WSDL : import WSDL/XSD, génération d'enveloppe, éditeur XML guidé par le schéma, vue Fault, WS-Security, MTOM, XPath, import SoapUI. WS-Security avancé en lot P5.

**Phase :** P3 + lot P5 · **Dépend de :** [12](12-editeur-requete-http.md) (SOAP brut), [30](30-automatisations-etapes.md)

## Format
```yaml
# collection/legacy/get-product.soap.yaml
format: 1
id: 01JFS0SOAP000000000000000A
name: GetProduct (SOAP)
url: "{{soapUrl}}/CatalogService"
wsdl: specs/catalog.wsdl
soap:
  version: "1.1"                   # 1.1 | 1.2
  service: CatalogService
  port: CatalogPort
  operation: GetProduct
  action: "urn:catalog#GetProduct" # depuis le WSDL, modifiable
  security:                        # WS-Security, facultatif
    type: usernameToken
    username: "{{soapUser}}"
    password: "{{soapPassword}}"
    passwordType: digest           # text | digest
    timestamp: true
  envelope: |
    <soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/" xmlns:cat="urn:catalog">
      <soapenv:Header/>
      <soapenv:Body>
        <cat:GetProductRequest><cat:id>{{productId}}</cat:id></cat:GetProductRequest>
      </soapenv:Body>
    </soapenv:Envelope>
```
`Content-Type` et `SOAPAction` déduits de la version (1.1 : `text/xml` + `SOAPAction` ; 1.2 : `application/soap+xml; action=…`), modifiables.

## Fonctions
| Fonction | Détail |
|---|---|
| Import WSDL | WSDL 1.1 et 2.0, URL ou fichier ; résolution des `import`/`include` (WSDL et XSD) **sur action explicite, liste des URL affichée** ; copie dans `specs/` ; un dossier par service, une requête par opération |
| Navigateur d'opérations | Services → ports → opérations, avec la doc du WSDL |
| **Génération d'enveloppe** | Squelette depuis le XSD : valeurs d'exemple par type, éléments facultatifs au choix, branches `choice`, namespaces |
| Éditeur XML | Coloration, repli, **autocomplétion depuis le XSD**, validation, formatage |
| Réponse | XML formaté ; **vue « Fault »** (`faultcode`/`Code`, `faultstring`/`Reason`, `detail`) ; vue arbre, conversion JSON |
| WS-Security (bases) | UsernameToken (texte ou digest, nonce, created), Timestamp |
| WS-Addressing | `wsa:Action`, `MessageID`, `To`, `ReplyTo` |
| Pièces jointes | MTOM/XOP, SwA |
| XPath | Namespaces déclarés une fois ; assertions en un clic sur un nœud ; `uf.xml.xpath()`, `uf.soap.fault()`, `uf.soap.body()` |
| Automatisations | Étapes `soap:` ou référence ; injection dans l'enveloppe ; extraction XPath ; pagination par page ou jeton XPath ; un Fault = échec d'étape |
| **Import SoapUI** | Projets XML (y compris composites) : interfaces → `.soap.yaml` ; test suites → **automatisations** (assertions XPath et Contains reprises) ; propriétés → variables |
| Génération de code | curl, PowerShell, Python (zeep), Java (JAX-WS), C# (WCF), PHP (SoapClient) |

## Choix techniques
- `quick-xml`, **DTD et entités externes désactivées** (XXE), limites de profondeur et de taille.
- **Module WSDL/XSD maison** (sous-ensemble utile : `element`, `complexType`, `sequence`, `choice`, `all`, `attribute`, `simpleType` et restrictions, `extension`, `import`, `include`), aussi en mode validation (écarts signalés, jamais bloquants). **Spike au début du plan** sur un corpus réel (services publics, SAP, Salesforce, .NET WCF, Java CXF) ; une crate existante n'est retenue que si le spike la valide.
- XPath : `sxd-xpath` (XPath 1.0), à valider au spike.

## Lot P5 : WS-Security avancé
Signature et chiffrement X.509 (XML-DSig, XML-Enc), SAML. `xmlsec` (liaison C) ou implémentation ciblée : décision en P5.

## Backend de test
Service SOAP 1.1 et 1.2 : `GET /soap?wsdl` (XSD importés), `GetProduct`, `ListProducts` paginé, `CreateOrder`, Faults, WS-Security UsernameToken, MTOM ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Au moins 20 WSDL réels du corpus (dont SAP, Salesforce, WCF, CXF) : chaque opération génère une enveloppe **valide contre son XSD**.
- [ ] Un projet SoapUI du corpus s'importe et ses test suites donnent les mêmes résultats d'assertions.
- [ ] Une automatisation SOAP avec extraction XPath et pagination tourne de bout en bout.
- [ ] Les parsers XML, WSDL et XSD résistent au fuzzing et refusent XXE et « billion laughs ».
