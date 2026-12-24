//! SOAP (plan 46) : options d'envoi, réponses, et services décrits par le WSDL
//! de la collection.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use uf_exec::{Header, RequestBody, ResolvedRequest, ResponseMeta};
pub use uf_model::collection::SoapRequest;
use uf_model::collection::{PasswordType, SoapOptions, SoapVersion};
use uf_model::{CoreError, ErrorArg};
use uf_script::TestResult;
use uf_soap::wsdl::{Operation, Version, Wsdl};
use uf_soap::{complete, envelope, mtom, security, wsdl, wssec, xml};
use uf_store::storage::Storage;

/// Durée de validité d'un `Timestamp`, en secondes.
const VALIDITY: i64 = 300;
/// Une pièce jointe est lue en mémoire avant l'envoi.
const MAX_ATTACHMENT: u64 = 64 * 1024 * 1024;

/// Options d'envoi d'une requête SOAP, appliquées une fois les variables rendues.
#[derive(Debug, Clone, PartialEq)]
pub struct SoapWire {
    pub version: SoapVersion,
    pub action: String,
    pub options: SoapOptions,
}

pub(crate) fn version(version: SoapVersion) -> Version {
    match version {
        SoapVersion::V11 => Version::V11,
        SoapVersion::V12 => Version::V12,
    }
}

impl SoapWire {
    pub(crate) fn of(request: &SoapRequest) -> Self {
        Self {
            version: request.soap_version,
            action: request.action.clone().unwrap_or_default(),
            options: request.soap.clone().unwrap_or_else(empty_options),
        }
    }

    /// Remplace les `{{variables}}` des options, y compris les chemins de
    /// certificats et les champs de l'assertion SAML.
    pub(crate) fn render(
        &mut self,
        render: &dyn Fn(&str) -> Result<String, CoreError>,
    ) -> Result<(), CoreError> {
        self.action = render(&self.action)?;
        if let Some(security) = &mut self.options.security {
            render_option(render, &mut security.username)?;
            render_option(render, &mut security.password)?;
            if let Some(signature) = &mut security.signature {
                signature.private_key = render(&signature.private_key)?;
                signature.certificate = render(&signature.certificate)?;
            }
            if let Some(encryption) = &mut security.encryption {
                encryption.certificate = render(&encryption.certificate)?;
            }
            if let Some(saml) = &mut security.saml {
                saml.issuer = render(&saml.issuer)?;
                saml.audience = render(&saml.audience)?;
                render_option(render, &mut saml.subject)?;
                render_option(render, &mut saml.recipient)?;
                render_option(render, &mut saml.name_id_format)?;
                for attribute in &mut saml.attributes {
                    attribute.name = render(&attribute.name)?;
                    attribute.value = render(&attribute.value)?;
                }
            }
        }
        if let Some(addressing) = &mut self.options.addressing {
            render_option(render, &mut addressing.action)?;
            render_option(render, &mut addressing.message_id)?;
            render_option(render, &mut addressing.to)?;
            render_option(render, &mut addressing.reply_to)?;
        }
        for attachment in &mut self.options.attachments {
            attachment.src = render(&attachment.src)?;
            render_option(render, &mut attachment.content_type)?;
        }
        Ok(())
    }

