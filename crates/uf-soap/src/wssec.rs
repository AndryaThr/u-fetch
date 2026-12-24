//! WS-Security avancé (plan 46, lot P5) : XML-DSig, XML-Enc et SAML 2.0.
//!
//! Choix ciblé, sans xmlsec C : la canonisation exclusive (C14N 1.0 exc, sans
//! commentaires) est implémentée sur l'arbre de xml.rs pour le sous-ensemble
//! produit par u-fetch : UTF-8, aucun commentaire ni instruction de traitement.
//! Les algorithmes sont RSA-SHA256 ou RSA-PSS-SHA256, SHA-256, AES-256-GCM et
//! RSA-OAEP SHA-256. Les messages hors de ce sous-ensemble sont refusés.
//!
//! Le chiffrement suit XML-Enc : le contenu du Body devient un
//! xenc:EncryptedData (Type Content) dont la clé AES jetable est enveloppée dans
//! un xenc:EncryptedKey RSA-OAEP. Le CipherValue AES-GCM est
//! nonce (12 octets) || cryptogramme || marque (16 octets), en base64.
//!
//! Ordre d'application dans uf-core : chiffrement du Body, signature éventuelle
//! de l'assertion SAML, puis signature enveloppée du Body (et du Timestamp).
//! La signature porte donc sur le Body chiffré, comme il est envoyé.

use std::collections::BTreeMap;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::{PrivateKey, PublicKey};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use x509_parser::prelude::parse_x509_certificate;

use crate::envelope::{self, ENV11, ENV12};
use crate::security;
use crate::wsdl::Version;
use crate::xml::{self, Attribute, Child, Element};

pub const WSSE_NS: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd";
pub const WSU_NS: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd";
pub const DSIG_NS: &str = "http://www.w3.org/2000/09/xmldsig#";
pub const XENC_NS: &str = "http://www.w3.org/2001/04/xmlenc#";
pub const XENC11_NS: &str = "http://www.w3.org/2009/xmlenc11#";
pub const SAML_NS: &str = "urn:oasis:names:tc:SAML:2.0:assertion";

const C14N_EXC: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
const ENVELOPED: &str = "http://www.w3.org/2000/09/xmldsig#enveloped-signature";
const SHA256_URI: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
const RSA_SHA256_URI: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";
const RSA_PSS_SHA256_URI: &str = "http://www.w3.org/2007/05/xmldsig-more#sha256-rsa-MGF1";
const AES256_GCM_URI: &str = "http://www.w3.org/2009/xmlenc11#aes256-gcm";
const RSA_OAEP_URI: &str = "http://www.w3.org/2009/xmlenc11#rsa-oaep";
const MGF1_SHA256_URI: &str = "http://www.w3.org/2009/xmlenc11#mgf1sha256";
const X509V3_URI: &str =
    "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-x509-token-profile-1.0#X509v3";
const BASE64_URI: &str = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary";
const THUMBPRINT_URI: &str =
    "http://docs.oasis-open.org/wss/oasis-wss-soap-message-security-1.1#ThumbprintSHA1";
const ENCRYPTED_KEY_URI: &str =
    "http://docs.oasis-open.org/wss/oasis-wss-soap-message-security-1.1#EncryptedKey";
const WSSE11_NS: &str = "http://docs.oasis-open.org/wss/oasis-wss-wssecurity-secext-1.1.xsd";
const ENCRYPTED_CONTENT: &str = "http://www.w3.org/2001/04/xmlenc#Content";

/// Algorithme de signature XML-DSig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    /// RSA-SHA256 avec remplissage PKCS#1 v1.5.
    RsaSha256,
    /// RSA-PSS avec SHA-256 et un sel de 32 octets.
    RsaPssSha256,
}

impl SignatureAlgorithm {
    fn method(self) -> &'static str {
        match self {
            Self::RsaSha256 => RSA_SHA256_URI,
            Self::RsaPssSha256 => RSA_PSS_SHA256_URI,
        }
    }
}

/// Algorithme de chiffrement XML-Enc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionAlgorithm {
    /// AES-256-GCM, nonce de 12 octets et marque de 16 octets.
    Aes256Gcm,
}

/// Clé, certificat et algorithme d'une signature XML-DSig.
#[derive(Debug, Clone, Copy)]
pub struct SigningKey<'a> {
    pub private_key_pem: &'a str,
    pub certificate_pem: &'a str,
    pub algorithm: SignatureAlgorithm,
}

/// Assertion SAML 2.0 à placer dans wsse:Security. Les instants sont en UTC.
#[derive(Debug, Clone, Copy)]
pub struct SamlAssertion<'a> {
    pub id: &'a str,
    pub issuer: &'a str,
    pub audience: &'a str,
    pub subject: Option<&'a str>,
    pub recipient: Option<&'a str>,
    pub name_id_format: Option<&'a str>,
    pub issue_instant: &'a str,
    pub not_before: &'a str,
    pub not_on_or_after: &'a str,
    pub attributes: &'a [(String, String)],
}

fn error(code: &str, message: impl Into<String>) -> CoreError {
    CoreError::new(code).arg("message", message.into())
}

/// Texte d'un noeud pour la canonisation : &, <, > et CR sont remplacés.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
    out
}

/// Valeur d'attribut pour la canonisation : &, <, ", tabulation, LF et CR.
fn escape_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
    out
}

