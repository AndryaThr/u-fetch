//! Types des fichiers d'une collection (plan 03, format 1).
//!
//! L'ordre des champs de chaque `record!` est l'ordre canonique des clés.
//! Les autres types de fichiers (`.gql.yaml`, `.ws.yaml`…) arrivent avec leur plan.

use crate::expect::Expect;
use crate::node::Map;
use crate::protocol::Any;
use crate::record::Named;
use crate::settings::{CollectionSettings, RequestDefaults};
use crate::{record, string_enum};

pub use crate::auth::{ApiKeyIn, AuthConfig, AuthConfig as Auth};

/// Version courante du format de fichiers.
pub const FORMAT: u32 = 1;

record! {
    /// Paire nom/valeur (paramètre, header, variable de dossier).
    pub struct KeyValue {
        req name: String = "name",
        opt value: Option<String> = "value",
        #[schemars(extend("default" = true))]
        def(true) enabled: bool = "enabled",
        opt description: Option<String> = "description",
    }
}

record! {
    /// Destinataire d'un secret d'équipe `age` (plan 15, P2).
    pub struct Recipient {
        req name: String = "name",
        req public_key: String = "publicKey",
    }
}

record! {
    /// Exemptions du scan de secrets (plan 38) : empreintes SHA-256 de
    /// `rule + valeur` à ne pas signaler.
    pub struct SecretScan {
        #[schemars(default)]
        list allow: Vec<String> = "allow",
    }
}

string_enum! {
    /// Ce que les agents peuvent faire (serveur MCP, plan 52).
    pub enum McpMode {
        ReadOnly = "read-only",
        Execute = "execute",
        Write = "write",
    }
}

string_enum! {
    /// Actions d'agent à faire confirmer par l'utilisateur.
    pub enum McpConfirm {
        /// Créer ou changer un fichier de la collection.
        Write = "write",
        Delete = "delete",
        /// Envoyer avec un environnement protégé.
        Protected = "protected",
    }
}

record! {
    /// Droits des agents sur la collection.
    pub struct McpSettings {
        #[schemars(extend("default" = "execute"))]
        opt mode: Option<McpMode> = "mode",
        /// Environnements permis ; absent : tous, sauf ceux qui sont protégés.
        opt environments: Option<Vec<String>> = "environments",
        /// Environnements où seuls GET, HEAD et OPTIONS partent.
        #[schemars(default)]
        list read_only_environments: Vec<String> = "readOnlyEnvironments",
        /// Hôtes ajoutés à ceux des environnements pour une requête écrite par un
        /// agent ; `*.exemple.fr` : ses sous-domaines.
        #[schemars(default)]
        list allowed_hosts: Vec<String> = "allowedHosts",
        /// Actions à confirmer ; absent : toutes.
        opt confirm: Option<Vec<McpConfirm>> = "confirm",
    }
}

string_enum! {
    /// Gravité d'une règle de relecture d'une spécification.
    pub enum LintLevel {
        Off = "off",
        Info = "info",
        Warning = "warning",
        Error = "error",
    }
}

record! {
    /// Rendus personnalisés (`pm.visualizer`, plan 59).
    pub struct VisualizerSettings {
        /// Origines autorisées pour les ressources distantes du gabarit.
        #[schemars(default)]
        list allowed_origins: Vec<String> = "allowedOrigins",
    }
}

record! {
    /// Manifeste `ufetch.yaml`.
    pub struct Manifest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt default_environment: Option<String> = "defaultEnvironment",
        #[schemars(default)]
        list recipients: Vec<Recipient> = "recipients",
        opt secret_scan: Option<SecretScan> = "secretScan",
        opt settings: Option<CollectionSettings> = "settings",
        opt mcp: Option<McpSettings> = "mcp",
        /// Spécification liée à la collection entière (`specs/openapi.yaml`, plan 53).
        opt spec: Option<String> = "spec",
        /// Règles de relecture des spécifications : gravité par règle.
        #[schemars(default)]
        def(Named::default()) spec_lint: Named<LintLevel> = "specLint",
        /// Visualiseur : origines distantes autorisées par la collection.
        opt visualizer: Option<VisualizerSettings> = "visualizer",
        /// Plugins WASM activés pour cette collection (plan 64) ; l'activation
        /// globale vit dans l'état d'installation (`<config>/plugins`).
        #[schemars(default)]
        list plugins: Vec<String> = "plugins",
    }
}