    /// Ajoute les headers SOAP à l'enveloppe, applique la sécurité avancée
    /// (SAML, chiffrement, signature), puis les pièces jointes.
    pub(crate) fn apply(
        &self,
        resolved: &mut ResolvedRequest,
        root: &Path,
    ) -> Result<(), CoreError> {
        let RequestBody::Bytes(bytes) = &mut resolved.body else {
            return Ok(());
        };
        // Un identifiant d'assertion ne doit jamais resservir : un destinataire qui
        // refuse les rejeux le mémorise.
        let saml_id = format!("_{}", uuid()?);
        let blocks = self.blocks(&resolved.url, &saml_id)?;
        let text = String::from_utf8_lossy(bytes).into_owned();
        let mut text = if blocks.is_empty() {
            text
        } else {
            envelope::add_headers(&text, &blocks)?
        };
        if let Some(security) = &self.options.security {
            text = self.secure(text, root, security, &saml_id)?;
        }
        *bytes = text.into_bytes();
        if self.options.attachments.is_empty() {
            return Ok(());
        }
        let mut attachments = Vec::new();
        for attachment in &self.options.attachments {
            let path = crate::request::collection_file(root, &attachment.src)?;
            let failed = |e: std::io::Error| {
                CoreError::new("io")
                    .arg("path", attachment.src.as_str())
                    .arg("message", e.to_string())
            };
            if std::fs::metadata(&path).map_err(failed)?.len() > MAX_ATTACHMENT {
                return Err(CoreError::new("soap-attachment-too-large")
                    .arg("path", attachment.src.as_str()));
            }
            attachments.push(mtom::Attachment {
                id: attachment.id.clone(),
                content_type: attachment
                    .content_type
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| "application/octet-stream".to_owned()),
                bytes: std::fs::read(&path).map_err(failed)?,
            });
        }
        let is_type = |header: &Header| header.name.eq_ignore_ascii_case("content-type");
        let kind = resolved
            .headers
            .iter()
            .find(|h| is_type(h))
            .map(|h| h.value.clone())
            .unwrap_or_default();
        let boundary = format!("ufetch-{}", crate::collections::new_id());
        let text = String::from_utf8_lossy(bytes).into_owned();
        let (content_type, body) =
            mtom::write(&text, &kind, &attachments, self.options.mtom, &boundary);
        resolved.headers.retain(|h| !is_type(h));
        resolved
            .headers
            .push(Header::new("Content-Type", content_type));
        resolved.body = RequestBody::Bytes(body);
        Ok(())
    }

    /// Signature, chiffrement et assertion SAML, dans cet ordre : chiffrement du
    /// Body, signature de l'assertion SAML, puis signature enveloppée du Body
    /// chiffré et du Timestamp. La signature porte sur ce qui est envoyé.
    fn secure(
        &self,
        mut text: String,
        root: &Path,
        security: &uf_model::collection::SoapSecurity,
        saml_id: &str,
    ) -> Result<String, CoreError> {
        let signing = security
            .signature
            .as_ref()
            .map(|signature| -> Result<_, CoreError> {
                Ok((
                    load_material(root, &signature.private_key)?,
                    load_material(root, &signature.certificate)?,
                    signature.algorithm,
                ))
            })
            .transpose()?;
        if let Some(saml) = &security.saml
            && saml.sign
        {
            let (private_key, certificate, algorithm) = signing
                .as_ref()
                .ok_or_else(|| CoreError::new("soap-security-saml-sign-key"))?;
            text = wssec::sign_saml_assertion(
                &text,
                saml_id,
                &wssec::SigningKey {
                    private_key_pem: private_key,
                    certificate_pem: certificate,
                    algorithm: signature_algorithm(*algorithm),
                },
            )?;
        }
        if let Some(encryption) = &security.encryption {
            let certificate = load_material(root, &encryption.certificate)?;
            text = wssec::encrypt_body(
                &text,
                &certificate,
                encryption_algorithm(encryption.algorithm),
            )?;
        }
        if let Some((private_key, certificate, algorithm)) = &signing {
            let timestamp = security
                .signature
                .as_ref()
                .is_some_and(|signature| signature.timestamp);
            text = wssec::sign_envelope(
                &text,
                &wssec::SigningKey {
                    private_key_pem: private_key,
                    certificate_pem: certificate,
                    algorithm: signature_algorithm(*algorithm),
                },
                timestamp,
            )?;
        }
        Ok(text)
    }

    fn blocks(&self, url: &str, saml_id: &str) -> Result<String, CoreError> {
        let mut out = String::new();
        if let Some(own) = &self.options.addressing {
            let fresh;
            let message_id = match own.message_id.as_deref() {
                Some("auto") => {
                    fresh = format!("urn:uuid:{}", uuid()?);
                    Some(fresh.as_str())
                }
                other => other,
            };
            out.push_str(&security::addressing(&security::Addressing {
                action: own.action.as_deref().or(Some(&self.action)),
                to: own.to.as_deref().or(Some(url)),
                message_id,
                reply_to: own.reply_to.as_deref(),
            }));
        }
        if let Some(own) = &self.options.security {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
            let created = uf_vars::dynamic::iso_timestamp(now);
            let expires = uf_vars::dynamic::iso_timestamp(now + VALIDITY);
            // La signature ajoute et signe un Timestamp si son option le demande.
            let wants_timestamp = own.timestamp
                || own
                    .signature
                    .as_ref()
                    .is_some_and(|signature| signature.timestamp);
            let has_username = own.username.is_some() || own.password.is_some();
            let nonce = uf_auth::random_bytes::<16>()?;
            let token = has_username.then(|| security::UsernameToken {
                username: own.username.as_deref().unwrap_or_default(),
                password: own.password.as_deref().unwrap_or_default(),
                digest: own.password_type == PasswordType::Digest,
                nonce: &nonce,
                created: &created,
                expires: wants_timestamp.then_some(expires.as_str()),
            });
            let mut extra = String::new();
            if let Some(saml) = &own.saml {
                let validity = i64::from(saml.validity_seconds.unwrap_or(300)).max(1);
                let not_on_or_after = uf_vars::dynamic::iso_timestamp(now + validity);
                let recipient = saml.recipient.as_deref().unwrap_or(url);
                let attributes: Vec<(String, String)> = saml
                    .attributes
                    .iter()
                    .map(|attribute| (attribute.name.clone(), attribute.value.clone()))
                    .collect();
                extra = wssec::saml_assertion(&wssec::SamlAssertion {
                    id: saml_id,
                    issuer: &saml.issuer,
                    audience: &saml.audience,
                    subject: saml.subject.as_deref(),
                    recipient: Some(recipient),
                    name_id_format: saml.name_id_format.as_deref(),
                    issue_instant: &created,
                    not_before: &created,
                    not_on_or_after: &not_on_or_after,
                    attributes: &attributes,
                });
            }
            out.push_str(&security::security_block(
                version(self.version),
                wants_timestamp.then_some((created.as_str(), expires.as_str())),
                token.as_ref(),
                &extra,
            ));
        }
        Ok(out)
    }
}