/// Canonisation exclusive (C14N 1.0 exc, sans commentaires) d'un élément.
/// `enveloped` est la ds:Signature à retirer (transformation enveloped-signature) :
/// celle qui porte la référence, et aucune autre.
pub fn canonical_exclusive(element: &Element, enveloped: Option<&Element>) -> String {
    let mut out = String::new();
    write_canonical(
        element,
        &BTreeMap::new(),
        enveloped.map(|signature| signature.start),
        &mut out,
    );
    out
}

fn write_canonical(
    element: &Element,
    inherited: &BTreeMap<String, String>,
    skip: Option<(usize, usize)>,
    out: &mut String,
) {
    if skip == Some(element.start) {
        return;
    }
    let mut visible: BTreeMap<&str, &str> = BTreeMap::new();
    if element.prefix.is_empty() {
        if !element.name.ns.is_empty() || inherited.get("").is_some_and(|ns| !ns.is_empty()) {
            visible.insert("", &element.name.ns);
        }
    } else if element.prefix != "xml" {
        visible.insert(&element.prefix, &element.name.ns);
    }
    let mut attributes: Vec<&Attribute> = element.attributes.iter().collect();
    attributes.sort_by_key(|a| (a.name.ns.as_str(), a.name.local.as_str()));
    for attribute in &attributes {
        if !attribute.prefix.is_empty() && attribute.prefix != "xml" {
            visible.insert(&attribute.prefix, &attribute.name.ns);
        }
    }
    let name = qualified(&element.prefix, &element.name.local);
    out.push('<');
    out.push_str(&name);
    let mut next = inherited.clone();
    for (prefix, ns) in visible {
        if inherited.get(prefix).map(String::as_str) != Some(ns) {
            out.push_str(if prefix.is_empty() {
                " xmlns"
            } else {
                " xmlns:"
            });
            out.push_str(prefix);
            out.push_str("=\"");
            out.push_str(&escape_attr(ns));
            out.push('"');
            next.insert(prefix.to_owned(), ns.to_owned());
        }
    }
    for attribute in attributes {
        out.push(' ');
        out.push_str(&qualified(&attribute.prefix, &attribute.name.local));
        out.push_str("=\"");
        out.push_str(&escape_attr(&attribute.value));
        out.push('"');
    }
    out.push('>');
    for child in &element.children {
        match child {
            Child::Text(text) => out.push_str(&escape_text(text)),
            Child::Element(child) => write_canonical(child, &next, skip, out),
        }
    }
    out.push_str("</");
    out.push_str(&name);
    out.push('>');
}

fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_owned()
    } else {
        format!("{prefix}:{local}")
    }
}

fn digest_of(element: &Element, enveloped: Option<&Element>) -> String {
    STANDARD.encode(Sha256::digest(
        canonical_exclusive(element, enveloped).as_bytes(),
    ))
}

/// Premier descendant (ou l'élément lui-même) dont le nom qualifié est donné.
fn first_descendant<'a>(element: &'a Element, ns: &str, local: &str) -> Option<&'a Element> {
    if element.name.ns == ns && element.name.local == local {
        return Some(element);
    }
    element
        .elements()
        .find_map(|child| first_descendant(child, ns, local))
}

fn all_descendants<'a>(element: &'a Element, ns: &str, local: &str, out: &mut Vec<&'a Element>) {
    if element.name.ns == ns && element.name.local == local {
        out.push(element);
    }
    for child in element.elements() {
        all_descendants(child, ns, local, out);
    }
}

fn by_id<'a>(element: &'a Element, id: &str) -> Option<&'a Element> {
    if element
        .attributes
        .iter()
        .any(|a| matches!(a.name.local.as_str(), "Id" | "ID" | "id") && a.value == id)
    {
        return Some(element);
    }
    element.elements().find_map(|child| by_id(child, id))
}

fn body_of(root: &Element) -> Option<&Element> {
    if root.name.ns != ENV11 && root.name.ns != ENV12 {
        return None;
    }
    root.child(&root.name.ns, "Body")
}

fn security_of(root: &Element) -> Option<&Element> {
    first_descendant(root, WSSE_NS, "Security")
}

/// Ajoute une espace et des attributs avant le > (ou />) de la balise ouvrante.
fn add_attributes(text: &str, element: &Element, extra: &str) -> String {
    let opening = &text[element.start.0..element.start.1];
    let Some(close) = opening.rfind("/>").or_else(|| opening.rfind('>')) else {
        return text.to_owned();
    };
    let at = element.start.0 + close;
    let mut out = String::with_capacity(text.len() + extra.len() + 1);
    out.push_str(&text[..at]);
    if !extra.is_empty() {
        out.push(' ');
        out.push_str(extra);
    }
    out.push_str(&text[at..]);
    out
}

/// Pose wsu:Id sur l'élément (ou reprend celui déjà écrit). Renvoie le texte
/// modifié et l'identifiant ; None si l'élément est absent.
fn add_wsu_id(
    text: &str,
    ns: &str,
    local: &str,
    default_id: &str,
) -> Result<Option<(String, String)>, CoreError> {
    let root = xml::parse(text)?;
    let Some(element) = first_descendant(&root, ns, local) else {
        return Ok(None);
    };
    if let Some(id) = element.attr_ns(WSU_NS, "Id") {
        return Ok(Some((text.to_owned(), id.to_owned())));
    }
    let has_wsu = element.namespaces().any(|(prefix, _)| prefix == "wsu");
    let mut attributes = String::new();
    if !has_wsu {
        attributes.push_str(&format!("xmlns:wsu=\"{WSU_NS}\" "));
    }
    attributes.push_str(&format!("wsu:Id=\"{default_id}\""));
    Ok(Some((
        add_attributes(text, element, &attributes),
        default_id.to_owned(),
    )))
}

