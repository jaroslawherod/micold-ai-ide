//! An in-memory [`InstanceApi`] for the `crd` backend's tests (#2689, T015): what the orchestrator
//! creates, suspends and deletes, and a hook to play the listener writing a status.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::{DaemonInstanceSpec, DaemonInstanceStatus};

use micold_core::fleet::daemon_instance::DaemonTemplateSpec;

use super::crd::{InstanceApi, InstanceError, InstanceView, TemplateApi};

/// `DaemonInstance`s in memory.
#[derive(Default)]
pub struct FakeInstances {
    objects: Mutex<BTreeMap<String, InstanceView>>,
    creates: Mutex<u32>,
    down: Mutex<bool>,
    silent: Mutex<bool>,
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