/// Un champ texte d'option peut être absent ; rendu seulement s'il est présent.
fn render_option(
    render: &dyn Fn(&str) -> Result<String, CoreError>,
    text: &mut Option<String>,
) -> Result<(), CoreError> {
    if let Some(value) = text {
        *value = render(value)?;
    }
    Ok(())
}

/// Lit une clé ou un certificat : PEM inline, ou chemin relatif à la collection.
fn load_material(root: &Path, value: &str) -> Result<String, CoreError> {
    if value.contains("-----BEGIN") {
        return Ok(value.to_owned());
    }
    let path = crate::request::collection_file(root, value)?;
    std::fs::read_to_string(&path).map_err(|e| {
        CoreError::new("soap-security-material")
            .arg("path", value)
            .arg("message", e.to_string())
    })
}

fn signature_algorithm(
    algorithm: uf_model::collection::SoapSignatureAlgorithm,
) -> wssec::SignatureAlgorithm {
    match algorithm {
        uf_model::collection::SoapSignatureAlgorithm::RsaSha256 => {
            wssec::SignatureAlgorithm::RsaSha256
        }
        uf_model::collection::SoapSignatureAlgorithm::RsaPssSha256 => {
            wssec::SignatureAlgorithm::RsaPssSha256
        }
    }
}

fn encryption_algorithm(
    algorithm: uf_model::collection::SoapEncryptionAlgorithm,
) -> wssec::EncryptionAlgorithm {
    match algorithm {
        uf_model::collection::SoapEncryptionAlgorithm::Aes256Gcm => {
            wssec::EncryptionAlgorithm::Aes256Gcm
        }
    }
}

