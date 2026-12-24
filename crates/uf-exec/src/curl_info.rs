//! Ce que la crate `curl` n'expose pas de libcurl (plan 49) : traces HTTP/2,
//! certificats reçus, connexion utilisée et session Schannel.
#![allow(unsafe_code)] // Appels C directs ; chaque bloc dit pourquoi il est sûr.

use std::ffi::{CStr, c_char, c_int, c_long};

use curl_sys::{CURL, CURLE_OK, CURLINFO};

/// Absents de `curl-sys` (`curl/curl.h`).
const CURLINFO_CONN_ID: CURLINFO = 0x0060_0000 + 64;

unsafe extern "C" {
    /// Présente depuis libcurl 8.3 ; la nôtre est compilée avec l'application.
    fn curl_global_trace(config: *const c_char) -> c_int;
}

/// Une poignée en mode verbeux décrit aussi chacune de ses trames HTTP/2.
pub(crate) fn trace_frames() {
    curl::init();
    // SAFETY : chaîne C statique, et libcurl est initialisée. La fonction pose
    // des réglages globaux, toujours les mêmes, derrière le verrou de libcurl.
    unsafe {
        curl_global_trace(c"http/2".as_ptr());
    }
}

/// Lit une valeur de la poignée ; `None` si libcurl ne la connaît pas.
///
/// `T` doit être le type que libcurl écrit pour `info`.
fn get<T: Copy>(raw: *mut CURL, info: CURLINFO, mut value: T) -> Option<T> {
    // SAFETY : `raw` vient d'une poignée vivante, empruntée par l'appelant ;
    // libcurl écrit un `T` dans `value`, qui vit jusqu'au retour.
    let code = unsafe { curl_sys::curl_easy_getinfo(raw, info, &raw mut value) };
    (code == CURLE_OK).then_some(value)
}

/// Nombre de connexions ouvertes par le transfert.
pub(crate) fn connections(raw: *mut CURL) -> Option<c_long> {
    get(raw, curl_sys::CURLINFO_NUM_CONNECTS, 0)
}

/// Numéro de la dernière connexion utilisée, unique dans le moteur.
pub(crate) fn connection_id(raw: *mut CURL) -> Option<i64> {
    get(raw, CURLINFO_CONN_ID, -1_i64).filter(|id| *id >= 0)
}

/// Chaîne présentée par le serveur (DER) ; vide si la connexion a resservi.
pub(crate) fn certificates(raw: *mut CURL) -> Vec<Vec<u8>> {
    let info = get(
        raw,
        curl_sys::CURLINFO_CERTINFO,
        std::ptr::null_mut::<curl_sys::curl_certinfo>(),
    );
    let Some(info) = info.filter(|info| !info.is_null()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    // SAFETY : libcurl garde ce tableau de `num_of_certs` listes chaînées de
    // chaînes C jusqu'au prochain transfert ; rien n'est gardé après le retour.
    unsafe {
        for index in 0..usize::try_from((*info).num_of_certs).unwrap_or(0) {
            let mut line = *(*info).certinfo.add(index);
            while !line.is_null() {
                let text = CStr::from_ptr((*line).data).to_bytes();
                if let Some(pem) = text.strip_prefix(b"Cert:")
                    && let Ok(block) = pem::parse(pem)
                {
                    found.push(block.into_contents());
                }
                line = (*line).next;
            }
        }
    }
    found
}

/// Poignée d'un transfert, pour l'interroger depuis ses propres rappels.
#[cfg(windows)]
#[derive(Debug)]
pub(crate) struct Handle(*mut CURL);

#[cfg(windows)]
impl Default for Handle {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

#[cfg(windows)]
impl Handle {
    /// À ranger dans le transfert que possède `easy`, et nulle part ailleurs :
    /// la poignée vit alors plus longtemps que cette copie de son adresse.
    pub fn of<H>(easy: &curl::easy::Easy2<H>) -> Self {
        Self(easy.raw())
    }
}

// SAFETY : l'adresse n'est utilisée que dans un rappel de libcurl, donc sur le
// thread qui conduit déjà le transfert.
#[cfg(windows)]
unsafe impl Send for Handle {}

/// Version et chiffrement de la session Schannel du transfert en cours ; à
/// appeler depuis un de ses rappels.
#[cfg(windows)]
pub(crate) fn schannel(handle: &Handle) -> Option<crate::inspect::TlsInfo> {
    use windows_sys::Win32::Security::Authentication::Identity::{
        QueryContextAttributesW, SECPKG_ATTR_CIPHER_INFO, SecPkgContext_CipherInfo,
    };
    #[repr(C)]
    struct Session {
        backend: c_int,
        internals: *mut std::ffi::c_void,
    }
    const CURLINFO_TLS_SSL_PTR: CURLINFO = 0x0040_0000 + 45;
    const SCHANNEL: c_int = 8;
    let raw = handle.0;
    if raw.is_null() {
        return None;
    }
    let session = get(raw, CURLINFO_TLS_SSL_PTR, std::ptr::null_mut::<Session>())?;
    // SAFETY : libcurl rend un pointeur nul ou une structure qu'elle garde dans
    // la poignée ; avec Schannel, `internals` est le `CtxtHandle` de la connexion
    // attachée, ou nul. `SecPkgContext_CipherInfo` n'a que des entiers.
    let info = unsafe {
        let session = session.as_ref()?;
        if session.backend != SCHANNEL || session.internals.is_null() {
            return None;
        }
        let mut info: SecPkgContext_CipherInfo = std::mem::zeroed();
        info.dwVersion = 1; // SECPKGCONTEXT_CIPHERINFO_V1
        let status = QueryContextAttributesW(
            session.internals.cast(),
            SECPKG_ATTR_CIPHER_INFO as _,
            (&raw mut info).cast(),
        );
        (status == 0).then_some(info)?
    };
    let version = match info.dwProtocol {
        0x0301 => "TLSv1",
        0x0302 => "TLSv1.1",
        0x0303 => "TLSv1.2",
        0x0304 => "TLSv1.3",
        _ => return None,
    };
    let end = info.szCipherSuite.iter().position(|unit| *unit == 0);
    Some(crate::inspect::TlsInfo {
        version: Some(version.to_owned()),
        cipher: Some(String::from_utf16_lossy(
            &info.szCipherSuite[..end.unwrap_or(0)],
        )),
        ..Default::default()
    })
}
