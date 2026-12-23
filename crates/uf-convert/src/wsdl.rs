//! WSDL 1.1 et 2.0 → IR (plan 46) : un dossier par service, une requête par
//! opération, et le WSDL avec ses schémas dans `specs/`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use uf_model::CoreError;
use uf_model::collection::{SoapOptions, SoapRequest, SoapVersion};
use uf_model::node::Map;
use uf_model::slug::{slugify, unique};
use uf_soap::wsdl::{Port, Version, Wsdl, relocate, resolve};
use uf_soap::{envelope, xml};

use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, folder, kv};

/// Variable de dossier qui porte l'adresse du service.
pub(crate) const URL: &str = "soapUrl";

pub fn detect(text: &str) -> bool {
    uf_soap::wsdl::detect(text)
}

/// Lit le WSDL `location` parmi `files` et range l'ensemble dans
/// `specs/<name>/`, imports récrits. Renvoie le chemin du WSDL.
pub(crate) fn store(
    location: &str,
    files: &BTreeMap<String, String>,
    name: &str,
    out: &mut Import,
) -> Result<(Wsdl, String), CoreError> {
    let used = RefCell::new(Vec::new());
    let wsdl = uf_soap::wsdl::parse(location, &|wanted| {
        let text = files.get(wanted)?;
        used.borrow_mut().push(wanted.to_owned());
        Some(text.clone())
    })?;
    let dir = unique(&slugify(name), |slug| {
        let prefix = format!("specs/{slug}/");
        out.files.iter().any(|(path, _)| path.starts_with(&prefix))
    });
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for location in used.into_inner() {
        let schema = xml::parse(&files[&location])?.name.local == "schema";
        let ext = if schema { "xsd" } else { "wsdl" };
        let stem = unique(&slugify(stem(&location)), |stem| {
            taken.contains(&format!("{stem}.{ext}"))
        });
        let file = format!("{stem}.{ext}");
        taken.insert(file.clone());
        names.insert(location, file);
    }
    for (location, file) in &names {
        let text = relocate(&files[location], &|cited| {
            names.get(&resolve(location, cited)).cloned()
        })?;
        out.files
            .push((format!("specs/{dir}/{file}"), utf8(&text).into_bytes()));
    }
    for missing in &wsdl.missing {
        if missing.contains("://") && !missing.starts_with("file:") {
            out.missing.push(missing.clone());
        }
        out.report
            .ignored
            .push(Note::new(name, "wsdl-schema-missing").arg("path", missing.as_str()));
    }
    Ok((wsdl, format!("specs/{dir}/{}", names[location])))
}

/// Nom lisible d'un document : `a.svc?xsd=xsd0` → `xsd0`, `b/types.xsd` → `types`.
fn stem(location: &str) -> &str {
    let (path, query) = location.split_once('?').unwrap_or((location, ""));
    if let Some((_, value)) = query.rsplit_once('=')
        && !value.is_empty()
    {
        return value;
    }
    let name = path.rsplit('/').find(|s| !s.is_empty()).unwrap_or("wsdl");
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Les fichiers sont écrits en UTF-8, quel qu'ait été leur encodage.
fn utf8(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let body = match text.strip_prefix("<?xml") {
        Some(rest) => rest.split_once("?>").map_or(text, |(_, body)| body),
        None => text,
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}\n",
        body.trim()
    )
}

pub(crate) fn soap_version(version: Version) -> SoapVersion {
    match version {
        Version::V11 => SoapVersion::V11,
        Version::V12 => SoapVersion::V12,
    }
}

pub(crate) fn options(service: &str, port: &str, operation: &str) -> SoapOptions {
    let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    SoapOptions {
        service: given(service),
        port: given(port),
        operation: given(operation),
        security: None,
        addressing: None,
        accept_fault: false,
        validate_response: false,
        mtom: false,
        attachments: Vec::new(),
        extra: Map::new(),
    }
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let location = if input.location.is_empty() {
        input.name.clone()
    } else {
        resolve("", &input.location)
    };
    let mut files: BTreeMap<String, String> = input
        .files
        .iter()
        .map(|(path, bytes)| (path.clone(), xml::decode(bytes)))
        .collect();
    files.insert(location.clone(), xml::decode(&input.bytes));

    let mut out = Import::new(Format::Wsdl, "", ids());
    let (wsdl, path) = store(&location, &files, file_stem(&input.name), &mut out)?;
    let names = [
        wsdl.name.as_str(),
        wsdl.services.first().map_or("", |s| &s.name),
        file_stem(&input.name),
    ];
    out.name = names
        .into_iter()
        .find(|n| !n.is_empty())
        .unwrap_or("WSDL")
        .to_owned();
    out.root.docs.clone_from(&wsdl.doc);
    if wsdl.services.iter().all(|s| s.ports.is_empty()) {
        out.report
            .ignored
            .push(Note::new(&out.name, "wsdl-no-soap"));
    }
    for service in &wsdl.services {
        let Some(first) = service.ports.first() else {
            continue;
        };
        let mut group = folder(ids(), Some(service.name.clone()));
        group.docs.clone_from(&service.doc);
        group.variables.push(kv(URL, first.address.as_str()));
        // Une opération offerte par plusieurs ports n'est importée qu'une fois.
        let mut seen = BTreeSet::new();
        let mut children = Vec::new();
        for port in &service.ports {
            for operation in &port.operations {
                if !seen.insert(operation.name.as_str()) {
                    continue;
                }
                let request = SoapRequest {
                    wsdl: Some(path.clone()),
                    action: Some(operation.action.clone()).filter(|a| !a.is_empty()),
                    soap: Some(options(&service.name, &port.name, &operation.name)),
                    docs: operation.doc.clone(),
                    ..SoapRequest::new(
                        ids(),
                        operation.name.clone(),
                        address(port, &first.address),
                        soap_version(port.version),
                        envelope::generate(&wsdl, port.version, operation, false),
                    )
                };
                children.push(ImportItem::Soap(request));
            }
        }
        out.items.push(ImportItem::Folder {
            folder: group,
            children,
        });
    }
    out.report.imported = u32::try_from(out.requests()).unwrap_or(u32::MAX);
    Ok(out)
}

fn address(port: &Port, common: &str) -> String {
    if port.address == common {
        format!("{{{{{URL}}}}}")
    } else {
        port.address.clone()
    }
}

fn file_stem(name: &str) -> &str {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}
