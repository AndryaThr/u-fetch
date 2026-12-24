# 46 : SOAP complet

**Phase** P3 + lot P5 · **Statut** fait (P3, Windows ; Linux à vérifier) ; lot P5 fait · **Dépend de** 13 (SOAP brut, `.soap.yaml` minimal), 31

## But
SOAP guidé par le WSDL : import WSDL/XSD, génération d'enveloppe, éditeur XML guidé par le XSD, vue Fault, WS-Security (bases), WS-Addressing, MTOM, XPath, import SoapUI. Lot P5 : WS-Security avancé.

## Format `*.soap.yaml` (étend le type minimal du plan 13)
```yaml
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
  action: "urn:catalog#GetProduct"
  security:
    type: usernameToken
    username: "{{soapUser}}"
    password: "{{soapPassword}}"
    passwordType: digest           # text | digest
    timestamp: true
  addressing: { action: …, messageId: auto, to: …, replyTo: … }   # facultatif
  envelope: |
    <soapenv:Envelope xmlns:soapenv="http://schemas.xmlsoap.org/soap/envelope/" xmlns:cat="urn:catalog">
      <soapenv:Header/>
      <soapenv:Body>
        <cat:GetProductRequest><cat:id>{{productId}}</cat:id></cat:GetProductRequest>
      </soapenv:Body>
    </soapenv:Envelope>
```
Headers déduits : 1.1 → `text/xml` + `SOAPAction` ; 1.2 → `application/soap+xml; action=…` ; modifiables. Migrer les fichiers du type minimal (plan 13) si la forme change (migration en mémoire, plan 03).

## À construire
- **Spike en début de plan** : module WSDL/XSD maison sur un corpus réel (services publics, SAP, Salesforce, .NET WCF, Java CXF) dans `tests/corpus/wsdl/` ; une crate existante seulement si le spike la valide ; XPath `sxd-xpath` (XPath 1.0) à valider. Résultat dans le plan 74.
- `crates/uf-exec/src/soap/` (ou `crates/uf-soap` si gros) :
  - XML : `quick-xml`, **DTD et entités externes désactivées**, limites de profondeur et de taille (erreurs `xml-dtd-forbidden`, `xml-too-deep`, `xml-too-large`).
  - WSDL 1.1 et 2.0 ; XSD (sous-ensemble : `element`, `complexType`, `sequence`, `choice`, `all`, `attribute`, `simpleType` + restrictions, `extension`, `import`, `include`) ; validation non bloquante (écarts signalés).
  - `import`/`include` distants résolus **sur action explicite**, liste des URL affichée avant ; copies dans `specs/`.
  - Génération d'enveloppe depuis le XSD (valeurs d'exemple par type, facultatifs au choix, branches `choice`, namespaces).
  - Réponse : vue Fault (`faultcode`/`Code`, `faultstring`/`Reason`, `detail`), arbre, conversion JSON.
  - WS-Security : UsernameToken (texte/digest, nonce, created), Timestamp. WS-Addressing.
  - MTOM/XOP et SwA (multipart/related).
  - XPath : namespaces déclarés une fois ; `uf.xml.xpath()`, `uf.soap.fault()`, `uf.soap.body()` (plan 26) ; assertions en un clic sur un nœud XML (plan 27).
- Import WSDL (`uf-convert`) : un dossier par service, une requête par opération.
- Import SoapUI (projets XML, composites) : interfaces → `.soap.yaml` ; test suites → automatisations (assertions XPath et Contains) ; propriétés → variables.
- Automatisations : étapes `soap:` ou référence ; injection dans l'enveloppe ; extraction XPath ; pagination page/jeton XPath (plan 33) ; Fault = échec d'étape.
- Génération de code (plan 23) : curl, PowerShell, Python (zeep), Java (JAX-WS), C# (WCF), PHP (SoapClient).
- UI : navigateur services → ports → opérations (doc du WSDL) ; éditeur XML (coloration, repli, autocomplétion depuis le XSD, validation, formatage).

### Lot P5 : WS-Security avancé
Signature et chiffrement X.509 (XML-DSig, XML-Enc), SAML. `xmlsec` (liaison C) ou implémentation ciblée : décision en P5.

## Backend de test (`tests/server/src/routes/soap.js`)
SOAP 1.1 et 1.2 : `GET /soap?wsdl` (XSD importés), `GetProduct`, `ListProducts` paginé, `CreateOrder`, Faults, WS-Security UsernameToken, MTOM. Paquet npm seulement si indispensable.

