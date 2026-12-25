//! Offline, versioned developer fixtures. No file paths, headers or redirect fields.
use super::{Backend, Request, Session};
use crate::{Fault, HOME, HTML_LIMIT, Result, parser::allowed, routes::read_route};
use reqwest::{ResponseBuilderExt, Url, blocking::Response};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replay {
    version: u8,
    pages: HashMap<String, String>,
}

impl Replay {
    pub(super) fn parse(raw: &[u8]) -> Result<Self> {
        if raw.len() as u64 > HTML_LIMIT {
            return Err(Fault::Limit);
        }
        let data: Self = serde_json::from_slice(raw).map_err(|_| Fault::Invalid)?;
        if data.version != 1 || !data.pages.contains_key("/") {
            return Err(Fault::Invalid);
        }
        if data.pages.len() > 512 {
            return Err(Fault::Limit);
        }
        let base = Url::parse(HOME).unwrap();
        for route in data.pages.keys() {
            let u = base.join(route).map_err(|_| Fault::Restricted)?;
            allowed(&u)?;
            read_route(&u)?;
            if u.fragment().is_some()
                || &u.as_str()[HOME.len() - 1..] != route
                || route.len() > 2048
            {
                return Err(Fault::Restricted);
            }
        }
        Ok(data)
    }
}
impl Backend for Replay {
    fn send(&self, _: &Session, r: Request<'_>) -> Result<(Response, Url)> {
        allowed(r.initial)?;
        read_route(r.initial)?;
        let path = &r.initial.as_str()[HOME.len() - 1..];
        let body = self.pages.get(path).ok_or(Fault::Missing)?;
        let response = http::Response::builder()
            .url(r.initial.clone())
            .header("content-type", "text/html")
            .body(body.clone())
            .map_err(|_| Fault::Invalid)?;
        Ok((Response::from(response), r.initial.clone()))
    }
}