record! {
    /// Scripts d'un élément (plan 26).
    pub struct Scripts {
        opt pre_request: Option<String> = "preRequest",
        opt post_response: Option<String> = "postResponse",
        /// API des scripts : `pm` (défaut), `insomnia`, `bru` ou `jetbrains`.
        opt dialect: Option<String> = "dialect",
    }
}

string_enum! {
    /// Type de body.
    pub enum BodyType {
        None = "none",
        Json = "json",
        Xml = "xml",
        Text = "text",
        Html = "html",
        Javascript = "javascript",
        Form = "form",
        Urlencoded = "urlencoded",
        Binary = "binary",
    }
}

string_enum! {
    /// Type d'un champ de formulaire.
    pub enum FieldType {
        Text = "text",
        File = "file",
    }
}

record! {
    /// Champ d'un body `form` ou `urlencoded`.
    pub struct FormField {
        req name: String = "name",
        opt kind: Option<FieldType> = "type",
        opt value: Option<String> = "value",
        opt src: Option<String> = "src",
        /// Content-Type de la partie (form-data) ; absent : déduit par libcurl.
        opt content_type: Option<String> = "contentType",
        #[schemars(extend("default" = true))]
        def(true) enabled: bool = "enabled",
    }
}

record! {
    /// Body d'une requête. `src` : fichier relatif à la collection (binaire, ou body
    /// volumineux externalisé dans un fichier voisin).
    pub struct Body {
        req kind: BodyType = "type",
        opt content: Option<String> = "content",
        opt src: Option<String> = "src",
        #[schemars(default)]
        list fields: Vec<FormField> = "fields",
    }
}

record! {
    /// Requête HTTP `*.req.yaml`. `method` est libre (PURGE, PROPFIND…).
    pub struct Request {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req method: String = "method",
        req url: String = "url",
        #[schemars(default)]
        list path_params: Vec<KeyValue> = "pathParams",
        #[schemars(default)]
        list params: Vec<KeyValue> = "params",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt body: Option<Body> = "body",
        opt auth: Option<Auth> = "auth",
        opt scripts: Option<Scripts> = "scripts",
        /// Réglages propres à la requête, au-dessus de ceux des dossiers et de la collection.
        opt settings: Option<RequestDefaults> = "settings",
        /// Attentes vérifiées sans script après la réponse (plan 27).
        opt expect: Option<Expect> = "expect",
        opt docs: Option<String> = "docs",
    }
}

record! {
    /// Dossier `_folder.yaml` (à la racine `collection/` : réglages de la collection).
    pub struct Folder {
        req format: u32 = "format",
        req id: String = "id",
        opt name: Option<String> = "name",
        opt order: Option<String> = "order",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        #[schemars(default)]
        list variables: Vec<KeyValue> = "variables",
        opt auth: Option<Auth> = "auth",
        opt scripts: Option<Scripts> = "scripts",
        /// Réglages des requêtes du dossier (à la racine : ceux de la collection,
        /// au-dessus de `ufetch.yaml > settings.requestDefaults`).
        opt settings: Option<RequestDefaults> = "settings",
        opt docs: Option<String> = "docs",
        /// Spécification dont vient le dossier (`specs/openapi.yaml`, plan 53).
        opt spec: Option<String> = "spec",
    }
}

string_enum! {
    /// Version de SOAP.
    pub enum SoapVersion {
        V11 = "1.1",
        V12 = "1.2",
    }
}

string_enum! {
    /// Écriture du mot de passe d'un `UsernameToken`.
    pub enum PasswordType {
        Text = "text",
        Digest = "digest",
    }
}

string_enum! {
    /// Algorithme de signature XML-DSig d'une requête SOAP (lot P5).
    pub enum SoapSignatureAlgorithm {
        /// RSA-SHA256 (PKCS#1 v1.5), le plus courant.
        RsaSha256 = "rsa-sha256",
        /// RSA-PSS avec SHA-256 et un sel de 32 octets.
        RsaPssSha256 = "rsa-pss-sha256",
    }
}

