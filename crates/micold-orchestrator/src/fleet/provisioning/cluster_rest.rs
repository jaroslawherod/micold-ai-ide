//! The production [`Cluster`]: the Kubernetes REST API over `ureq` (#1957, research D6). The bearer
//! token is read from the ServiceAccount token file at every call, the namespace is pinned at
//! construction and every blocking call runs on `spawn_blocking`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use super::cluster::{Cluster, ClusterError, ObjectKind, ObjectView};
use crate::fleet::edge_controller::parse_rfc3339;

/// Where a pod finds its ServiceAccount token.
pub const SERVICE_ACCOUNT_DIR: &str = "/var/run/secrets/kubernetes.io/serviceaccount";

/// The REST adapter.
pub struct RestCluster {
    inner: Arc<Inner>,
}

struct Inner {
    base: String,
    namespace: String,
    token_file: PathBuf,
    agent: ureq::Agent,
}

impl RestCluster {
    /// The adapter for the cluster the pod runs in: `KUBERNETES_SERVICE_HOST`/`_PORT`, the
    /// ServiceAccount's token and CA files. `None` when there is no ServiceAccount token.
    pub fn in_cluster(namespace: &str) -> Option<Self> {
        let dir = PathBuf::from(SERVICE_ACCOUNT_DIR);
        let token_file = dir.join("token");
        std::fs::metadata(&token_file).ok()?;
        let host = std::env::var("KUBERNETES_SERVICE_HOST").ok()?;
        let port = std::env::var("KUBERNETES_SERVICE_PORT").unwrap_or_else(|_| "443".into());
        let host = if host.contains(':') {
            format!("[{host}]")
        } else {
            host
        };
        let ca = std::fs::read(dir.join("ca.crt")).ok();
        Some(Self::new(
            &format!("https://{host}:{port}"),
            namespace,
            token_file,
            ca.as_deref(),
        ))
    }

    /// An adapter for `base` (`https://host:port`, or `http://` against a stub), reading the token
    /// from `token_file` at each call and trusting only `ca_pem` when given.
    pub fn new(base: &str, namespace: &str, token_file: PathBuf, ca_pem: Option<&[u8]>) -> Self {
        let mut config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)));
        if let Some(pem) = ca_pem {
            let certs: Vec<_> = ureq::tls::parse_pem(pem)
                .filter_map(|item| match item {
                    Ok(ureq::tls::PemItem::Certificate(cert)) => Some(cert),
                    _ => None,
                })
                .collect();
            config = config.tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::Specific(Arc::new(certs)))
                    .build(),
            );
        }
        Self {
            inner: Arc::new(Inner {
                base: base.trim_end_matches('/').to_owned(),
                namespace: namespace.to_owned(),
                token_file,
                agent: config.build().new_agent(),
            }),
        }
    }
}

impl Inner {
    fn collection(&self, kind: ObjectKind) -> String {
        format!(
            "{}/{}/namespaces/{}/{}",
            self.base,
            kind.api(),
            self.namespace,
            kind.plural()
        )
    }

    fn token(&self) -> Result<String, ClusterError> {
        std::fs::read_to_string(&self.token_file)
            .map(|t| t.trim().to_owned())
            .map_err(|_| ClusterError::Other("the service account token cannot be read".into()))
    }

