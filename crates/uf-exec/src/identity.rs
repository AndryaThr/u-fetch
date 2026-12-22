//! Certificats client sous Windows.
//!
//! Schannel n'accepte ni PEM ni clé éphémère : libcurl importe un PKCS#12 avec
//! `PKCS12_NO_PERSIST_KEY`, et la signature échoue (`SEC_E_INTERNAL_ERROR`).
//! L'identité est donc importée ici dans un magasin de l'utilisateur propre à ce
//! processus, que libcurl désigne par `CurrentUser\<magasin>\<empreinte>`.
//! Magasin et clé sont supprimés à la fin du dernier envoi qui s'en sert.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, Mutex, MutexGuard};

use pkcs8::der::asn1::{AnyRef, OctetStringRef};
use pkcs8::der::{Decode, Encode};
use pkcs8::spki::AlgorithmIdentifierRef;
use pkcs8::{EncryptedPrivateKeyInfoRef, ObjectIdentifier, PrivateKeyInfoRef};
use sha2::{Digest, Sha256};
use uf_model::CoreError;
use windows_sys::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_FIND_HAS_PRIVATE_KEY, CERT_HASH_PROP_ID, CERT_STORE_ADD_ALWAYS,
    CERT_STORE_DELETE_FLAG, CERT_STORE_PROV_SYSTEM_W, CERT_SYSTEM_STORE_CURRENT_USER,
    CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG, CRYPT_ACQUIRE_SILENT_FLAG, CRYPT_INTEGER_BLOB,
    CRYPT_USER_KEYSET, CertAddCertificateContextToStore, CertCloseStore,
    CertEnumCertificatesInStore, CertFindCertificateInStore, CertGetCertificateContextProperty,
    CertOpenStore, CryptAcquireCertificatePrivateKey, HCERTSTORE, NCryptDeleteKey,
    PFXImportCertStore, PKCS12_ALWAYS_CNG_KSP, X509_ASN_ENCODING,
};

use crate::http::ClientCert;

type Key = [u8; 32];

/// Identités importées et nombre d'envois qui s'en servent. Le verrou couvre
/// aussi l'import et la suppression : ils ne se croisent jamais.
static IMPORTED: LazyLock<Mutex<HashMap<Key, (usize, Imported)>>> = LazyLock::new(Mutex::default);

fn imported() -> MutexGuard<'static, HashMap<Key, (usize, Imported)>> {
    IMPORTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Identité prête pour libcurl, gardée le temps d'un envoi.
#[derive(Debug)]
pub(crate) struct Identity {
    key: Key,
    /// Valeur de `CURLOPT_SSLCERT`.
    pub location: String,
}

impl Identity {
    pub fn load(cert: &ClientCert) -> Result<Self, CoreError> {
        let passphrase = cert.passphrase.as_deref().unwrap_or_default();
        let (pfx, password) = match (&cert.pfx, &cert.cert) {
            (Some(path), _) => (read(path)?, passphrase),
            (None, Some(path)) => {
                let key = cert.key.as_ref().unwrap_or(path);
                (pem_to_pfx(&read(path)?, &read(key)?, passphrase)?, "")
            }
            (None, None) => return Err(failure("cert, key, pfx")),
        };
        let mut hash = Sha256::new();
        // Le fichier d'un PEM est réécrit à chaque lecture (sel aléatoire) : la clé
        // du cache vient des sources, pas du PKCS#12.
        for part in [&cert.pfx, &cert.cert, &cert.key].into_iter().flatten() {
            hash.update(read(part)?);
            hash.update([0]);
        }
        hash.update(passphrase);
        let key: Key = hash.finalize().into();

        let mut all = imported();
        if let Some((users, identity)) = all.get_mut(&key) {
            *users += 1;
            let location = identity.location.clone();
            return Ok(Self { key, location });
        }
        let store = format!(
            "u-fetch-{}-{:02x}{:02x}{:02x}{:02x}",
            std::process::id(),
            key[0],
            key[1],
            key[2],
            key[3]
        );
        let identity = Imported::new(&pfx, password, &store)?;
        let location = identity.location.clone();
        all.insert(key, (1, identity));
        Ok(Self { key, location })
    }
}

