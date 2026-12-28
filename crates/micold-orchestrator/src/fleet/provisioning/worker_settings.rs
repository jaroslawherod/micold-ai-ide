//! The orchestrator's side of `WorkerSettings` (#2996, research R1): the values a user confirmed for
//! a project's workers. This is the only place that writes the kind; the listener reads it. Worker
//! instances refer to their project's object by name, whether there is one or not.

use std::future::Future;
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::coordination::worker_settings_view::Setting;
use micold_core::coordination::worker_tuning::proposal::patch_of;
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
    /// The object exists, or is no longer at the version that the write required. That can be the
    /// write's own doing: the client sends one again that was answered with 429, 503 or 504.
    Conflict,
    /// There is no such object.
    NotFound,
    /// The API refused it, and why: nothing was written.
    Refused(String),
    /// Anything else, as the API said it. The write may have landed.
    Other(String),
}

/// The orchestrator's rights on `WorkerSettings`.
pub trait WorkerSettingsApi: Send + Sync {
    /// The object `name`, if any. One that does not parse is an error, not none.
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<SettingsView>, String>>;
    /// Create `name` with `spec`. It is refused when the cluster does not have the kind, or one that
    /// is older than a memory request in `spec`.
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
    /// Write `fence`, which no fence before had, on `name` while it is at `version`: a write that
    /// required this version or an older one cannot land any more (research R8).
    fn fence<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        fence: &'a str,
    ) -> BoxFuture<'a, Result<(), SettingsError>>;
    /// Delete `name`.
    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), SettingsError>>;
}

/// The annotation that a fence changes.
const FENCE: &str = "micold.dev/fence";

/// How long one call may take; what became of a write is unknown then.
const CALL_LIMIT: Duration = Duration::from_secs(3);

/// How often a fence is tried again on an object that something else changed meanwhile.
const FENCES: u32 = 5;

/// Why [`write_change`] did not store a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStored {
    /// The object is no longer as it was seen: something else changed it, or this write did, when
    /// the client sent it twice. [`settle_change`] finds out.
    Changed,
    /// The API refused it, and why: nothing was written.
    Refused(String),
    /// It is not known whether it landed, or still will: [`settle_change`] finds out.
    Unclear(String),
}

async fn in_time<T>(
    call: impl Future<Output = Result<T, SettingsError>>,
) -> Result<T, SettingsError> {
    let late = |_| SettingsError::Other("the cluster did not answer in time".to_owned());
    tokio::time::timeout(CALL_LIMIT, call).await.map_err(late)?
}

/// Write what `spec` has of `setting`, and its changes, into the object `name`, which was seen as
/// `seen` (research R8): it lands only on that.
pub async fn write_change(
    api: &dyn WorkerSettingsApi,
    name: &str,
    seen: Option<&SettingsView>,
    setting: &Setting,
    spec: &WorkerSettingsSpec,
) -> Result<(), NotStored> {
    let written = match seen {
        Some(seen) => {
            let patch = patch_of(setting, spec);
            in_time(api.patch(name, &seen.version, &patch)).await
        }
        None => in_time(api.create(name, spec)).await,
    };
    written.map_err(|error| match error {
        SettingsError::Conflict | SettingsError::NotFound => NotStored::Changed,
        SettingsError::Refused(why) => NotStored::Refused(why),
        SettingsError::Other(why) => NotStored::Unclear(why),
    })
}

/// Whether the write of `change` for `setting` of `project` landed in the object `name`. `false`
/// also means that it cannot land any more: the object is fenced, or made without a value. The
/// error is that neither is known.
pub async fn settle_change(
    api: &dyn WorkerSettingsApi,
    (name, project): (&str, &str),
    setting: &Setting,
    change: &str,
) -> Result<bool, String> {
    for _ in 0..FENCES {
        let seen = in_time(async { api.get(name).await.map_err(SettingsError::Other) });
        let fenced = match seen.await.map_err(|error| format!("{error:?}"))? {
            Some(seen) => {
                let mut changes = seen.spec.changes.iter();
                if changes.any(|c| c.setting == setting.as_str() && c.id == change) {
                    return Ok(true);
                }
                in_time(api.fence(name, &seen.version, change)).await
            }
            None => {
                let empty = WorkerSettingsSpec {
                    project: project.to_owned(),
                    ..WorkerSettingsSpec::default()
                };
                in_time(api.create(name, &empty)).await
            }
        };
        match fenced {
            Ok(()) => return Ok(false),
            Err(SettingsError::Conflict | SettingsError::NotFound) => {}
            Err(error) => return Err(format!("{error:?}")),
        }
    }
    Err("the object changes all the time".to_owned())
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

    async fn merge(
        &self,
        name: &str,
        params: kube::api::PatchParams,
        body: Value,
    ) -> Result<(), SettingsError> {
        let params = kube::api::PatchParams {
            field_manager: Some(FIELD_MANAGER.to_owned()),
            ..params
        };
        let patched = self
            .api
            .patch(name, &params, &kube::api::Patch::Merge(&body))
            .await;
        patched.map(|_| ()).map_err(settings_error)
    }
}

fn settings_error(error: kube::Error) -> SettingsError {
    match &error {
        kube::Error::Api(status) if status.code == 409 => SettingsError::Conflict,
        kube::Error::Api(status) if status.code == 404 => SettingsError::NotFound,
        // These two say nothing of what became of the request.
        kube::Error::Api(status)
            if (400..500).contains(&status.code) && !matches!(status.code, 408 | 429) =>
        {
            SettingsError::Refused(status.message.clone())
        }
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
            let error_of = |error| match settings_error(error) {
                SettingsError::NotFound => SettingsError::Refused(
                    "the WorkerSettings kind is not installed, or the namespace is gone".to_owned(),
                ),
                other => other,
            };
            if spec.memory_request.is_some() {
                // A create has no field validation, and an older kind drops the field in silence.
                let tried = kube::api::PostParams {
                    dry_run: true,
                    ..params.clone()
                };
                let tried = self.api.create(&tried, &object).await.map_err(error_of)?;
                if tried.data.pointer("/spec/memoryRequest").is_none() {
                    return Err(SettingsError::Refused(
                        "its WorkerSettings kind has no memoryRequest: the administrator has to \
                         apply the CustomResourceDefinitions of this release"
                            .to_owned(),
                    ));
                }
            }
            let created = self.api.create(&params, &object).await;
            created.map(|_| ()).map_err(error_of)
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
            // Of a kind that is older than a value, the API would drop that and say nothing.
            let strict = kube::api::PatchParams::default().validation_strict();
            self.merge(name, strict, body).await
        })
    }

    fn fence<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        fence: &'a str,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            let annotations = json!({ FENCE: fence });
            let metadata = json!({"resourceVersion": version, "annotations": annotations});
            let params = kube::api::PatchParams::default();
            self.merge(name, params, json!({ "metadata": metadata }))
                .await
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
