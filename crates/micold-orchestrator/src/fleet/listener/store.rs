//! The listener's view of the two custom kinds: list them, write an instance's status and
//! finalizer. `MemoryStore` is the test double; `KubeStore` the in-cluster adapter.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::crd::{
    GROUP, INSTANCE_KIND, INSTANCE_PLURAL, SETTINGS_KIND, SETTINGS_PLURAL, TEMPLATE_KIND,
    TEMPLATE_PLURAL, VERSION,
};
use micold_core::fleet::daemon_instance::names::FINALIZER;
use micold_core::fleet::daemon_instance::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, WorkerSettingsSpec,
};

use crate::fleet::provisioning::worker_settings::{KubeWorkerSettings, WorkerSettingsApi};

/// One `DaemonInstance` as the listener reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceObject {
    /// `metadata.name`.
    pub name: String,
    /// `metadata.uid`, for owner references.
    pub uid: String,
    /// `metadata.generation`.
    pub generation: i64,
    /// Whether `metadata.deletionTimestamp` is set.
    pub deleting: bool,
    /// Whether the listener's finalizer is on it.
    pub has_finalizer: bool,
    /// The spec.
    pub spec: DaemonInstanceSpec,
    /// The status, once written.
    pub status: Option<DaemonInstanceStatus>,
}

/// One `DaemonTemplate`.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateObject {
    /// `metadata.name`.
    pub name: String,
    /// `metadata.generation`.
    pub generation: i64,
    /// The spec.
    pub spec: DaemonTemplateSpec,
}

/// The custom resources of the sessions namespace.
pub trait InstanceStore: Send + Sync {
    /// Every instance.
    fn instances(&self) -> BoxFuture<'_, Result<Vec<InstanceObject>, String>>;
    /// Every template that parses.
    fn templates(&self) -> BoxFuture<'_, Result<Vec<TemplateObject>, String>>;
    /// The values of the `WorkerSettings` object `name` (#2996); `None` only when there is no such
    /// object. One that cannot be read, or not understood, is an error.
    fn worker_settings<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<WorkerSettingsSpec>, String>>;
    /// Write the status of `name`.
    fn set_status<'a>(
        &'a self,
        name: &'a str,
        status: &'a DaemonInstanceStatus,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// Add or remove the listener's finalizer on `name`.
    fn set_finalizer<'a>(&'a self, name: &'a str, on: bool) -> BoxFuture<'a, Result<(), String>>;
}

/// An in-memory store: the API server's delete-with-finalizer rule included.
#[derive(Default)]
pub struct MemoryStore {
    state: Mutex<(
        BTreeMap<String, InstanceObject>,
        BTreeMap<String, TemplateObject>,
    )>,
    /// The values by object name; `Err` while they cannot be read.
    settings: Mutex<BTreeMap<String, Result<WorkerSettingsSpec, String>>>,
}

impl MemoryStore {
    /// Add or replace a template.
    pub fn put_template(&self, name: &str, generation: i64, spec: DaemonTemplateSpec) {
        let template = TemplateObject {
            name: name.into(),
            generation,
            spec,
        };
        self.state.lock().unwrap().1.insert(name.into(), template);
    }

    /// Add or replace the values `name`; `Err` for an object that cannot be read.
    pub fn put_settings(&self, name: &str, values: Result<WorkerSettingsSpec, String>) {
        self.settings.lock().unwrap().insert(name.into(), values);
    }

    /// Create an instance named after its daemon id.
    pub fn create(&self, spec: DaemonInstanceSpec) -> String {
        let name = micold_core::fleet::daemon_instance::names::instance_name(&spec.daemon_id);
        let instance = InstanceObject {
            name: name.clone(),
            uid: format!("uid-{name}"),
            generation: 1,
            deleting: false,
            has_finalizer: false,
            spec,
            status: None,
        };
        self.state.lock().unwrap().0.insert(name.clone(), instance);
        name
    }

    /// Change `suspended`, bumping the generation.
    pub fn suspend(&self, name: &str, suspended: bool) {
        let mut state = self.state.lock().unwrap();
        if let Some(i) = state.0.get_mut(name) {
            i.spec.suspended = suspended;
            i.generation += 1;
        }
    }

    /// Change `keepLastSize` (#3079), bumping the generation.
    pub fn keep_last_size(&self, name: &str, keep: bool) {
        let mut state = self.state.lock().unwrap();
        if let Some(i) = state.0.get_mut(name) {
            i.spec.keep_last_size = keep;
            i.generation += 1;
        }
    }

    /// Delete: gone at once without a finalizer, else marked.
    pub fn delete(&self, name: &str) {
        let mut state = self.state.lock().unwrap();
        match state.0.get_mut(name) {
            Some(i) if i.has_finalizer => i.deleting = true,
            Some(_) => {
                state.0.remove(name);
            }
            None => {}
        }
    }

    /// The instance, if it exists.
    pub fn get(&self, name: &str) -> Option<InstanceObject> {
        self.state.lock().unwrap().0.get(name).cloned()
    }
}