/// Référence signée. Seule une signature placée dans l'élément signé (SAML)
/// demande enveloped-signature : le profil WS-I Basic Security l'exclut ailleurs.
fn reference(uri_id: &str, digest: &str, enveloped: bool) -> String {
    let transform = if enveloped {
        format!("<ds:Transform Algorithm=\"{ENVELOPED}\"/>")
    } else {
        String::new()
    };
    format!(
        "<ds:Reference URI=\"#{uri_id}\"><ds:Transforms>{transform}<ds:Transform Algorithm=\"{C14N_EXC}\"/></ds:Transforms><ds:DigestMethod Algorithm=\"{SHA256_URI}\"/><ds:DigestValue>{digest}</ds:DigestValue></ds:Reference>"
    )
}

fn signed_info(references: &str, algorithm: SignatureAlgorithm) -> String {
    format!(
        "<ds:SignedInfo xmlns:ds=\"{DSIG_NS}\"><ds:CanonicalizationMethod Algorithm=\"{C14N_EXC}\"/><ds:SignatureMethod Algorithm=\"{}\"/>{references}</ds:SignedInfo>",
        algorithm.method()
    )
}

fn sign_bytes(
    key: &PrivateKey,
    algorithm: SignatureAlgorithm,
    data: &[u8],
) -> Result<Vec<u8>, CoreError> {
    match algorithm {
        SignatureAlgorithm::RsaSha256 => key
            .sign(
                Pkcs1v15Sign::new::<rsa::sha2::Sha256>(),
                &Sha256::digest(data),
            )
            .map_err(|e| error("soap-security-sign", e.to_string())),
        SignatureAlgorithm::RsaPssSha256 => key
            .pss_sign::<rsa::sha2::Sha256>(data)
            .map_err(|e| error("soap-security-sign", e.to_string())),
    }
}

fn signature_block(signed_info: &str, signature: &[u8], key_info: &str, id: &str) -> String {
    format!(
        "<ds:Signature xmlns:ds=\"{DSIG_NS}\" Id=\"{id}\">{signed_info}<ds:SignatureValue>{}</ds:SignatureValue><ds:KeyInfo>{key_info}</ds:KeyInfo></ds:Signature>",
        STANDARD.encode(signature)
    )
}

fn parse_private_key(pem: &str) -> Result<PrivateKey, CoreError> {
    PrivateKey::from_pkcs8_pem(pem)
        .or_else(|_| PrivateKey::from_pkcs1_pem(pem))
        .map_err(|e| error("soap-security-key-invalid", e.to_string()))
}

fn pem_der(pem: &str, label: &str) -> Result<Vec<u8>, CoreError> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let Some(start) = pem.find(&begin).map(|at| at + begin.len()) else {
        return Err(error("soap-security-certificate-invalid", "no PEM block"));
    };
    let Some(stop) = pem[start..].find(&end).map(|at| start + at) else {
        return Err(error(
            "soap-security-certificate-invalid",
            "unterminated PEM block",
        ));
    };
    let body: String = pem[start..stop]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    STANDARD
        .decode(body.as_bytes())
        .map_err(|e| error("soap-security-certificate-invalid", e.to_string()))
}

fn certificate_der(pem: &str) -> Result<Vec<u8>, CoreError> {
    pem_der(pem, "CERTIFICATE")
}

fn certificate_public_key(der: &[u8]) -> Result<PublicKey, CoreError> {
    let (_, certificate) = parse_x509_certificate(der)
        .map_err(|e| error("soap-security-certificate-invalid", e.to_string()))?;
    PublicKey::from_public_key_der(certificate.public_key().raw)
        .map_err(|e| error("soap-security-certificate-invalid", e.to_string()))
}

/// Signature enveloppée du Body et, si sign_timestamp, du Timestamp présent.
/// Le Body reçoit un wsu:Id (Body-1 par défaut) s'il n'en a pas.
pub fn sign_envelope(
    text: &str,
    key: &SigningKey<'_>,
    sign_timestamp: bool,
) -> Result<String, CoreError> {
    let private = parse_private_key(key.private_key_pem)?;
    let cert_der = certificate_der(key.certificate_pem)?;
    let (mut text, body_id) = add_wsu_id(text, ENV11, "Body", "Body-1")?
        .or_else(|| add_wsu_id(text, ENV12, "Body", "Body-1").ok().flatten())
        .ok_or_else(|| error("soap-security-sign", "no Body in the envelope"))?;
    let mut timestamp_id: Option<String> = None;
    if sign_timestamp && let Some((updated, id)) = add_wsu_id(&text, WSU_NS, "Timestamp", "TS-1")? {
        text = updated;
        timestamp_id = Some(id);
    }
    let root = xml::parse(&text)?;
    let body =
        body_of(&root).ok_or_else(|| error("soap-security-sign", "no Body in the envelope"))?;
    let mut references = reference(&body_id, &digest_of(body, None), false);
    if let Some(id) = &timestamp_id {
        let timestamp =
            by_id(&root, id).ok_or_else(|| error("soap-security-sign", "no Timestamp"))?;
        references.push_str(&reference(id, &digest_of(timestamp, None), false));
    }
    let info = signed_info(&references, key.algorithm);
    let parsed = xml::parse(&info)?;
    let canonical = canonical_exclusive(&parsed, None);
    let signature = sign_bytes(&private, key.algorithm, canonical.as_bytes())?;
    // Le certificat est un jeton de l'en-tête, visé par la signature (profil X.509).
    let token = STANDARD.encode(&cert_der);
    let key_info = format!(
        "<wsse:SecurityTokenReference xmlns:wsse=\"{WSSE_NS}\"><wsse:Reference URI=\"#X509-1\" ValueType=\"{X509V3_URI}\"/></wsse:SecurityTokenReference>"
    );
    let block = format!(
        "<wsse:BinarySecurityToken xmlns:wsse=\"{WSSE_NS}\" xmlns:wsu=\"{WSU_NS}\" wsu:Id=\"X509-1\" EncodingType=\"{BASE64_URI}\" ValueType=\"{X509V3_URI}\">{token}</wsse:BinarySecurityToken>{}",
        signature_block(&info, &signature, &key_info, "Sig-1")
    );
    let security =
        security_of(&root).ok_or_else(|| error("soap-security-sign", "no wsse:Security header"))?;
    Ok(prepend(&text, security, &block))
}

