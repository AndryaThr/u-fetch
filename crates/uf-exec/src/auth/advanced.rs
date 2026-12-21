//! Application des authentifications avancées (plan 28) sur la requête résolue.

use std::time::{SystemTime, UNIX_EPOCH};

use uf_auth::{awsv4, edgegrid, hawk, jwt, oauth1, oauth2};
use uf_model::CoreError;
use uf_model::node::Map;

use super::{CurlAuthKind, DigestAuth, append_query, set_header};
use crate::http::{RequestBody, ResolvedRequest};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn nonce() -> Result<String, CoreError> {
    Ok(uf_auth::random_bytes::<16>()?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn header<'a>(req: &'a ResolvedRequest, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|header| header.name.eq_ignore_ascii_case(name))
        .map(|header| header.value.as_str())
}

fn body_bytes(req: &ResolvedRequest) -> &[u8] {
    match &req.body {
        RequestBody::Bytes(bytes) => bytes,
        _ => &[],
    }
}

pub(super) fn oauth2(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = oauth2::OAuth2Config::from_map(map)?;
    let token_value = config.access_token.clone().or_else(|| text(map, "token"));
    let Some(token) = token_value.as_deref() else {
        return Ok(());
    };
    if config.add_to == "query" {
        append_query(
            req,
            config.token_name.as_deref().unwrap_or("access_token"),
            token,
        );
    } else {
        let name = config.token_name.as_deref().unwrap_or("Authorization");
        let value = if name.eq_ignore_ascii_case("Authorization") {
            if token.to_ascii_lowercase().starts_with("bearer ") {
                token.to_owned()
            } else {
                format!("Bearer {token}")
            }
        } else {
            token.to_owned()
        };
        set_header(req, name, value);
    }
    Ok(())
}

// `text` est volontairement local pour ne pas dépendre d'un helper privé du
// parseur OAuth2 (un ancien champ `token` est accepté en complément).
fn text(map: &Map, key: &str) -> Option<String> {
    uf_auth::text(map, key)
}

pub(super) fn oauth1(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = oauth1::OAuth1Config::from_map(map)?;
    let content_type = header(req, "content-type").unwrap_or_default().to_owned();
    let params = oauth1::body_params(Some(&content_type), body_bytes(req));
    let authorization =
        oauth1::authorization(&config, &req.method, &req.url, &params, now(), &nonce()?)?;
    set_header(req, "Authorization", authorization);
    Ok(())
}

pub(super) fn awsv4(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = awsv4::AwsV4Config::from_map(map)?;
    let headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect();
    let added = awsv4::sign(
        &config,
        &req.method,
        &req.url,
        &headers,
        body_bytes(req),
        now(),
    )?;
    for (name, value) in added {
        set_header(req, &name, value);
    }
    Ok(())
}

pub(super) fn ntlm(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let username = uf_auth::text(map, "username").unwrap_or_default();
    let domain = uf_auth::text(map, "domain").unwrap_or_default();
    let username = if !domain.is_empty() && !username.contains('\\') {
        format!("{domain}\\{username}")
    } else {
        username
    };
    req.digest = Some(DigestAuth {
        username,
        password: uf_auth::text(map, "password").unwrap_or_default(),
        kind: CurlAuthKind::Ntlm,
    });
    Ok(())
}

pub(super) fn hawk(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = hawk::HawkConfig::from_map(map)?;
    let content_type = header(req, "content-type").map(str::to_owned);
    let value = hawk::header(
        &config,
        &req.method,
        &req.url,
        content_type.as_deref(),
        body_bytes(req),
        now(),
        &nonce()?,
    )?;
    set_header(req, "Authorization", value);
    Ok(())
}

pub(super) fn edgegrid(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = edgegrid::EdgeGridConfig::from_map(map)?;
    let headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect();
    let value = edgegrid::header(
        &config,
        &req.method,
        &req.url,
        &headers,
        body_bytes(req),
        now(),
        &nonce()?,
    )?;
    set_header(req, "Authorization", value);
    Ok(())
}

pub(super) fn asap(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = jwt::AsapConfig::from_map(map)?;
    let (name, value) = jwt::asap_header(&config, now())?;
    set_header(req, &name, value);
    Ok(())
}

pub(super) fn jwt(req: &mut ResolvedRequest, map: &Map) -> Result<(), CoreError> {
    let config = jwt::JwtConfig::from_map(map)?;
    let (name, value) = jwt::authorization(&config)?;
    if config.add_to == "query" {
        append_query(req, &name, &value);
    } else {
        set_header(req, &name, value);
    }
    Ok(())
}