impl InstanceStore for MemoryStore {
    fn instances(&self) -> BoxFuture<'_, Result<Vec<InstanceObject>, String>> {
        let list = self.state.lock().unwrap().0.values().cloned().collect();
        Box::pin(async move { Ok(list) })
    }

    fn templates(&self) -> BoxFuture<'_, Result<Vec<TemplateObject>, String>> {
        let list = self.state.lock().unwrap().1.values().cloned().collect();
        Box::pin(async move { Ok(list) })
    }

    fn worker_settings<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<WorkerSettingsSpec>, String>> {
        let found = self.settings.lock().unwrap().get(name).cloned();
        Box::pin(async move { found.transpose() })
    }

    fn set_status<'a>(
        &'a self,
        name: &'a str,
        status: &'a DaemonInstanceStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        let mut state = self.state.lock().unwrap();
        let done = match state.0.get_mut(name) {
            Some(i) => {
                i.status = Some(status.clone());
                Ok(())
            }
            None => Err(format!("{name} not found")),
        };
        Box::pin(async move { done })
    }

    fn set_finalizer<'a>(&'a self, name: &'a str, on: bool) -> BoxFuture<'a, Result<(), String>> {
        let mut state = self.state.lock().unwrap();
        if let Some(i) = state.0.get_mut(name) {
            i.has_finalizer = on;
            if !on && i.deleting {
                state.0.remove(name);
            }
        }
        Box::pin(async { Ok(()) })
    }
}

/// The in-cluster adapter over `kube`.
pub struct KubeStore {
    instances: kube::Api<kube::api::DynamicObject>,
    templates: kube::Api<kube::api::DynamicObject>,
    settings: KubeWorkerSettings,
}

/// The field manager of the listener's writes.
pub const FIELD_MANAGER: &str = "micold-listener";

fn dynamic_api(
    client: kube::Client,
    namespace: &str,
    kind: &str,
    plural: &str,
) -> kube::Api<kube::api::DynamicObject> {
    let gvk = kube::api::GroupVersionKind::gvk(GROUP, VERSION, kind);
    let resource = kube::api::ApiResource::from_gvk_with_plural(&gvk, plural);
    kube::Api::namespaced_with(client, namespace, &resource)
}

/// The `DaemonInstance` API in `namespace`, for the watch.
pub fn instances_api(client: kube::Client, namespace: &str) -> kube::Api<kube::api::DynamicObject> {
    dynamic_api(client, namespace, INSTANCE_KIND, INSTANCE_PLURAL)
}

/// The `DaemonTemplate` API in `namespace`, for the watch: a template edit rolls its instances
/// out (#2794 M2).
pub fn templates_api(client: kube::Client, namespace: &str) -> kube::Api<kube::api::DynamicObject> {
    dynamic_api(client, namespace, TEMPLATE_KIND, TEMPLATE_PLURAL)
}

/// The `WorkerSettings` API in `namespace`, for the watch: a new value reaches a pod that waits at
/// its gate at once (#2996).
pub fn settings_api(client: kube::Client, namespace: &str) -> kube::Api<kube::api::DynamicObject> {
    dynamic_api(client, namespace, SETTINGS_KIND, SETTINGS_PLURAL)
}

impl KubeStore {
    /// The store over `client` in `namespace`.
    pub fn new(client: kube::Client, namespace: &str) -> Self {
        Self {
            instances: instances_api(client.clone(), namespace),
            templates: templates_api(client.clone(), namespace),
            settings: KubeWorkerSettings::new(client, namespace),
        }
    }
}

fn field<T: serde::de::DeserializeOwned>(
    object: &kube::api::DynamicObject,
    key: &str,
) -> Option<T> {
    serde_json::from_value(object.data.get(key)?.clone()).ok()
}

impl InstanceStore for KubeStore {
    fn instances(&self) -> BoxFuture<'_, Result<Vec<InstanceObject>, String>> {
        Box::pin(async move {
            let list = self
                .instances
                .list(&kube::api::ListParams::default())
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .items
                .iter()
                .filter_map(|o| {
                    let m = &o.metadata;
                    Some(InstanceObject {
                        name: m.name.clone()?,
                        uid: m.uid.clone().unwrap_or_default(),
                        generation: m.generation.unwrap_or(0),
                        deleting: m.deletion_timestamp.is_some(),
                        has_finalizer: m.finalizers.iter().flatten().any(|f| f == FINALIZER),
                        spec: field(o, "spec")?,
                        status: field(o, "status"),
                    })
                })
                .collect())
        })
    }

    fn templates(&self) -> BoxFuture<'_, Result<Vec<TemplateObject>, String>> {
        Box::pin(async move {
            let list = self
                .templates
                .list(&kube::api::ListParams::default())
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .items
                .iter()
                .filter_map(|o| {
                    Some(TemplateObject {
                        name: o.metadata.name.clone()?,
                        generation: o.metadata.generation.unwrap_or(0),
                        spec: field(o, "spec")?,
                    })
                })
                .collect())
        })
    }

    fn worker_settings<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<WorkerSettingsSpec>, String>> {
        Box::pin(async move { Ok(self.settings.get(name).await?.map(|found| found.spec)) })
    }

    fn set_status<'a>(
        &'a self,
        name: &'a str,
        status: &'a DaemonInstanceStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "apiVersion": format!("{GROUP}/{VERSION}"),
                "kind": INSTANCE_KIND,
                "status": status,
            });
            let params = kube::api::PatchParams::apply(FIELD_MANAGER).force();
            self.instances
                .patch_status(name, &params, &kube::api::Patch::Apply(&body))
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    fn set_finalizer<'a>(&'a self, name: &'a str, on: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let current = self.instances.get(name).await.map_err(|e| e.to_string())?;
            let mut finalizers: Vec<String> = current
                .metadata
                .finalizers
                .unwrap_or_default()
                .into_iter()
                .filter(|f| f != FINALIZER)
                .collect();
            if on {
                finalizers.push(FINALIZER.to_owned());
            }
            let body = serde_json::json!({"metadata": {
                "finalizers": finalizers,
                "resourceVersion": current.metadata.resource_version,
            }});
            self.instances
                .patch(
                    name,
                    &kube::api::PatchParams::default(),
                    &kube::api::Patch::Merge(&body),
                )
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }
}