/// Place un bloc en tête d'un élément. Dans wsse:Security, le dernier traitement
/// appliqué vient en premier : c'est l'ordre de lecture du destinataire.
fn prepend(text: &str, element: &Element, block: &str) -> String {
    if text[element.start.0..element.start.1].ends_with("/>") {
        return xml::set_content(text, element, block);
    }
    let (before, after) = text.split_at(element.start.1);
    format!("{before}{block}{after}")
}

/// Signature enveloppée d'une assertion SAML, insérée après saml:Issuer.
pub fn sign_saml_assertion(
    text: &str,
    assertion_id: &str,
    key: &SigningKey<'_>,
) -> Result<String, CoreError> {
    let private = parse_private_key(key.private_key_pem)?;
    let cert_der = certificate_der(key.certificate_pem)?;
    let root = xml::parse(text)?;
    let assertion = by_id(&root, assertion_id)
        .filter(|element| element.name.ns == SAML_NS && element.name.local == "Assertion")
        .or_else(|| first_descendant(&root, SAML_NS, "Assertion"))
        .ok_or_else(|| error("soap-security-sign", "no SAML assertion"))?;
    let info = signed_info(
        &reference(assertion_id, &digest_of(assertion, None), true),
        key.algorithm,
    );
    let parsed = xml::parse(&info)?;
    let canonical = canonical_exclusive(&parsed, None);
    let signature = sign_bytes(&private, key.algorithm, canonical.as_bytes())?;
    let key_info = format!(
        "<ds:X509Data><ds:X509Certificate>{}</ds:X509Certificate></ds:X509Data>",
        STANDARD.encode(&cert_der)
    );
    let block = signature_block(&info, &signature, &key_info, "Sig-SAML-1");
    let after = assertion
        .child(SAML_NS, "Issuer")
        .map_or(assertion.start.1, |issuer| issuer.end);
    let mut out = String::with_capacity(text.len() + block.len());
    out.push_str(&text[..after]);
    out.push_str(&block);
    out.push_str(&text[after..]);
    Ok(out)
}

fn getrandom_bytes<const N: usize>() -> Result<[u8; N], CoreError> {
    let mut bytes = [0u8; N];
    getrandom::getrandom(&mut bytes).map_err(|e| error("soap-security-encrypt", e.to_string()))?;
    Ok(bytes)
}

