//! An in-memory [`InstanceApi`] for the `crd` backend's tests (#2689, T015): what the orchestrator
//! creates, suspends and deletes, and a hook to play the listener writing a status.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, Role, WorkerSettingsRef,
    WorkerSettingsSpec,
};
use serde_json::Value;

use super::crd::{InstanceApi, InstanceError, InstanceView, TemplateApi};
use super::worker_settings::{SettingsError, SettingsView, WorkerSettingsApi};

/// `DaemonInstance`s in memory.
#[derive(Default)]
pub struct FakeInstances {
    objects: Mutex<BTreeMap<String, InstanceView>>,
    creates: Mutex<u32>,
    down: Mutex<bool>,
    silent: Mutex<bool>,
    referred: Mutex<Vec<String>>,
}

impl FakeInstances {
    /// An empty API.
    pub fn new() -> Self {
        Self::default()
    }

    /// Play the listener: write `status` on `name`.
    pub fn set_status(&self, name: &str, status: DaemonInstanceStatus) {
        if let Some(view) = self.objects.lock().unwrap().get_mut(name) {
            view.status = Some(status);
        }
    }

    /// The instance `name`, as stored.
    pub fn instance(&self, name: &str) -> Option<InstanceView> {
        self.objects.lock().unwrap().get(name).cloned()
    }

    /// Every instance, by name.
    pub fn all(&self) -> Vec<(String, InstanceView)> {
        let objects = self.objects.lock().unwrap();
        objects
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// The instances that were given a reference after they were made, one entry a patch.
    pub fn referred(&self) -> Vec<String> {
        self.referred.lock().unwrap().clone()
    }

    /// `name` as an orchestrator of before #2996 made it: it refers to no values.
    pub fn forget_reference(&self, name: &str) {
        if let Some(view) = self.objects.lock().unwrap().get_mut(name) {
            view.spec.worker_settings_ref = None;
        }
    }

    /// How many creates succeeded.
    pub fn creates(&self) -> u32 {
        *self.creates.lock().unwrap()
    }

    /// Make every call fail (the API server cannot be reached).
    pub fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }

    /// Make every `list` wait for an answer until this is taken back.
    pub fn set_silent(&self, silent: bool) {
        *self.silent.lock().unwrap() = silent;
    }

    fn check(&self) -> Result<(), String> {
        if *self.down.lock().unwrap() {
            Err("the API server cannot be reached".into())
        } else {
            Ok(())
        }
    }
}

impl InstanceApi for FakeInstances {
    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a DaemonInstanceSpec,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            self.check().map_err(InstanceError::Other)?;
            let mut objects = self.objects.lock().unwrap();
            if objects.contains_key(name) {
                return Err(InstanceError::AlreadyExists);
            }
            objects.insert(
                name.to_owned(),
                InstanceView {
                    spec: spec.clone(),
                    status: None,
                    generation: 1,
                },
            );
            *self.creates.lock().unwrap() += 1;
            Ok(())
        })
    }

    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<InstanceView>, String>> {
        Box::pin(async move {
            self.check()?;
            Ok(self.instance(name))
        })
    }

    fn set_suspended<'a>(
        &'a self,
        name: &'a str,
        suspended: bool,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            self.check().map_err(InstanceError::Other)?;
            match self.objects.lock().unwrap().get_mut(name) {
                Some(view) => {
                    if view.spec.suspended != suspended {
                        view.generation += 1;
                    }
                    view.spec.suspended = suspended;
                    Ok(())
                }
                None => Err(InstanceError::NotFound),
            }
        })
    }

    fn set_worker_settings<'a>(
        &'a self,
        name: &'a str,
        settings: &'a WorkerSettingsRef,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            self.check().map_err(InstanceError::Other)?;
            let mut objects = self.objects.lock().unwrap();
            let view = objects.get_mut(name).ok_or(InstanceError::NotFound)?;
            // As the CRD's rules have it.
            let set = view.spec.worker_settings_ref.as_ref();
            if view.spec.role != Role::Worker || set.is_some_and(|s| s != settings) {
                return Err(InstanceError::Other("the change is not allowed".into()));
            }
            view.spec.worker_settings_ref = Some(settings.clone());
            view.generation += 1;
            self.referred.lock().unwrap().push(name.to_owned());
            Ok(())
        })
    }

    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            self.check().map_err(InstanceError::Other)?;
            match self.objects.lock().unwrap().remove(name) {
                Some(_) => Ok(()),
                None => Err(InstanceError::NotFound),
            }
        })
    }

    fn list(&self) -> BoxFuture<'_, Result<Vec<(String, InstanceView)>, String>> {
        Box::pin(async move {
            while *self.silent.lock().unwrap() {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            self.check()?;
            Ok(self.all())
        })
    }
}

