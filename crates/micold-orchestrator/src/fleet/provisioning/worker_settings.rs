//! The orchestrator's side of `WorkerSettings` (#2996, research R1): the values a user confirmed for
//! a project's workers. This is the only place that writes the kind; the listener reads it. Worker
//! instances refer to their project's object by name, whether there is one or not.

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::crd::{GROUP, SETTINGS_KIND, SETTINGS_PLURAL, VERSION};
use micold_core::fleet::daemon_instance::{Role, WorkerSettingsRef, WorkerSettingsSpec};
use micold_core::fleet::store::StoreError;
use serde_json::{json, Value};

use super::crd::{objects_of, InstanceApi, InstanceError, FIELD_MANAGER};

/// One project's values as they are in the cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsView {
    /// The values.
    pub spec: WorkerSettingsSpec,
    /// The version that a later [`WorkerSettingsApi::patch`] can require.
    pub version: String,
}

/// Why a write failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The object exists, or is no longer at the version that the write required.
    Conflict,
    /// There is no such object.
    NotFound,
    /// Anything else, as the API said it. The write may have landed.
    Other(String),
}

/// The orchestrator's rights on `WorkerSettings`.
pub trait WorkerSettingsApi: Send + Sync {
    /// The object `name`, if any. One that does not parse is an error, not none.
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<SettingsView>, String>>;
    /// Create `name` with `spec`.
    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a WorkerSettingsSpec,
    ) -> BoxFuture<'a, Result<(), SettingsError>>;
    /// Merge `spec` (RFC 7386: null removes a field, a list is replaced whole) into the spec of
    /// `name` while it is at `version`.
    fn patch<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        spec: &'a Value,
    ) -> BoxFuture<'a, Result<(), SettingsError>>;
    /// Delete `name`.
    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), SettingsError>>;
}

/// Which object has the values of the project a worker's daemon works on.
pub trait SettingsOfWorker: Send + Sync {
    /// Its name; `None` when no worker has the daemon. Blocks on the store.
    fn settings_of(&self, daemon: &str) -> Result<Option<String>, StoreError>;
}

/// Give each worker instance of `workers`, by its name, the reference to its project's object, if
/// it was made before there were any (research R1). One that failed does not keep the others.
pub async fn refer_to_settings(
    instances: &dyn InstanceApi,
    workers: &[(String, String)],
) -> Result<(), String> {
    let mut failed = Ok(());
    for (instance, settings) in workers {
        let done = match instances.get(instance).await {
            Ok(Some(view))
                if view.spec.role == Role::Worker && view.spec.worker_settings_ref.is_none() =>
            {
                let reference = WorkerSettingsRef {
                    name: settings.clone(),
                };
                let set = instances.set_worker_settings(instance, &reference).await;
                match set {
                    Ok(()) | Err(InstanceError::NotFound) => Ok(()),
                    Err(error) => Err(format!("{error:?}")),
                }
            }
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = done {
            failed = Err(format!("instance {instance}: {error}"));
        }
    }
    failed
}

/// [`WorkerSettingsApi`] over `kube`.
pub struct KubeWorkerSettings {
    api: kube::Api<kube::api::DynamicObject>,
}

impl KubeWorkerSettings {
    /// The objects of `namespace`.
    pub fn new(client: kube::Client, namespace: &str) -> Self {
        Self {
            api: objects_of(client, namespace, SETTINGS_KIND, SETTINGS_PLURAL),
        }
    }
}

fn settings_error(error: kube::Error) -> SettingsError {
    match &error {
        kube::Error::Api(status) if status.code == 409 => SettingsError::Conflict,
        kube::Error::Api(status) if status.code == 404 => SettingsError::NotFound,
        _ => SettingsError::Other(error.to_string()),
    }
}

impl WorkerSettingsApi for KubeWorkerSettings {
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<SettingsView>, String>> {
        Box::pin(async move {
            let Some(object) = self.api.get_opt(name).await.map_err(|e| e.to_string())? else {
                return Ok(None);
            };
            let spec = object.data.get("spec").cloned().unwrap_or_default();
            Ok(Some(SettingsView {
                spec: serde_json::from_value(spec)
                    .map_err(|e| format!("worker settings {name} do not parse: {e}"))?,
                version: object.metadata.resource_version.unwrap_or_default(),
            }))
        })
    }

    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a WorkerSettingsSpec,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            let object: kube::api::DynamicObject = serde_json::from_value(json!({
                "apiVersion": format!("{GROUP}/{VERSION}"),
                "kind": SETTINGS_KIND,
                "metadata": {"name": name},
                "spec": spec,
            }))
            .map_err(|e| SettingsError::Other(e.to_string()))?;
            let params = kube::api::PostParams {
                field_manager: Some(FIELD_MANAGER.to_owned()),
                ..Default::default()
            };
            let created = self.api.create(&params, &object).await;
            created.map(|_| ()).map_err(settings_error)
        })
    }

    fn patch<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        spec: &'a Value,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            let body = json!({"metadata": {"resourceVersion": version}, "spec": spec});
            let params = kube::api::PatchParams {
                field_manager: Some(FIELD_MANAGER.to_owned()),
                ..Default::default()
            };
            let patched = self
                .api
                .patch(name, &params, &kube::api::Patch::Merge(&body))
                .await;
            patched.map(|_| ()).map_err(settings_error)
        })
    }

    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            let deleted = self
                .api
                .delete(name, &kube::api::DeleteParams::default())
                .await;
            deleted.map(|_| ()).map_err(settings_error)
        })
    }
}