string_enum! {
    /// Algorithme de chiffrement XML-Enc d'une requête SOAP (lot P5).
    pub enum SoapEncryptionAlgorithm {
        /// AES-256-GCM (nonce de 12 octets et marque d'authentification de 16 octets).
        Aes256Gcm = "aes-256-gcm",
    }
}

record! {
    /// Clé et certificat d'une signature XML-DSig enveloppée (lot P5).
    /// Un champ peut être un chemin relatif à la collection ou un PEM inline.
    pub struct SoapSignature {
        /// Clé privée RSA au format PEM (PKCS#8 ou PKCS#1).
        req private_key: String = "privateKey",
        /// Certificat X.509 PEM, envoyé avec la requête (`wsse:BinarySecurityToken`).
        req certificate: String = "certificate",
        def(SoapSignatureAlgorithm::RsaSha256) algorithm: SoapSignatureAlgorithm = "algorithm",
        /// Signe aussi le `Timestamp` présent, ou en ajoute un s'il manque.
        #[schemars(extend("default" = true))]
        def(true) timestamp: bool = "timestamp",
    }
}

record! {
    /// Chiffrement XML-Enc du contenu du Body par une clé AES jetable, elle-même
    /// chiffrée en RSA-OAEP avec le certificat X.509 du destinataire (lot P5).
    pub struct SoapEncryption {
        /// Certificat X.509 PEM du destinataire : une clé RSA-OAEP SHA-256.
        req certificate: String = "certificate",
        def(SoapEncryptionAlgorithm::Aes256Gcm) algorithm: SoapEncryptionAlgorithm = "algorithm",
    }
}

record! {
    /// Attribut d'une assertion SAML 2.0.
    pub struct SoapSamlAttribute {
        req name: String = "name",
        req value: String = "value",
    }
}

record! {
    /// Assertion SAML 2.0 émise dans le header `wsse:Security` (lot P5).
    pub struct SoapSaml {
        /// Émetteur de l'assertion (`saml:Issuer`).
        req issuer: String = "issuer",
        /// Audience (`saml:Audience`).
        req audience: String = "audience",
        /// Sujet (`saml:NameID`).
        opt subject: Option<String> = "subject",
        /// Destinataire de l'assertion ; absent : l'URL de la requête.
        opt recipient: Option<String> = "recipient",
        /// Format du `NameID` ; absent : `urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified`.
        opt name_id_format: Option<String> = "nameIdFormat",
        /// Durée de validité (NotOnOrAfter) ; défaut : 300 secondes.
        opt validity_seconds: Option<u32> = "validitySeconds",
        /// Signature de l'assertion avec la clé du bloc `signature`.
        #[schemars(extend("default" = false))]
        def(false) sign: bool = "sign",
        #[schemars(default)]
        list attributes: Vec<SoapSamlAttribute> = "attributes",
    }
}

record! {
    /// WS-Security : `UsernameToken`, `Timestamp`, signature X.509, chiffrement
    /// XML-Enc et assertion SAML 2.0. Tous les blocs avancés sont facultatifs.
    pub struct SoapSecurity {
        opt username: Option<String> = "username",
        opt password: Option<String> = "password",
        def(PasswordType::Text) password_type: PasswordType = "passwordType",
        #[schemars(extend("default" = false))]
        def(false) timestamp: bool = "timestamp",
        opt signature: Option<SoapSignature> = "signature",
        opt encryption: Option<SoapEncryption> = "encryption",
        opt saml: Option<SoapSaml> = "saml",
    }
}

record! {
    /// WS-Addressing ; `messageId: auto` tire un identifiant à chaque envoi.
    pub struct SoapAddressing {
        opt action: Option<String> = "action",
        opt message_id: Option<String> = "messageId",
        opt to: Option<String> = "to",
        opt reply_to: Option<String> = "replyTo",
    }
}

record! {
    /// Pièce jointe, citée dans l'enveloppe par `cid:<id>`.
    pub struct SoapAttachment {
        req id: String = "id",
        req src: String = "src",
        opt content_type: Option<String> = "contentType",
    }
}