fn uuid() -> Result<String, CoreError> {
    let mut bytes = uf_auth::random_bytes::<16>()?;
    bytes[6] = bytes[6] & 0x0F | 0x40;
    bytes[8] = bytes[8] & 0x3F | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

pub fn empty_options() -> SoapOptions {
    SoapOptions {
        service: None,
        port: None,
        operation: None,
        security: None,
        addressing: None,
        accept_fault: false,
        validate_response: false,
        mtom: false,
        attachments: Vec::new(),
        extra: uf_model::node::Map::new(),
    }
}

/// Réponse MTOM ramenée à son enveloppe. Une réponse dont une pièce n'est citée
/// nulle part (SwA) reste entière : la remplacer ferait perdre la pièce.
pub(crate) fn decode(content_type: &str, body: &[u8]) -> Option<Vec<u8>> {
    let parts = mtom::read(content_type, body)?;
    let root = xml::decode(&parts.first()?.bytes);
    let cited = |id: &str| {
        root.contains(&format!("cid:{id}"))
            || root.contains(&format!("cid:{}", id.replace('@', "%40")))
    };
    if !parts[1..].iter().all(|part| cited(&part.id)) {
        return None;
    }
    let text = mtom::envelope(content_type, body)?.ok()?;
    Some(text.into_bytes())
}

/// Texte XML d'une réponse, sorti de son `multipart/related` au besoin.
pub(crate) fn text(meta: &ResponseMeta, body: &[u8]) -> String {
    let kind = meta
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-type"))
        .map_or("", |h| h.value.as_str());
    match mtom::envelope(kind, body) {
        Some(Ok(text)) => text,
        _ => xml::decode(body),
    }
}

/// WSDL, version du port et opération qu'une requête désigne.
type Target = (Wsdl, Version, Operation);

/// Contrôle des réponses d'une requête SOAP.
#[derive(Debug, Clone)]
pub struct ResponseCheck {
    accept_fault: bool,
    /// Opération dont comparer la réponse, ou pourquoi elle manque.
    schema: Option<Result<Box<Target>, CoreError>>,
}

impl ResponseCheck {
    pub(crate) fn of(item: &uf_store::file::Item, storage: &dyn Storage) -> Option<Self> {
        let uf_store::file::Item::Soap(request) = item else {
            return None;
        };
        let options = request.soap.as_ref();
        let schema = options.is_some_and(|o| o.validate_response).then(|| {
            operation(storage, request)?
                .map(Box::new)
                .ok_or_else(|| CoreError::new("soap-operation-none"))
        });
        Some(Self {
            accept_fault: options.is_some_and(|o| o.accept_fault),
            schema,
        })
    }

    /// Une Fault fait échouer l'envoi, sauf si `acceptFault` l'admet ou si
    /// `expect.status` attend une erreur.
    pub(crate) fn run(
        &self,
        expect: Option<&uf_model::expect::Expect>,
        meta: &ResponseMeta,
        body: &[u8],
    ) -> Vec<TestResult> {
        const LIMIT: usize = 20;
        let test = |name: &str, error: Option<String>| TestResult {
            name: name.to_owned(),
            passed: error.is_none(),
            skipped: false,
            error,
            line: None,
        };
        let text = text(meta, body);
        let mut out = Vec::new();
        let expected =
            expect.is_some_and(|e| !e.status.is_empty() && e.status.iter().all(|s| *s >= 400));
        if !self.accept_fault
            && !expected
            && let Some(fault) = envelope::fault(&text)
        {
            let error = format!("{}: {}", fault.code, fault.reason);
            out.push(test("soap.fault", Some(error)));
        }
        if let Some(schema) = &self.schema {
            let issues = schema.as_ref().map_err(Clone::clone).and_then(|known| {
                let (wsdl, version, operation) = known.as_ref();
                envelope::validate_response(wsdl, *version, operation, &text)
            });
            let error = match issues {
                Err(error) => Some(error.to_string()),
                Ok(issues) if issues.is_empty() => None,
                Ok(issues) => Some(
                    issues
                        .iter()
                        .take(LIMIT)
                        .map(|issue| {
                            let (line, column) = xml::position(&text, issue.offset);
                            let args: Vec<String> =
                                issue.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
                            let (element, code) = (&issue.element, &issue.code);
                            format!("{line}:{column} {element}: {code} {}", args.join(", "))
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
            };
            out.push(test("soap.schema", error));
        }
        out
    }
}

/// Fault d'une réponse, pour l'interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapFault {
    pub code: String,
    pub subcode: Option<String>,
    pub reason: String,
    pub actor: Option<String>,
    pub detail: Option<String>,
}

/// Élément ou attribut d'une réponse XML, avec son XPath.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct XmlNode {
    pub depth: u32,
    pub name: String,
    pub path: String,
    pub text: Option<String>,
}

/// Lectures d'une réponse XML : Fault, texte réindenté, arbre et JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct XmlResponse {
    pub fault: Option<SoapFault>,
    pub pretty: String,
    pub nodes: Vec<XmlNode>,
    /// Il y a plus d'éléments que `nodes` n'en montre.
    pub truncated: bool,
    pub json: String,
}

/// Éléments montrés dans l'arbre d'une réponse.
const MAX_NODES: usize = 2000;

/// `None` si la réponse n'est pas du XML lisible.
pub fn response_xml(body: &[u8]) -> Option<XmlResponse> {
    let text = xml::decode(body);
    let root = xml::parse(&text).ok()?;
    let mut nodes = xml::nodes(&text, MAX_NODES + 1).ok()?;
    let truncated = nodes.len() > MAX_NODES;
    nodes.truncate(MAX_NODES);
    Some(XmlResponse {
        fault: envelope::fault(&text).map(|fault| SoapFault {
            code: fault.code,
            subcode: fault.subcode,
            reason: fault.reason,
            actor: fault.actor,
            detail: fault.detail,
        }),
        pretty: xml::format(&text).ok()?,
        nodes: nodes
            .into_iter()
            .map(|node| XmlNode {
                depth: node.depth,
                name: node.name,
                path: node.path,
                text: node.text,
            })
            .collect(),
        truncated,
        json: serde_json::to_string_pretty(&xml::to_json(&root)).ok()?,
    })
}

/// Services d'un WSDL de la collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapDescription {
    pub doc: Option<String>,
    pub services: Vec<SoapService>,
    /// Schémas cités et introuvables.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapService {
    pub name: String,
    pub doc: Option<String>,
    pub ports: Vec<SoapPort>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapPort {
    pub name: String,
    pub address: String,
    /// `1.1` ou `1.2`.
    pub version: String,
    pub operations: Vec<SoapOperation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapOperation {
    pub name: String,
    pub doc: Option<String>,
    pub action: String,
}

/// Lit un WSDL et ses schémas dans la collection.
pub fn read(storage: &dyn Storage, path: &str) -> Result<Wsdl, CoreError> {
    let path = wsdl::resolve("", path);
    wsdl::parse(&path, &|location| {
        // Une adresse distante n'est jamais lue ici : ce serait un envoi non demandé.
        if location.contains("://") {
            return None;
        }
        storage.read(location).ok().map(|bytes| xml::decode(&bytes))
    })
}

pub fn describe(storage: &dyn Storage, path: &str) -> Result<SoapDescription, CoreError> {
    let wsdl = read(storage, path)?;
    let services = wsdl.services.iter().map(|service| SoapService {
        name: service.name.clone(),
        doc: service.doc.clone(),
        ports: service
            .ports
            .iter()
            .map(|port| SoapPort {
                name: port.name.clone(),
                address: port.address.clone(),
                version: match port.version {
                    Version::V11 => "1.1".to_owned(),
                    Version::V12 => "1.2".to_owned(),
                },
                operations: port
                    .operations
                    .iter()
                    .map(|operation| SoapOperation {
                        name: operation.name.clone(),
                        doc: operation.doc.clone(),
                        action: operation.action.clone(),
                    })
                    .collect(),
            })
            .collect(),
    });
    Ok(SoapDescription {
        doc: wsdl.doc.clone(),
        services: services.collect(),
        missing: wsdl.missing.iter().cloned().collect(),
    })
}

/// WSDL et opération d'une requête ; `None` si elle n'en désigne pas.
fn operation(storage: &dyn Storage, request: &SoapRequest) -> Result<Option<Target>, CoreError> {
    let (Some(path), Some(options)) = (
        request.wsdl.as_deref().filter(|p| !p.trim().is_empty()),
        &request.soap,
    ) else {
        return Ok(None);
    };
    let Some(name) = options.operation.as_deref().filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let wsdl = read(storage, path)?;
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    let found = wsdl
        .operation(&text(&options.service), &text(&options.port), name)
        .map(|(port, operation)| (port.version, operation.clone()));
    let Some((version, operation)) = found else {
        return Err(CoreError::new("soap-operation-missing").arg("name", name));
    };
    Ok(Some((wsdl, version, operation)))
}

/// Enveloppe d'exemple de l'opération choisie.
pub fn generate(
    storage: &dyn Storage,
    request: &SoapRequest,
    optional: bool,
) -> Result<String, CoreError> {
    let (wsdl, _, operation) =
        operation(storage, request)?.ok_or_else(|| CoreError::new("soap-operation-none"))?;
    Ok(envelope::generate(
        &wsdl,
        version(request.soap_version),
        &operation,
        optional,
    ))
}

/// Requête vide guidée par le WSDL `path`.
pub fn request_of(path: &str) -> SoapRequest {
    SoapRequest {
        format: uf_model::collection::FORMAT,
        id: String::new(),
        name: String::new(),
        order: None,
        url: String::new(),
        wsdl: Some(path.to_owned()),
        soap_version: uf_model::collection::SoapVersion::V11,
        action: None,
        soap: None,
        headers: Vec::new(),
        envelope: String::new(),
        auth: None,
        scripts: None,
        settings: None,
        expect: None,
        docs: None,
        extra: uf_model::node::Map::new(),
    }
}

/// Enveloppe de l'opération choisie, remplie avec `values` (forme de
/// [`xml::to_json`]).
pub fn fill(
    storage: &dyn Storage,
    request: &SoapRequest,
    values: &serde_json::Value,
) -> Result<String, CoreError> {
    let (wsdl, _, operation) =
        operation(storage, request)?.ok_or_else(|| CoreError::new("soap-operation-none"))?;
    let version = version(request.soap_version);
    Ok(envelope::fill(&wsdl, version, &operation, values))
}

/// Écart entre l'enveloppe et le schéma, placé dans le texte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapDiagnostic {
    pub line: u32,
    pub column: u32,
    /// Élément concerné ; vide si le XML ne se lit pas.
    pub element: String,
    /// Clé `error-<code>`, avec `args`.
    pub code: String,
    pub args: BTreeMap<String, String>,
}

/// Diagnostics de l'enveloppe. Ils n'empêchent jamais l'envoi.
pub fn validate(
    storage: &dyn Storage,
    request: &SoapRequest,
) -> Result<Vec<SoapDiagnostic>, CoreError> {
    let text = &request.envelope;
    let unreadable = |error: CoreError| {
        let args: BTreeMap<String, String> = error
            .args
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    ErrorArg::Text(text) => text.clone(),
                    ErrorArg::Number(number) => number.to_string(),
                };
                (name.clone(), value)
            })
            .collect();
        let place = |name: &str| args.get(name).and_then(|v| v.parse().ok()).unwrap_or(1);
        vec![SoapDiagnostic {
            line: place("line"),
            column: place("column"),
            element: String::new(),
            code: error.code.clone(),
            args,
        }]
    };
    let Some((wsdl, _, operation)) = operation(storage, request)? else {
        return Ok(xml::parse(text).err().map(unreadable).unwrap_or_default());
    };
    let version = version(request.soap_version);
    Ok(match envelope::validate(&wsdl, version, &operation, text) {
        Err(error) => unreadable(error),
        Ok(issues) => issues
            .into_iter()
            .map(|issue| {
                let (line, column) = xml::position(text, issue.offset);
                SoapDiagnostic {
                    line,
                    column,
                    element: issue.element,
                    code: issue.code,
                    args: issue.args,
                }
            })
            .collect(),
    })
}