impl Drop for Identity {
    fn drop(&mut self) {
        let mut all = imported();
        if let Some((users, _)) = all.get_mut(&self.key) {
            *users -= 1;
            if *users == 0 {
                all.remove(&self.key);
            }
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, CoreError> {
    std::fs::read(path).map_err(|e| failure(format!("{} : {e}", path.display())))
}

fn failure(message: impl ToString) -> CoreError {
    CoreError::new("tls-client-cert-invalid").arg("message", message.to_string())
}

fn system_failure() -> CoreError {
    failure(std::io::Error::last_os_error())
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Magasins ouverts : le PKCS#12 en mémoire et sa copie visible de Schannel.
#[derive(Debug)]
struct Imported {
    memory: HCERTSTORE,
    store: HCERTSTORE,
    name: Vec<u16>,
    location: String,
}

// SAFETY: les poignées de magasin de crypt32 s'utilisent depuis n'importe quel
// thread ; ici elles ne servent que sous le verrou d'`IMPORTED`.
unsafe impl Send for Imported {}

impl Imported {
    fn new(pfx: &[u8], password: &str, name: &str) -> Result<Self, CoreError> {
        let blob = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(pfx.len()).map_err(failure)?,
            pbData: pfx.as_ptr().cast_mut(),
        };
        let password = wide(password);
        let wide_name = wide(name);
        // SAFETY: `blob`, `password` et `wide_name` vivent plus longtemps que les
        // appels, les deux chaînes finissent par zéro, et chaque poignée est
        // vérifiée avant d'être rangée dans `Self`, qui la ferme.
        unsafe {
            let memory = PFXImportCertStore(
                &blob,
                password.as_ptr(),
                PKCS12_ALWAYS_CNG_KSP | CRYPT_USER_KEYSET,
            );
            if memory.is_null() {
                return Err(system_failure());
            }
            let store = CertOpenStore(
                CERT_STORE_PROV_SYSTEM_W,
                0,
                0,
                CERT_SYSTEM_STORE_CURRENT_USER,
                wide_name.as_ptr().cast(),
            );
            let mut out = Self {
                memory,
                store,
                name: wide_name,
                location: String::new(),
            };
            if store.is_null() {
                return Err(system_failure());
            }
            // Avec les certificats intermédiaires, que Schannel joint à la chaîne.
            let mut each: *mut CERT_CONTEXT = null_mut();
            loop {
                each = CertEnumCertificatesInStore(memory, each);
                if each.is_null() {
                    break;
                }
                CertAddCertificateContextToStore(store, each, CERT_STORE_ADD_ALWAYS, null_mut());
            }
            let leaf = next_with_key(store, null());
            if leaf.is_null() {
                return Err(system_failure());
            }
            let mut thumbprint = [0u8; 20];
            let mut len = 20;
            let found = CertGetCertificateContextProperty(
                leaf,
                CERT_HASH_PROP_ID,
                thumbprint.as_mut_ptr().cast(),
                &mut len,
            );
            windows_sys::Win32::Security::Cryptography::CertFreeCertificateContext(leaf);
            if found == 0 {
                return Err(system_failure());
            }
            let hex: String = thumbprint.iter().map(|b| format!("{b:02X}")).collect();
            out.location = format!("CurrentUser\\{name}\\{hex}");
            Ok(out)
        }
    }
}

/// Certificat suivant qui a une clé privée ; libère `previous`.
unsafe fn next_with_key(store: HCERTSTORE, previous: *const CERT_CONTEXT) -> *mut CERT_CONTEXT {
    // SAFETY: l'appelant fournit un magasin ouvert et un contexte de ce magasin.
    unsafe {
        CertFindCertificateInStore(
            store,
            X509_ASN_ENCODING,
            0,
            CERT_FIND_HAS_PRIVATE_KEY,
            null(),
            previous,
        )
    }
}

impl Drop for Imported {
    fn drop(&mut self) {
        // SAFETY: les poignées viennent de `new` et ne servent plus ensuite ;
        // `NCryptDeleteKey` libère la poignée de clé qu'il reçoit.
        unsafe {
            let mut cert = next_with_key(self.memory, null());
            while !cert.is_null() {
                let (mut key, mut spec, mut owned) = (0, 0, 0);
                if CryptAcquireCertificatePrivateKey(
                    cert,
                    CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG | CRYPT_ACQUIRE_SILENT_FLAG,
                    null(),
                    &mut key,
                    &mut spec,
                    &mut owned,
                ) != 0
                {
                    NCryptDeleteKey(key, 0);
                }
                cert = next_with_key(self.memory, cert);
            }
            CertCloseStore(self.memory, 0);
            if !self.store.is_null() {
                CertCloseStore(self.store, 0);
                CertOpenStore(
                    CERT_STORE_PROV_SYSTEM_W,
                    0,
                    0,
                    CERT_SYSTEM_STORE_CURRENT_USER | CERT_STORE_DELETE_FLAG,
                    self.name.as_ptr().cast(),
                );
            }
        }
    }
}

/// Réunit certificats et clé PEM en un PKCS#12 sans mot de passe, en mémoire.
fn pem_to_pfx(certs: &[u8], key: &[u8], passphrase: &str) -> Result<Vec<u8>, CoreError> {
    let chain = pem::parse_many(certs)
        .map_err(failure)?
        .iter()
        .filter(|block| block.tag() == "CERTIFICATE")
        .map(|block| p12_keystore::Certificate::from_der(block.contents()).map_err(failure))
        .collect::<Result<Vec<_>, _>>()?;
    let key = p12_keystore::PrivateKey::from_der(&pkcs8_key(key, passphrase)?).map_err(failure)?;
    let mut store = p12_keystore::KeyStore::new();
    store.add_entry(
        "u-fetch",
        p12_keystore::KeyStoreEntry::PrivateKeyChain(p12_keystore::PrivateKeyChain::new(
            b"u-fetch".to_vec(),
            key,
            chain,
        )),
    );
    // Il ne quitte pas la mémoire : le chiffrement n'est qu'une contrainte du format.
    store
        .writer("")
        .encryption_iterations(1)
        .mac_iterations(1)
        .write()
        .map_err(failure)
}

/// Clé privée PEM (PKCS#8, chiffrée ou non, PKCS#1 ou SEC1) en DER PKCS#8.
fn pkcs8_key(pem: &[u8], passphrase: &str) -> Result<Vec<u8>, CoreError> {
    const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
    const EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
    let blocks = pem::parse_many(pem).map_err(failure)?;
    let block = blocks
        .iter()
        .find(|block| block.tag().ends_with("PRIVATE KEY"))
        .ok_or_else(|| failure("PRIVATE KEY"))?;
    let der = block.contents();
    if block.headers().get("DEK-Info").is_some() {
        return Err(CoreError::new("tls-client-key-legacy"));
    }
    let wrap = |oid, parameters| {
        PrivateKeyInfoRef::new(
            AlgorithmIdentifierRef {
                oid,
                parameters: Some(parameters),
            },
            OctetStringRef::new(der).map_err(failure)?,
        )
        .to_der()
        .map_err(failure)
    };
    match block.tag() {
        "ENCRYPTED PRIVATE KEY" => Ok(EncryptedPrivateKeyInfoRef::try_from(der)
            .map_err(failure)?
            .decrypt(passphrase)
            .map_err(failure)?
            .as_bytes()
            .to_vec()),
        "RSA PRIVATE KEY" => wrap(RSA, AnyRef::NULL),
        "EC PRIVATE KEY" => {
            let curve = sec1::EcPrivateKey::from_der(der)
                .map_err(failure)?
                .parameters
                .and_then(|p| p.named_curve())
                .ok_or_else(|| failure("EC PARAMETERS"))?;
            wrap(EC, AnyRef::from(&curve))
        }
        _ => Ok(der.to_vec()),
    }
}