record! {
    /// Opération du WSDL et options d'envoi d'une requête SOAP.
    pub struct SoapOptions {
        opt service: Option<String> = "service",
        opt port: Option<String> = "port",
        opt operation: Option<String> = "operation",
        opt security: Option<Box<SoapSecurity>> = "security",
        opt addressing: Option<SoapAddressing> = "addressing",
        /// Une Fault ne fait plus échouer l'envoi.
        #[schemars(extend("default" = false))]
        def(false) accept_fault: bool = "acceptFault",
        /// Compare la réponse au schéma du WSDL ; un écart est un test en échec.
        #[schemars(extend("default" = false))]
        def(false) validate_response: bool = "validateResponse",
        /// Pièces jointes en XOP ; sinon à côté de l'enveloppe (SwA).
        #[schemars(extend("default" = false))]
        def(false) mtom: bool = "mtom",
        #[schemars(default)]
        list attachments: Vec<SoapAttachment> = "attachments",
    }
}

record! {
    /// Requête SOAP `*.soap.yaml` : une enveloppe, guidée par un WSDL s'il y en a un.
    pub struct SoapRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req url: String = "url",
        /// Fichier WSDL de la collection (`specs/x.wsdl`).
        opt wsdl: Option<String> = "wsdl",
        req soap_version: SoapVersion = "soapVersion",
        opt action: Option<String> = "action",
        opt soap: Option<SoapOptions> = "soap",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        req envelope: String = "envelope",
        opt auth: Option<Auth> = "auth",
        opt scripts: Option<Scripts> = "scripts",
        opt settings: Option<RequestDefaults> = "settings",
        opt expect: Option<Expect> = "expect",
        opt docs: Option<String> = "docs",
    }
}

string_enum! {
    /// Transport d'une requête GraphQL. `ws` et `sse` ouvrent une session, pour
    /// les subscriptions ; `multipart` envoie des fichiers.
    pub enum GraphqlTransport {
        Post = "post",
        Get = "get",
        Multipart = "multipart",
        Ws = "ws",
        Sse = "sse",
    }
}

record! {
    /// Fichier envoyé pour une variable `Upload` (transport `multipart`).
    pub struct GraphqlFile {
        /// Chemin dans les variables : `input.photo`, `files.0`.
        req variable: String = "variable",
        /// Fichier, relatif à la collection.
        req src: String = "src",
        opt content_type: Option<String> = "contentType",
    }
}

record! {
    /// Opération envoyée avec celle du fichier, dans le même lot.
    pub struct GraphqlOperation {
        opt operation_name: Option<String> = "operationName",
        /// Absent : la requête du fichier.
        opt query: Option<String> = "query",
        opt variables: Option<String> = "variables",
    }
}

record! {
    /// Requête et variables GraphQL d'un fichier `*.gql.yaml`.
    pub struct GraphqlBody {
        req query: String = "query",
        opt variables: Option<String> = "variables",
        #[schemars(default)]
        list files: Vec<GraphqlFile> = "files",
        /// Lot : la réponse est alors un tableau.
        #[schemars(default)]
        list batch: Vec<GraphqlOperation> = "batch",
        /// N'envoie que l'empreinte de la requête, puis son texte si le serveur
        /// ne la connaît pas.
        #[schemars(extend("default" = false))]
        def(false) persisted_query: bool = "persistedQuery",
        /// Compare chaque réponse au schéma (types et nullabilité).
        #[schemars(extend("default" = false))]
        def(false) validate_response: bool = "validateResponse",
        /// Contenu de `connection_init` (transport `ws`).
        opt connection_init: Option<Any> = "connectionInit",
    }
}

impl SoapRequest {
    /// Requête sans WSDL ni option.
    pub fn new(
        id: String,
        name: String,
        url: String,
        soap_version: SoapVersion,
        envelope: String,
    ) -> Self {
        Self {
            format: 1,
            id,
            name,
            order: None,
            url,
            wsdl: None,
            soap_version,
            action: None,
            soap: None,
            headers: Vec::new(),
            envelope,
            auth: None,
            scripts: None,
            settings: None,
            expect: None,
            docs: None,
            extra: Map::new(),
        }
    }
}