/// Réindente un document XML sans toucher à ses balises.
pub fn format(text: &str) -> Result<String, CoreError> {
    xml::format(text)
}

/// Élément proposé par l'éditeur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SoapHint {
    pub name: String,
    pub doc: Option<String>,
    pub children: Vec<String>,
    pub attributes: Vec<String>,
    pub values: Vec<String>,
}

/// Éléments de l'opération, avec les préfixes déclarés dans l'enveloppe.
pub fn hints(storage: &dyn Storage, request: &SoapRequest) -> Result<Vec<SoapHint>, CoreError> {
    let Some((wsdl, _, operation)) = operation(storage, request)? else {
        return Ok(Vec::new());
    };
    let root = xml::parse(&request.envelope).ok();
    let declared: Vec<(&str, &str)> = root.iter().flat_map(|r| r.namespaces()).collect();
    let name = |name: &xml::QName| {
        if name.ns.is_empty() {
            return Some(name.local.clone());
        }
        let (prefix, _) = declared.iter().find(|(_, ns)| *ns == name.ns)?;
        Some(if prefix.is_empty() {
            name.local.clone()
        } else {
            format!("{prefix}:{}", name.local)
        })
    };
    Ok(
        complete::hints(&wsdl, version(request.soap_version), &operation)
            .into_iter()
            .filter_map(|(element, hint)| {
                Some(SoapHint {
                    name: name(&element)?,
                    doc: hint.doc,
                    children: hint.children.iter().filter_map(name).collect(),
                    attributes: hint.attributes.into_iter().collect(),
                    values: hint.values,
                })
            })
            .collect(),
    )
}