    /// One call: the status and the JSON body (`Null` when empty or not JSON).
    fn send(
        &self,
        method: &str,
        url: &str,
        body: Option<String>,
    ) -> Result<(u16, Value), ClusterError> {
        let auth = format!("Bearer {}", self.token()?);
        let sent = match (method, body) {
            ("GET", _) => self
                .agent
                .get(url)
                .header("Authorization", &auth)
                .header("Accept", "application/json")
                .call(),
            ("POST", Some(body)) => self
                .agent
                .post(url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(body),
            ("PATCH", Some(body)) => self
                .agent
                .patch(url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/merge-patch+json")
                .send(body),
            ("DELETE", body) => self
                .agent
                .delete(url)
                .force_send_body()
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(body.unwrap_or_else(|| "{}".into())),
            _ => return Err(ClusterError::Other("unsupported request".into())),
        };
        let mut response =
            sent.map_err(|e| ClusterError::Other(format!("the cluster is unreachable: {e}")))?;
        let status = response.status().as_u16();
        let bytes = response.body_mut().read_to_vec().unwrap_or_default();
        Ok((
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        ))
    }
}

/// The texts of the object `map`.
fn texts(map: &Value) -> BTreeMap<String, String> {
    let entries = map.as_object().into_iter().flatten();
    entries
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
        .collect()
}

fn view_of(object: &Value) -> ObjectView {
    let meta = &object["metadata"];
    let text = |key: &str| meta[key].as_str().unwrap_or_default().to_owned();
    let time = |key: &str| meta[key].as_str().and_then(parse_rfc3339);
    ObjectView {
        name: text("name"),
        uid: text("uid"),
        labels: texts(&meta["labels"]),
        annotations: texts(&meta["annotations"]),
        created: time("creationTimestamp").unwrap_or(0),
        status: object["status"].clone(),
        generation: meta["generation"].as_i64(),
        replicas: object["spec"]["replicas"].as_i64(),
        spec: object["spec"].clone(),
        deleting: !meta["deletionTimestamp"].is_null(),
        gone_by: time("deletionTimestamp"),
    }
}

/// The error a non-success reply is, named by what the cluster said (never the request body).
fn error_of(verb: &str, kind: ObjectKind, status: u16, body: &Value) -> ClusterError {
    let message = body["message"].as_str().unwrap_or_default();
    match status {
        403 if message.contains("exceeded quota") => ClusterError::Quota(message.to_owned()),
        401 | 403 => ClusterError::Forbidden {
            verb: verb.to_owned(),
            resource: kind.plural().to_owned(),
        },
        404 => ClusterError::NotFound,
        409 if body["reason"] == "AlreadyExists" => ClusterError::AlreadyExists,
        422 => ClusterError::Invalid(message.to_owned()),
        _ => ClusterError::Other(format!("the cluster answered {status}: {message}")),
    }
}

async fn blocking<T: Send + 'static>(
    inner: &Arc<Inner>,
    work: impl FnOnce(&Inner) -> Result<T, ClusterError> + Send + 'static,
) -> Result<T, ClusterError> {
    let inner = Arc::clone(inner);
    tokio::task::spawn_blocking(move || work(&inner))
        .await
        .map_err(|_| ClusterError::Other("the cluster call was interrupted".into()))?
}

impl Cluster for RestCluster {
    fn create<'a>(
        &'a self,
        kind: ObjectKind,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>> {
        let body = body.to_string();
        Box::pin(blocking(&self.inner, move |c| {
            let (status, reply) = c.send("POST", &c.collection(kind), Some(body))?;
            if (200..300).contains(&status) {
                Ok(view_of(&reply))
            } else {
                Err(error_of("create", kind, status, &reply))
            }
        }))
    }

    fn get<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<ObjectView>, ClusterError>> {
        let name = name.to_owned();
        Box::pin(blocking(&self.inner, move |c| {
            let (status, reply) = c.send("GET", &format!("{}/{name}", c.collection(kind)), None)?;
            match status {
                200..=299 => Ok(Some(view_of(&reply))),
                404 => Ok(None),
                _ => Err(error_of("get", kind, status, &reply)),
            }
        }))
    }

    fn patch<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        patch: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>> {
        let (name, body) = (name.to_owned(), patch.to_string());
        Box::pin(blocking(&self.inner, move |c| {
            let url = format!("{}/{name}", c.collection(kind));
            let (status, reply) = c.send("PATCH", &url, Some(body))?;
            if (200..300).contains(&status) {
                Ok(view_of(&reply))
            } else {
                Err(error_of("patch", kind, status, &reply))
            }
        }))
    }

    fn delete<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        uid: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ClusterError>> {
        let name = name.to_owned();
        let options = uid.map(|uid| json!({"preconditions": {"uid": uid}}).to_string());
        Box::pin(blocking(&self.inner, move |c| {
            let (status, reply) =
                c.send("DELETE", &format!("{}/{name}", c.collection(kind)), options)?;
            match status {
                200..=299 | 404 => Ok(()),
                _ => Err(error_of("delete", kind, status, &reply)),
            }
        }))
    }

    fn list<'a>(
        &'a self,
        kind: ObjectKind,
        selector: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ObjectView>, ClusterError>> {
        let selector = selector.to_owned();
        Box::pin(blocking(&self.inner, move |c| {
            let url = format!(
                "{}?labelSelector={}",
                c.collection(kind),
                selector.replace('=', "%3D").replace(',', "%2C")
            );
            let (status, reply) = c.send("GET", &url, None)?;
            if (200..300).contains(&status) {
                Ok(reply["items"]
                    .as_array()
                    .map(|items| items.iter().map(view_of).collect())
                    .unwrap_or_default())
            } else {
                Err(error_of("list", kind, status, &reply))
            }
        }))
    }
}