/// Chiffre le contenu du Body en XML-Enc : AES-256-GCM, clé AES enveloppée
/// par RSA-OAEP SHA-256 avec le certificat X.509 donné.
pub fn encrypt_body(
    text: &str,
    certificate_pem: &str,
    _algorithm: EncryptionAlgorithm,
) -> Result<String, CoreError> {
    let cert_der = certificate_der(certificate_pem)?;
    let public = certificate_public_key(&cert_der)?;
    let root = xml::parse(text)?;
    let body =
        body_of(&root).ok_or_else(|| error("soap-security-encrypt", "no Body in the envelope"))?;
    if body
        .elements()
        .any(|child| child.name.ns == XENC_NS && child.name.local == "EncryptedData")
    {
        return Err(error(
            "soap-security-encrypt",
            "the Body is already encrypted",
        ));
    }
    let inner = {
        let raw = &text[body.start.0..body.start.1];
        if raw.trim_end().ends_with("/>") {
            String::new()
        } else {
            let closing = text[..body.end]
                .rfind("</")
                .ok_or_else(|| error("soap-security-encrypt", "unterminated Body"))?;
            text[body.start.1..closing].to_owned()
        }
    };
    let symmetric = getrandom_bytes::<32>()?;
    let nonce = getrandom_bytes::<12>()?;
    let cipher = Aes256Gcm::new_from_slice(&symmetric)
        .map_err(|e| error("soap-security-encrypt", e.to_string()))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), inner.as_bytes())
        .map_err(|e| error("soap-security-encrypt", e.to_string()))?;
    let encrypted_key = public
        .oaep_encrypt::<rsa::sha2::Sha256>(&symmetric)
        .map_err(|e| error("soap-security-encrypt", e.to_string()))?;
    let mut blob = Vec::with_capacity(12 + ciphertext.len());
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ciphertext);
    let thumbprint = STANDARD.encode(Sha1::digest(&cert_der));
    let key_block = format!(
        "<xenc:EncryptedKey xmlns:xenc=\"{XENC_NS}\" xmlns:ds=\"{DSIG_NS}\" Id=\"EK-1\"><xenc:EncryptionMethod Algorithm=\"{RSA_OAEP_URI}\"><ds:DigestMethod Algorithm=\"{SHA256_URI}\"/><xenc11:MGF xmlns:xenc11=\"{XENC11_NS}\" Algorithm=\"{MGF1_SHA256_URI}\"/></xenc:EncryptionMethod><ds:KeyInfo><wsse:SecurityTokenReference xmlns:wsse=\"{WSSE_NS}\"><wsse:KeyIdentifier EncodingType=\"{BASE64_URI}\" ValueType=\"{THUMBPRINT_URI}\">{thumbprint}</wsse:KeyIdentifier></wsse:SecurityTokenReference></ds:KeyInfo><xenc:CipherData><xenc:CipherValue>{}</xenc:CipherValue></xenc:CipherData><xenc:ReferenceList><xenc:DataReference URI=\"#ED-1\"/></xenc:ReferenceList></xenc:EncryptedKey>",
        STANDARD.encode(&encrypted_key)
    );
    let encrypted_data = format!(
        "<xenc:EncryptedData xmlns:xenc=\"{XENC_NS}\" Id=\"ED-1\" Type=\"{ENCRYPTED_CONTENT}\"><xenc:EncryptionMethod Algorithm=\"{AES256_GCM_URI}\"/><ds:KeyInfo xmlns:ds=\"{DSIG_NS}\"><wsse:SecurityTokenReference xmlns:wsse=\"{WSSE_NS}\" xmlns:wsse11=\"{WSSE11_NS}\" wsse11:TokenType=\"{ENCRYPTED_KEY_URI}\"><wsse:Reference URI=\"#EK-1\"/></wsse:SecurityTokenReference></ds:KeyInfo><xenc:CipherData><xenc:CipherValue>{}</xenc:CipherValue></xenc:CipherData></xenc:EncryptedData>",
        STANDARD.encode(&blob)
    );
    let text = xml::set_content(text, body, &encrypted_data);
    // La clé va dans wsse:Security, où le destinataire la cherche.
    let root = xml::parse(&text)?;
    if let Some(security) = security_of(&root) {
        return Ok(prepend(&text, security, &key_block));
    }
    let version = if root.name.ns == ENV12 {
        Version::V12
    } else {
        Version::V11
    };
    envelope::add_headers(
        &text,
        &security::security_block(version, None, None, &key_block),
    )
}

/// Déchiffre le xenc:EncryptedData du Body et remet son contenu en place.
/// Sert aux tests et à un futur traitement des réponses chiffrées.
pub fn decrypt_body(text: &str, private_key_pem: &str) -> Result<String, CoreError> {
    let private = parse_private_key(private_key_pem)?;
    let root = xml::parse(text)?;
    let body =
        body_of(&root).ok_or_else(|| error("soap-security-decrypt", "no Body in the envelope"))?;
    let encrypted = body
        .elements()
        .find(|child| child.name.ns == XENC_NS && child.name.local == "EncryptedData")
        .ok_or_else(|| error("soap-security-decrypt", "no EncryptedData"))?;
    let method = encrypted
        .child(XENC_NS, "EncryptionMethod")
        .and_then(|element| element.attr("Algorithm"))
        .unwrap_or_default();
    if method != AES256_GCM_URI {
        return Err(error(
            "soap-security-decrypt",
            format!("unsupported encryption algorithm: {method}"),
        ));
    }
    let cipher_value = encrypted
        .child(XENC_NS, "CipherData")
        .and_then(|element| element.child(XENC_NS, "CipherValue"))
        .map(|element| element.text())
        .ok_or_else(|| error("soap-security-decrypt", "no CipherValue"))?;
    let blob = STANDARD
        .decode(cipher_value.trim().as_bytes())
        .map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    if blob.len() < 12 + 16 {
        return Err(error("soap-security-decrypt", "CipherValue is too short"));
    }
    let encrypted_key = security_of(&root)
        .and_then(|element| element.child(XENC_NS, "EncryptedKey"))
        .ok_or_else(|| error("soap-security-decrypt", "no EncryptedKey"))?;
    let key_method = encrypted_key
        .child(XENC_NS, "EncryptionMethod")
        .and_then(|element| element.attr("Algorithm"))
        .unwrap_or_default();
    if key_method != RSA_OAEP_URI {
        return Err(error(
            "soap-security-decrypt",
            format!("unsupported key algorithm: {key_method}"),
        ));
    }
    let wrapped = encrypted_key
        .child(XENC_NS, "CipherData")
        .and_then(|element| element.child(XENC_NS, "CipherValue"))
        .map(|element| element.text())
        .ok_or_else(|| error("soap-security-decrypt", "no CipherValue in EncryptedKey"))?;
    let wrapped = STANDARD
        .decode(wrapped.trim().as_bytes())
        .map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    let symmetric = private
        .oaep_decrypt::<rsa::sha2::Sha256>(&wrapped)
        .map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    let cipher = Aes256Gcm::new_from_slice(&symmetric)
        .map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    let (nonce, rest) = blob.split_at(12);
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce), rest)
        .map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    let inner =
        String::from_utf8(plaintext).map_err(|e| error("soap-security-decrypt", e.to_string()))?;
    Ok(xml::set_content(text, body, &inner))
}