/// `DaemonTemplate`s in memory (#2460, T017).
#[derive(Default)]
pub struct FakeTemplates {
    templates: Mutex<BTreeMap<String, DaemonTemplateSpec>>,
    down: Mutex<bool>,
}

impl FakeTemplates {
    /// No template.
    pub fn new() -> Self {
        Self::default()
    }

    /// Install `spec` as `name`.
    pub fn put(&self, name: &str, spec: DaemonTemplateSpec) {
        self.templates.lock().unwrap().insert(name.to_owned(), spec);
    }

    /// Make every call fail, as an unreachable API server would.
    pub fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }
}

impl TemplateApi for FakeTemplates {
    fn get<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<DaemonTemplateSpec>, String>> {
        let got = if *self.down.lock().unwrap() {
            Err("the API server is down".to_owned())
        } else {
            Ok(self.templates.lock().unwrap().get(name).cloned())
        };
        Box::pin(async move { got })
    }
}

/// `WorkerSettings` in memory (#2996).
#[derive(Default)]
pub struct FakeWorkerSettings {
    objects: Mutex<BTreeMap<String, (WorkerSettingsSpec, u64)>>,
    writes: Mutex<u64>,
    down: Mutex<bool>,
}

impl FakeWorkerSettings {
    /// No values.
    pub fn new() -> Self {
        Self::default()
    }

    /// The object `name`, as an administrator writes it.
    pub fn put(&self, name: &str, spec: WorkerSettingsSpec) {
        let version = self.next();
        let mut objects = self.objects.lock().unwrap();
        objects.insert(name.to_owned(), (spec, version));
    }

    /// The names of the objects.
    pub fn names(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    /// Make every call fail, as an unreachable API server would.
    pub fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }

    fn next(&self) -> u64 {
        let mut writes = self.writes.lock().unwrap();
        *writes += 1;
        *writes
    }

    fn check(&self) -> Result<(), String> {
        if *self.down.lock().unwrap() {
            Err("the API server is down".to_owned())
        } else {
            Ok(())
        }
    }
}

/// `patch` merged into `target` as RFC 7386 has it.
fn merge(target: &mut Value, patch: &Value) {
    let Some(patch) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Default::default());
    }
    let fields = target.as_object_mut().expect("an object");
    for (key, value) in patch {
        if value.is_null() {
            fields.remove(key);
        } else {
            merge(fields.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

impl WorkerSettingsApi for FakeWorkerSettings {
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<SettingsView>, String>> {
        Box::pin(async move {
            self.check()?;
            let objects = self.objects.lock().unwrap();
            Ok(objects.get(name).map(|(spec, version)| SettingsView {
                spec: spec.clone(),
                version: version.to_string(),
            }))
        })
    }

    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a WorkerSettingsSpec,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            self.check().map_err(SettingsError::Other)?;
            if self.objects.lock().unwrap().contains_key(name) {
                return Err(SettingsError::Conflict);
            }
            self.put(name, spec.clone());
            Ok(())
        })
    }

    fn patch<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        spec: &'a Value,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            self.check().map_err(SettingsError::Other)?;
            let next = self.next();
            let mut objects = self.objects.lock().unwrap();
            let (stored, at) = objects.get_mut(name).ok_or(SettingsError::NotFound)?;
            if at.to_string() != version {
                return Err(SettingsError::Conflict);
            }
            let refused = |e: serde_json::Error| SettingsError::Other(e.to_string());
            let mut merged = serde_json::to_value(&*stored).map_err(refused)?;
            merge(&mut merged, spec);
            *stored = serde_json::from_value(merged).map_err(refused)?;
            *at = next;
            Ok(())
        })
    }

    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            self.check().map_err(SettingsError::Other)?;
            let gone = self.objects.lock().unwrap().remove(name);
            gone.map(|_| ()).ok_or(SettingsError::NotFound)
        })
    }
}