impl GraphqlBody {
    pub fn new(query: String, variables: Option<String>) -> Self {
        Self {
            query,
            variables,
            files: Vec::new(),
            batch: Vec::new(),
            persisted_query: false,
            validate_response: false,
            connection_init: None,
            extra: Map::new(),
        }
    }
}

record! {
    /// Requête GraphQL `*.gql.yaml` : une requête HTTP enrichie, sans body classique.
    pub struct GraphqlRequest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        req url: String = "url",
        /// Fichier SDL de la collection (`specs/x.graphql`) ; sinon introspection.
        opt schema: Option<String> = "schema",
        def(GraphqlTransport::Post) transport: GraphqlTransport = "transport",
        opt operation_name: Option<String> = "operationName",
        req graphql: GraphqlBody = "graphql",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt auth: Option<Auth> = "auth",
        opt scripts: Option<Scripts> = "scripts",
        opt settings: Option<RequestDefaults> = "settings",
        opt expect: Option<Expect> = "expect",
        opt docs: Option<String> = "docs",
    }
}
record! {
    /// Variable d'environnement. Une variable `secret` n'a pas de valeur dans le fichier.
    pub struct Variable {
        req name: String = "name",
        opt value: Option<String> = "value",
        opt description: Option<String> = "description",
        #[schemars(extend("default" = false))]
        def(false) secret: bool = "secret",
        #[schemars(extend("default" = true))]
        def(true) enabled: bool = "enabled",
    }
}

record! {
    /// Environnement `environments/*.yaml`.
    pub struct Environment {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt color: Option<String> = "color",
        /// Envoi soumis à confirmation (environnement de production…).
        #[schemars(extend("default" = false))]
        def(false) protected: bool = "protected",
        #[schemars(default)]
        list variables: Vec<Variable> = "variables",
    }
}

record! {
    /// Surcharge facultative de la requête dans un exemple.
    pub struct RequestOverride {
        opt method: Option<String> = "method",
        opt url: Option<String> = "url",
        #[schemars(default)]
        list params: Vec<KeyValue> = "params",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt body: Option<Body> = "body",
    }
}

record! {
    /// Réponse enregistrée dans un exemple.
    pub struct ExampleResponse {
        req status: u16 = "status",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt body: Option<String> = "body",
    }
}

record! {
    /// Exemple enregistré `<requête>.examples/*.yaml`.
    pub struct Example {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        opt request: Option<RequestOverride> = "request",
        req response: ExampleResponse = "response",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::{Map, Node};
    use crate::record::{FromNode, ToNode};

    fn map(entries: Vec<(&str, Node)>) -> Node {
        Node::Map(Map(entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect()))
    }

    #[test]
    fn omits_defaults_and_keeps_unknown_keys_last() {
        let node = map(vec![
            ("future", Node::plain("1")),
            ("enabled", Node::plain("true")),
            ("name", Node::plain("Accept")),
        ]);
        let kv = KeyValue::from_node(node, "headers[0]").unwrap();
        assert_eq!(kv.name, "Accept");
        assert!(kv.enabled);
        let Node::Map(out) = kv.to_node() else {
            panic!()
        };
        let keys: Vec<_> = out.0.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["name", "future"]);
    }

    #[test]
    fn schema_types_plain_scalars() {
        // `no` est une chaîne si le schéma attend une chaîne, jamais un booléen.
        let kv = KeyValue::from_node(
            map(vec![
                ("name", Node::plain("no")),
                ("value", Node::plain("yes")),
            ]),
            "x",
        )
        .unwrap();
        assert_eq!(kv.value.as_deref(), Some("yes"));
        let err = KeyValue::from_node(
            map(vec![
                ("name", Node::plain("a")),
                ("enabled", Node::plain("no")),
            ]),
            "headers[2]",
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            r#"format-invalid expected="boolean" field="headers[2].enabled""#
        );
    }

    #[test]
    fn reports_missing_fields_and_bad_enums() {
        let err = Request::from_node(map(vec![("format", Node::plain("1"))]), "").unwrap_err();
        assert_eq!(err.code, "format-missing-field");
        let err = Body::from_node(map(vec![("type", Node::plain("yaml"))]), "body").unwrap_err();
        assert_eq!(err.code, "format-invalid");
    }
}