/// Vérifie toutes les signatures ds:Signature du document (enveloppe et
/// assertion SAML), leurs références et leurs condensats. Renvoie leur nombre.
pub fn verify_signatures(text: &str) -> Result<usize, CoreError> {
    let root = xml::parse(text)?;
    let mut signatures = Vec::new();
    all_descendants(&root, DSIG_NS, "Signature", &mut signatures);
    for signature in &signatures {
        verify_one(&root, signature)?;
    }
    Ok(signatures.len())
}

fn verify_one(root: &Element, signature: &Element) -> Result<(), CoreError> {
    let signed_info = signature
        .child(DSIG_NS, "SignedInfo")
        .ok_or_else(|| error("soap-security-verify", "no SignedInfo"))?;
    let canonicalization = signed_info
        .child(DSIG_NS, "CanonicalizationMethod")
        .and_then(|element| element.attr("Algorithm"))
        .unwrap_or_default();
    if canonicalization != C14N_EXC {
        return Err(error(
            "soap-security-verify",
            format!("unsupported canonicalization: {canonicalization}"),
        ));
    }
    let method = signed_info
        .child(DSIG_NS, "SignatureMethod")
        .and_then(|element| element.attr("Algorithm"))
        .unwrap_or_default();
    let signature_value = signature
        .child(DSIG_NS, "SignatureValue")
        .map(|element| element.text())
        .ok_or_else(|| error("soap-security-verify", "no SignatureValue"))?;
    let signature_value = STANDARD
        .decode(signature_value.trim().as_bytes())
        .map_err(|e| error("soap-security-verify", e.to_string()))?;
    let certificate_b64 = first_descendant(signature, DSIG_NS, "X509Certificate")
        .or_else(|| {
            let uri = first_descendant(signature, WSSE_NS, "Reference")?.attr("URI")?;
            by_id(root, uri.strip_prefix('#')?)
                .filter(|token| token.is(WSSE_NS, "BinarySecurityToken"))
        })
        .map(|element| element.text())
        .ok_or_else(|| error("soap-security-verify", "no X.509 certificate"))?;
    let certificate = STANDARD
        .decode(certificate_b64.trim().as_bytes())
        .map_err(|e| error("soap-security-verify", e.to_string()))?;
    let public = certificate_public_key(&certificate)?;
    let canonical = canonical_exclusive(signed_info, None);
    let valid = match method {
        RSA_SHA256_URI => public
            .verify(
                Pkcs1v15Sign::new::<rsa::sha2::Sha256>(),
                &Sha256::digest(canonical.as_bytes()),
                &signature_value,
            )
            .is_ok(),
        RSA_PSS_SHA256_URI => public
            .pss_verify::<rsa::sha2::Sha256>(canonical.as_bytes(), &signature_value)
            .is_ok(),
        other => {
            return Err(error(
                "soap-security-verify",
                format!("unsupported signature algorithm: {other}"),
            ));
        }
    };
    if !valid {
        return Err(error(
            "soap-security-verify",
            "SignatureValue does not match SignedInfo",
        ));
    }
    let mut references = Vec::new();
    for child in signed_info.elements() {
        if child.name.ns == DSIG_NS && child.name.local == "Reference" {
            references.push(child);
        }
    }
    if references.is_empty() {
        return Err(error("soap-security-verify", "SignedInfo has no reference"));
    }
    for reference in references {
        verify_reference(root, signature, reference)?;
    }
    Ok(())
}

fn verify_reference(
    root: &Element,
    signature: &Element,
    reference: &Element,
) -> Result<(), CoreError> {
    let uri = reference.attr("URI").unwrap_or_default();
    let Some(id) = uri.strip_prefix('#') else {
        return Err(error(
            "soap-security-verify",
            format!("reference without a local id: {uri}"),
        ));
    };
    let mut enveloped = None;
    if let Some(transforms) = reference.child(DSIG_NS, "Transforms") {
        for transform in transforms.elements() {
            match transform.attr("Algorithm").unwrap_or_default() {
                ENVELOPED => enveloped = Some(signature),
                C14N_EXC => {}
                other => {
                    return Err(error(
                        "soap-security-verify",
                        format!("unsupported transform: {other}"),
                    ));
                }
            }
        }
    }
    let digest_method = reference
        .child(DSIG_NS, "DigestMethod")
        .and_then(|element| element.attr("Algorithm"))
        .unwrap_or_default();
    if digest_method != SHA256_URI {
        return Err(error(
            "soap-security-verify",
            format!("unsupported digest: {digest_method}"),
        ));
    }
    let expected = reference
        .child(DSIG_NS, "DigestValue")
        .map(|element| element.text())
        .ok_or_else(|| error("soap-security-verify", "no DigestValue"))?;
    let target = by_id(root, id)
        .ok_or_else(|| error("soap-security-verify", format!("element {id} not found")))?;
    if digest_of(target, enveloped) != expected.trim() {
        return Err(error(
            "soap-security-verify",
            format!("digest mismatch for #{id}"),
        ));
    }
    Ok(())
}