## Tests
- 20+ WSDL réels : chaque opération génère une enveloppe valide contre son XSD.
- Projet SoapUI du corpus : mêmes résultats d'assertions.
- Fuzzing des parsers XML, WSDL, XSD (`cargo xtask fuzz`) ; tests XXE et « billion laughs » refusés.

## Critères d'acceptation
- [x] Au moins 20 WSDL réels du corpus (dont SAP, Salesforce, WCF, CXF) : chaque opération génère une enveloppe **valide contre son XSD**. *(25 fichiers, 175 opérations ; le validateur est lui-même comparé à celui de .NET)*
- [x] Un projet SoapUI du corpus s'importe et ses test suites donnent les mêmes résultats d'assertions. *(41 assertions, comparées à une exécution réelle de SoapUI 5.8.0 gardée dans `crates/uf-core/tests/fixtures/soapui-results.json`)*
- [x] Une automatisation SOAP avec extraction XPath et pagination tourne de bout en bout.
- [x] Les parsers XML, WSDL et XSD résistent au fuzzing et refusent XXE et « billion laughs ».

### Lot P5 : WS-Security avancé
- [x] Signature et chiffrement X.509 et SAML validés contre le backend de test. *(case ajoutée pour suivre le lot P5 de l'index ; signatures et chiffrement vérifiés aussi avec `xmlsec` 1.3)*

## Réalisé
- `crates/uf-soap` (portable) : XML sans DTD (profondeur et taille bornées), XSD, WSDL 1.1 et 2.0, enveloppes d'exemple, comparaison au schéma, XPath 1.0, MTOM/XOP et SwA, `UsernameToken`, `Timestamp`, WS-Addressing.
- Format : `wsdl:`, `soap:` (service, port, opération, sécurité, adressage, pièces jointes, `mtom`, `acceptFault`, `validateResponse`), `auth:`, `scripts:` et `expect:`. La version, l'action et l'enveloppe restent à la racine comme au plan 13 : aucun fichier à migrer.
- Une Fault fait échouer l'envoi (`soap.fault`), sauf `acceptFault` ou un `expect.status` d'erreur.
- Scripts : `uf.xml.xpath()`, `uf.soap.fault()`, `uf.soap.body()`. Automatisations : étapes `soap:`, extraction, `collect` et `nextFrom` en XPath, pagination `page` et `cursor`.
- Import WSDL (un dossier par service, une requête par opération) et SoapUI (simple ou composite). Les schémas distants manquants sont listés ; ils ne se téléchargent que sur demande (`--fetch-schemas`, bouton de l'aperçu).
- Code généré : zeep, JAX-WS, WCF, `SoapClient`, et les générateurs HTTP. Les trois premiers sont exécutés contre le backend en SOAP 1.1 et 1.2 ; PHP n'est pas installé sur le poste, son code n'a pas été exécuté.
- UI : `packages/ui/src/soap/` (services, options, écarts, complétion depuis le schéma, mise en forme) ; réponse XML : Fault, arbre dont chaque nœud donne son XPath, JSON, assertion en un clic.

- Lot P5 : `uf-soap/src/wssec.rs` et `security.signature`, `security.encryption`, `security.saml` dans `.soap.yaml`. Ordre : assertion SAML signée, Body chiffré, puis Body et Timestamp signés ; clés et certificats en fichiers PEM de la collection ou en texte.

## Décisions et écarts
- Lot P5 : implémentation ciblée en Rust, sans la liaison C `xmlsec`. RSA-SHA256 ou RSA-PSS, AES-256-GCM, RSA-OAEP SHA-256, canonisation exclusive ; pas de SHA-1 pour signer, de 3DES, ni de clé elliptique.
- Lot P5 : selon le profil X.509, le certificat est un `BinarySecurityToken` et la clé chiffrée est dans `wsse:Security`. Non essayé contre un vrai serveur WCF ou CXF. Les réponses signées ou chiffrées ne sont ni vérifiées ni déchiffrées.
- Comparaison au schéma jamais bloquante, et une valeur qui contient `{{…}}` est admise.
- SoapUI : interfaces REST, mocks, tests de charge et scripts Groovy ne sont pas importés, et chacun est signalé.
- Envoyer l'enveloppe telle quelle, même dans le code généré : les clients typés demanderaient de reconstruire les objets du WSDL.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
