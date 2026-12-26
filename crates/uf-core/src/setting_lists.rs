//! Contrôle des listes de `settings.yaml` au moment où l'utilisateur les modifie
//! (plan 79, lot H). Un fichier écrit à la main n'est pas concerné : une entrée
//! douteuse y reste sans effet, comme avant.

use std::net::IpAddr;

use uf_model::CoreError;
use uf_model::collection::KeyValue;
use uf_model::node::Node;
use uf_model::record::FromNode as _;
use uf_model::settings::{CaCertificate, ClientCertificate, DnsOverride};

/// Erreur du champ `field` de l'entrée `index` : l'interface la montre dessous.
fn at(index: usize, field: &str, error: CoreError) -> CoreError {
    error.arg("index", index as u64).arg("field", field)
}

/// Les modèles sont remplacés à l'envoi : rien à contrôler avant.
fn templated(text: &str) -> bool {
    text.contains("{{")
}

/// Hôte écrit sans schéma ni chemin. `anywhere` : `*` vaut n'importe quel texte ;
/// sinon, seulement `*.domaine`.
fn host(pattern: &str, anywhere: bool) -> Result<(), CoreError> {
    let refused = || CoreError::new("settings-host-invalid").arg("value", pattern);
    let text = pattern.trim();
    if text.is_empty() {
        return Err(CoreError::new("settings-host-missing"));
    }
    if templated(text) {
        return Ok(());
    }
    let bare = text.trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    let name = if anywhere {
        text.replace('*', "a")
    } else {
        text.strip_prefix("*.").unwrap_or(text).to_owned()
    };
    let label = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    };
    if name.trim_end_matches('.').split('.').all(label) {
        Ok(())
    } else {
        Err(refused())
    }
}

/// `hôte` ou `hôte:port`.
fn host_and_port(text: &str) -> Result<(), CoreError> {
    match text.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') => {
            if port.parse::<u16>().is_err() {
                return Err(CoreError::new("settings-host-invalid").arg("value", text));
            }
            host(name, false)
        }
        _ => host(text, false),
    }
}

fn hosts(index: usize, list: &[String]) -> Result<(), CoreError> {
    list.iter()
        .try_for_each(|pattern| host(pattern, false))
        .map_err(|error| at(index, "hosts", error))
}

fn header(row: &KeyValue) -> Result<(), CoreError> {
    let valid = !row.name.is_empty()
        && row
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if valid || templated(&row.name) {
        Ok(())
    } else {
        Err(CoreError::new("settings-header-invalid").arg("value", row.name.as_str()))
    }
}

fn address(row: &DnsOverride) -> Result<(), CoreError> {
    let bare = row
        .address
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    if templated(bare) || bare.parse::<IpAddr>().is_ok() {
        Ok(())
    } else {
        Err(CoreError::new("settings-address-invalid").arg("value", row.address.as_str()))
    }
}

fn client(index: usize, cert: &ClientCertificate) -> Result<(), CoreError> {
    let given = |value: &Option<String>| value.as_ref().is_some_and(|v| !v.trim().is_empty());
    hosts(index, &cert.hosts)?;
    let missing = |field| Err(at(index, field, CoreError::new("settings-file-missing")));
    if given(&cert.pfx) || (given(&cert.cert) && given(&cert.key)) {
        Ok(())
    } else if given(&cert.cert) {
        missing("key")
    } else if cert.pfx.is_some() {
        missing("pfx")
    } else {
        missing("cert")
    }
}

/// Contrôle la liste écrite au chemin `path` ; les autres paramètres passent.
pub fn check(path: &str, value: &Node) -> Result<(), CoreError> {
    let Node::Seq(items) = value else {
        return Ok(());
    };
    for (index, item) in items.iter().enumerate() {
        let text = match item {
            Node::Scalar(scalar) => scalar.text.as_str(),
            _ => "",
        };
        // Une entrée d'une autre forme est refusée ensuite, par le type du paramètre.
        match path {
            "proxy.exclude" | "response.previewSites" => {
                host(text, false).map_err(|e| at(index, "value", e))?
            }
            "captureProxy.ignoreHosts" => host(text, true).map_err(|e| at(index, "value", e))?,
            "requestDefaults.defaultHeaders" => {
                if let Ok(row) = KeyValue::from_node(item.clone(), "") {
                    header(&row).map_err(|e| at(index, "name", e))?;
                }
            }
            "requestDefaults.dnsOverrides" => {
                if let Ok(row) = DnsOverride::from_node(item.clone(), "") {
                    host_and_port(&row.host).map_err(|e| at(index, "host", e))?;
                    address(&row).map_err(|e| at(index, "address", e))?;
                }
            }
            "caCertificates" => {
                if let Ok(row) = CaCertificate::from_node(item.clone(), "") {
                    if row.path.trim().is_empty() {
                        return Err(at(index, "path", CoreError::new("settings-file-missing")));
                    }
                    hosts(index, &row.hosts)?;
                }
            }
            "clientCertificates" => {
                if let Ok(row) = ClientCertificate::from_node(item.clone(), "") {
                    client(index, &row)?;
                }
            }
            _ => return Ok(()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(path: &str, yaml: &str) -> Option<(String, String)> {
        let node = uf_store::yaml::parse(yaml).unwrap().root;
        let error = check(path, &node).err()?;
        let args = serde_json::to_value(&error.args).unwrap();
        let text = args["field"].as_str().unwrap().to_owned();
        Some((
            error.code.clone(),
            format!("{}:{text}", args["index"].as_f64().unwrap()),
        ))
    }

    #[test]
    fn hosts_are_checked_where_they_are_typed() {
        for good in [
            "a.test",
            "\"*.a.test\"",
            "10.0.0.1",
            "\"::1\"",
            "exämple.test",
        ] {
            assert_eq!(
                code("proxy.exclude", &format!("- {good}\n")),
                None,
                "{good}"
            );
        }
        for bad in [
            "https://a.test",
            "a.test/x",
            "\"a b\"",
            "\"a.*.test\"",
            "a..b",
        ] {
            assert_eq!(
                code("proxy.exclude", &format!("- ok.test\n- {bad}\n")),
                Some(("settings-host-invalid".into(), "1:value".into())),
                "{bad}"
            );
        }
        // La capture accepte `*` partout.
        assert_eq!(
            code("captureProxy.ignoreHosts", "- \"api.*.bank*\"\n"),
            None
        );
        assert!(code("captureProxy.ignoreHosts", "- \"\"\n").is_some());
    }

    #[test]
    fn rows_name_the_field_to_fix() {
        let dns = "requestDefaults.dnsOverrides";
        assert_eq!(
            code(dns, "- host: a.test:8443\n  address: \"[::1]\"\n"),
            None
        );
        assert_eq!(
            code(dns, "- host: a.test\n  address: nope\n"),
            Some(("settings-address-invalid".into(), "0:address".into()))
        );
        assert_eq!(
            code(
                "requestDefaults.defaultHeaders",
                "- name: \"X A\"\n  value: b\n"
            ),
            Some(("settings-header-invalid".into(), "0:name".into()))
        );
        assert_eq!(
            code("caCertificates", "- path: \"\"\n"),
            Some(("settings-file-missing".into(), "0:path".into()))
        );
        let client = "clientCertificates";
        assert_eq!(code(client, "- pfx: a.pfx\n"), None);
        assert_eq!(
            code(client, "- cert: a.pem\n"),
            Some(("settings-file-missing".into(), "0:key".into()))
        );
    }
}