/// Construit une assertion SAML 2.0. Le subject absent omet saml:Subject ;
/// le destinataire absent omet Recipient. Les valeurs sont échappées.
pub fn saml_assertion(assertion: &SamlAssertion<'_>) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "<saml:Assertion xmlns:saml=\"{SAML_NS}\" ID=\"{}\" Version=\"2.0\" IssueInstant=\"{}\"><saml:Issuer>{}</saml:Issuer>",
        xml::escape(assertion.id),
        xml::escape(assertion.issue_instant),
        xml::escape(assertion.issuer)
    ));
    if let Some(subject) = assertion.subject {
        let format = assertion
            .name_id_format
            .unwrap_or("urn:oasis:names:tc:SAML:1.1:nameid-format:unspecified");
        out.push_str(&format!(
            "<saml:Subject><saml:NameID Format=\"{}\">{}</saml:NameID>",
            xml::escape(format),
            xml::escape(subject)
        ));
        if let Some(recipient) = assertion.recipient {
            out.push_str(&format!(
                "<saml:SubjectConfirmation Method=\"urn:oasis:names:tc:SAML:2.0:cm:bearer\"><saml:SubjectConfirmationData NotOnOrAfter=\"{}\" Recipient=\"{}\"/></saml:SubjectConfirmation>",
                xml::escape(assertion.not_on_or_after),
                xml::escape(recipient)
            ));
        }
        out.push_str("</saml:Subject>");
    }
    out.push_str(&format!(
        "<saml:Conditions NotBefore=\"{}\" NotOnOrAfter=\"{}\"><saml:AudienceRestriction><saml:Audience>{}</saml:Audience></saml:AudienceRestriction></saml:Conditions>",
        xml::escape(assertion.not_before),
        xml::escape(assertion.not_on_or_after),
        xml::escape(assertion.audience)
    ));
    if !assertion.attributes.is_empty() {
        out.push_str("<saml:AttributeStatement>");
        for (name, value) in assertion.attributes {
            out.push_str(&format!(
                "<saml:Attribute Name=\"{}\"><saml:AttributeValue>{}</saml:AttributeValue></saml:Attribute>",
                xml::escape(name),
                xml::escape(value)
            ));
        }
        out.push_str("</saml:AttributeStatement>");
    }
    out.push_str("</saml:Assertion>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT_KEY: &str = include_str!("../../../tests/server/certs/client.key");
    const CLIENT_CERT: &str = include_str!("../../../tests/server/certs/client.crt");
    const SERVER_CERT: &str = include_str!("../../../tests/server/certs/server.crt");
    const SERVER_KEY: &str = include_str!("../../../tests/server/certs/server.key");

    fn envelope() -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"{ENV11}\" xmlns:c=\"urn:catalog\"><s:Header><wsse:Security xmlns:wsse=\"{WSSE_NS}\" xmlns:wsu=\"{WSU_NS}\"><wsu:Timestamp wsu:Id=\"TS-1\"><wsu:Created>2026-01-15T09:30:00Z</wsu:Created><wsu:Expires>2026-01-15T09:35:00Z</wsu:Expires></wsu:Timestamp></wsse:Security></s:Header><s:Body><c:GetProductRequest><c:id>7</c:id></c:GetProductRequest></s:Body></s:Envelope>"
        )
    }

    fn key(algorithm: SignatureAlgorithm) -> SigningKey<'static> {
        SigningKey {
            private_key_pem: CLIENT_KEY,
            certificate_pem: CLIENT_CERT,
            algorithm,
        }
    }

    #[test]
    fn canonicalizes_attributes_and_namespaces() {
        let text = "<a:r xmlns:a=\"urn:a\" xmlns:b=\"urn:b\" b:k=\"2\" k=\"1\" a:z=\"3\"><b:x> &amp; </b:x></a:r>";
        let root = xml::parse(text).unwrap();
        let canonical = canonical_exclusive(&root, None);
        assert_eq!(
            canonical,
            "<a:r xmlns:a=\"urn:a\" xmlns:b=\"urn:b\" k=\"1\" a:z=\"3\" b:k=\"2\"><b:x> &amp; </b:x></a:r>"
        );
    }

    #[test]
    fn canonicalization_keeps_the_written_prefixes() {
        // Deux préfixes pour un même namespace, puis le namespace par défaut.
        let text = "<z:r xmlns:a=\"urn:x\" xmlns:z=\"urn:x\" xmlns=\"urn:x\" z:k=\"1\"><q/><a:s xmlns=\"\"><t/></a:s></z:r>";
        let root = xml::parse(text).unwrap();
        assert_eq!(
            canonical_exclusive(&root, None),
            "<z:r xmlns:z=\"urn:x\" z:k=\"1\"><q xmlns=\"urn:x\"></q><a:s xmlns:a=\"urn:x\"><t></t></a:s></z:r>"
        );
    }

    #[test]
    fn signs_an_empty_body_and_a_body_that_holds_a_signature() {
        let whole = "<c:GetProductRequest><c:id>7</c:id></c:GetProductRequest>";
        let empty = envelope().replace(&format!("<s:Body>{whole}</s:Body>"), "<s:Body/>");
        let signed = sign_envelope(&empty, &key(SignatureAlgorithm::RsaSha256), false).unwrap();
        assert_eq!(verify_signatures(&signed).unwrap(), 1, "{signed}");
        // Une signature étrangère dans le Body fait partie de ce qui est signé.
        let foreign = format!("<ds:Signature xmlns:ds=\"{DSIG_NS}\"><ds:x>1</ds:x></ds:Signature>");
        let text = envelope().replace(whole, &foreign);
        let body = xml::parse(&text).unwrap();
        let digest = digest_of(body_of(&body).unwrap(), None);
        let changed = xml::parse(&text.replace("<ds:x>1", "<ds:x>2")).unwrap();
        assert_ne!(digest, digest_of(body_of(&changed).unwrap(), None));
    }

    #[test]
    fn signs_body_and_timestamp_and_refuses_tampering() {
        for algorithm in [
            SignatureAlgorithm::RsaSha256,
            SignatureAlgorithm::RsaPssSha256,
        ] {
            let signed = sign_envelope(&envelope(), &key(algorithm), true).unwrap();
            assert_eq!(verify_signatures(&signed).unwrap(), 1, "{signed}");
            assert!(signed.contains("URI=\"#Body-1\""));
            assert!(signed.contains("URI=\"#TS-1\""));
            let tampered = signed.replace("<c:id>7</c:id>", "<c:id>8</c:id>");
            assert_eq!(
                verify_signatures(&tampered).unwrap_err().code,
                "soap-security-verify"
            );
            let timestamp_changed = signed.replace("09:35:00Z", "09:36:00Z");
            assert!(verify_signatures(&timestamp_changed).is_err());
        }
    }

    #[test]
    fn encrypts_and_decrypts_the_body_content() {
        let encrypted =
            encrypt_body(&envelope(), SERVER_CERT, EncryptionAlgorithm::Aes256Gcm).unwrap();
        assert!(encrypted.contains("<xenc:EncryptedData"));
        assert!(encrypted.contains("<xenc:EncryptedKey"));
        assert!(!encrypted.contains("GetProductRequest"));
        let decrypted = decrypt_body(&encrypted, SERVER_KEY).unwrap();
        assert!(decrypted.contains("<c:GetProductRequest><c:id>7</c:id></c:GetProductRequest>"));
        assert!(decrypted.contains("<wsu:Timestamp wsu:Id=\"TS-1\">"));
        // Une marque altérée fait échouer le déchiffrement authentifié.
        let broken = {
            let value = encrypted.find("<xenc:CipherValue>").unwrap() + "<xenc:CipherValue>".len();
            let mut changed = encrypted.clone().into_bytes();
            changed[value] = if changed[value] == b'A' { b'B' } else { b'A' };
            String::from_utf8(changed).unwrap()
        };
        assert_eq!(
            decrypt_body(&broken, SERVER_KEY).unwrap_err().code,
            "soap-security-decrypt"
        );
        assert!(decrypt_body(&encrypted, CLIENT_KEY).is_err());
    }

    #[test]
    fn signs_the_body_after_encryption() {
        let encrypted =
            encrypt_body(&envelope(), SERVER_CERT, EncryptionAlgorithm::Aes256Gcm).unwrap();
        let signed = sign_envelope(&encrypted, &key(SignatureAlgorithm::RsaSha256), true).unwrap();
        assert_eq!(verify_signatures(&signed).unwrap(), 1);
        assert!(
            decrypt_body(&signed, SERVER_KEY)
                .unwrap()
                .contains("<c:id>7</c:id>")
        );
    }

    #[test]
    fn builds_and_signs_a_saml_assertion() {
        let assertion = saml_assertion(&SamlAssertion {
            id: "Assertion-1",
            issuer: "https://client.example/idp",
            audience: "urn:catalog",
            subject: Some("demo"),
            recipient: Some("http://localhost/soap"),
            name_id_format: None,
            issue_instant: "2026-01-15T09:30:00Z",
            not_before: "2026-01-15T09:30:00Z",
            not_on_or_after: "2026-01-15T09:35:00Z",
            attributes: &[("role".to_owned(), "admin".to_owned())],
        });
        let root = xml::parse(&assertion).unwrap();
        assert_eq!(root.name.ns, SAML_NS);
        assert_eq!(root.attr("ID"), Some("Assertion-1"));
        assert_eq!(
            first_descendant(&root, SAML_NS, "Audience").unwrap().text(),
            "urn:catalog"
        );
        assert!(first_descendant(&root, SAML_NS, "NameID").is_some());
        let block = format!(
            "<wsse:Security xmlns:wsse=\"{WSSE_NS}\"><wsu:Timestamp xmlns:wsu=\"{WSU_NS}\" wsu:Id=\"TS-1\"/>{assertion}</wsse:Security>"
        );
        let signed =
            sign_saml_assertion(&block, "Assertion-1", &key(SignatureAlgorithm::RsaSha256))
                .unwrap();
        assert_eq!(verify_signatures(&signed).unwrap(), 1);
        let tampered = signed.replace("urn:catalog", "urn:autre");
        assert!(verify_signatures(&tampered).is_err());
    }

    #[test]
    fn invalid_material_has_translated_error_codes() {
        assert_eq!(
            sign_envelope(
                &envelope(),
                &SigningKey {
                    private_key_pem: "pas une clé",
                    ..key(SignatureAlgorithm::RsaSha256)
                },
                true
            )
            .unwrap_err()
            .code,
            "soap-security-key-invalid"
        );
        assert_eq!(
            encrypt_body(
                &envelope(),
                "pas un certificat",
                EncryptionAlgorithm::Aes256Gcm
            )
            .unwrap_err()
            .code,
            "soap-security-certificate-invalid"
        );
        assert_eq!(verify_signatures(&envelope()).unwrap(), 0);
    }
}
