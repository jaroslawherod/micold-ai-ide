//! An in-memory [`InstanceApi`] for the `crd` backend's tests (#2689, T015): what the orchestrator
//! creates, suspends and deletes, and a hook to play the listener writing a status.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, Role, WorkerSettingsRef,
    WorkerSettingsSpec,
};
use serde_json::Value;

use super::crd::{InstanceApi, InstanceError, InstanceView, KeepLastSizeError, TemplateApi};
use super::worker_settings::{SettingsError, SettingsView, WorkerSettingsApi};

/// What happens to a patch of `keepLastSize` (#3079).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepFault {
    /// The server says no.
    Refused,
    /// A CRD without the field: it is dropped, and the caller reads that from the answer.
    Dropped,
    /// No answer, and the patch is not done.
    LostNotDone,
    /// No answer, and the patch is done.
    LostDone,
}

/// `DaemonInstance`s in memory.
#[derive(Default)]
pub struct FakeInstances {
    objects: Mutex<BTreeMap<String, InstanceView>>,
    creates: Mutex<u32>,
    down: Mutex<bool>,
    silent: Mutex<bool>,
    referred: Mutex<Vec<String>>,
    keep_fault: Mutex<Option<KeepFault>>,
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

    /// `name` is being deleted, and the listener's finalizer still holds it.
    pub fn set_deleting(&self, name: &str) {
        if let Some(view) = self.objects.lock().unwrap().get_mut(name) {
            view.deleting = true;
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

    /// Fail every patch of `keepLastSize` as `fault` says, until this is taken back.
    pub fn set_keep_fault(&self, fault: Option<KeepFault>) {
        *self.keep_fault.lock().unwrap() = fault;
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
                    deleting: false,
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

    fn set_keep_last_size<'a>(
        &'a self,
        name: &'a str,
        keep: bool,
    ) -> BoxFuture<'a, Result<(), KeepLastSizeError>> {
        Box::pin(async move {
            self.check().map_err(KeepLastSizeError::Unclear)?;
            let fault = *self.keep_fault.lock().unwrap();
            let lost = || KeepLastSizeError::Unclear("no answer".into());
            match fault {
                Some(KeepFault::Refused) => {
                    return Err(KeepLastSizeError::Refused(
                        "the change is not allowed".into(),
                    ));
                }
                // An unset field that is dropped reads as it was meant.
                Some(KeepFault::Dropped) if keep => {
                    return Err(KeepLastSizeError::Refused(
                        "the CRD has no keepLastSize".into(),
                    ));
                }
                Some(KeepFault::LostNotDone) => return Err(lost()),
                _ => {}
            }
            let mut objects = self.objects.lock().unwrap();
            let view = objects
                .get_mut(name)
                .ok_or_else(|| KeepLastSizeError::Refused(format!("{name} not found")))?;
            if view.spec.keep_last_size != keep {
                view.generation += 1;
            }
            view.spec.keep_last_size = keep;
            match fault {
                Some(KeepFault::LostDone) => Err(lost()),
                _ => Ok(()),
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

/// What becomes of a write when the API server goes away around it (#2996, research R8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// It never lands.
    Before,
    /// It landed; only the answer is lost.
    AnswerLost,
    /// It is still on its way: [`FakeWorkerSettings::land_late`] brings it in.
    Late,
    /// It lands once [`FakeWorkerSettings::set_silent`] lets the API answer again; that goes silent,
    /// not away.
    Slow,
    /// It landed, the answer was lost, and the client sent it again: the answer is that of the
    /// second one. The API stays.
    SentAgain,
    /// Something else changed every object just before it. The API stays.
    Overtaken,
}

type Write = Box<dyn FnOnce(&FakeWorkerSettings) -> Result<(), SettingsError> + Send>;

/// `WorkerSettings` in memory (#2996).
#[derive(Default)]
pub struct FakeWorkerSettings {
    objects: Mutex<BTreeMap<String, (WorkerSettingsSpec, u64)>>,
    fences: Mutex<BTreeMap<String, String>>,
    writes: Mutex<u64>,
    down: Mutex<bool>,
    silent: Mutex<bool>,
    refusing: Mutex<bool>,
    fault: Mutex<Option<Fault>>,
    late: Mutex<Option<Write>>,
    asked: Mutex<BTreeSet<String>>,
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

    /// The names of the objects that were asked for, there or not.
    pub fn asked(&self) -> BTreeSet<String> {
        self.asked.lock().unwrap().clone()
    }

    /// Make every call fail, as an unreachable API server would.
    pub fn set_down(&self, down: bool) {
        *self.down.lock().unwrap() = down;
    }

    /// The values of the object `name`.
    pub fn spec(&self, name: &str) -> Option<WorkerSettingsSpec> {
        let objects = self.objects.lock().unwrap();
        objects.get(name).map(|(spec, _)| spec.clone())
    }

    /// The last fence of the object `name`.
    pub fn fence_of(&self, name: &str) -> Option<String> {
        self.fences.lock().unwrap().get(name).cloned()
    }

    /// Answer no call at all.
    pub fn set_silent(&self, silent: bool) {
        *self.silent.lock().unwrap() = silent;
    }

    /// Refuse every write, as without the right to it.
    pub fn set_refusing(&self, refusing: bool) {
        *self.refusing.lock().unwrap() = refusing;
    }

    /// The API goes away around the next write, as `fault` says, until [`Self::set_down`] brings
    /// it back.
    pub fn break_at_write(&self, fault: Fault) {
        *self.fault.lock().unwrap() = Some(fault);
    }

    /// The write that was on its way arrives: what came of it.
    pub fn land_late(&self) -> Result<(), SettingsError> {
        let late = self.late.lock().unwrap().take();
        late.expect("a write is on its way")(self)
    }

    async fn reached(&self) {
        while *self.silent.lock().unwrap() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    async fn write(&self, write: Write) -> Result<(), SettingsError> {
        self.reached().await;
        self.check().map_err(SettingsError::Other)?;
        if *self.refusing.lock().unwrap() {
            return Err(SettingsError::Refused("forbidden".to_owned()));
        }
        let Some(fault) = self.fault.lock().unwrap().take() else {
            return write(self);
        };
        if fault == Fault::Slow {
            self.set_silent(true);
            self.reached().await;
            return write(self);
        }
        if fault == Fault::SentAgain {
            write(self)?;
            return Err(SettingsError::Conflict);
        }
        if fault == Fault::Overtaken {
            let version = self.next();
            let mut objects = self.objects.lock().unwrap();
            objects.values_mut().for_each(|(_, at)| *at = version);
            drop(objects);
            return write(self);
        }
        self.set_down(true);
        match fault {
            Fault::Before | Fault::Slow | Fault::SentAgain | Fault::Overtaken => {}
            Fault::AnswerLost => write(self)?,
            Fault::Late => *self.late.lock().unwrap() = Some(write),
        }
        Err(SettingsError::Other("the connection was lost".to_owned()))
    }

    /// Change the object `name` while it is at `version`.
    fn change(
        &self,
        name: &str,
        version: &str,
        change: impl FnOnce(&mut WorkerSettingsSpec) -> Result<(), SettingsError>,
    ) -> Result<(), SettingsError> {
        let next = self.next();
        let mut objects = self.objects.lock().unwrap();
        let (stored, at) = objects.get_mut(name).ok_or(SettingsError::NotFound)?;
        if at.to_string() != version {
            return Err(SettingsError::Conflict);
        }
        change(stored)?;
        *at = next;
        Ok(())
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
            self.asked.lock().unwrap().insert(name.to_owned());
            self.reached().await;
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
        let (name, spec) = (name.to_owned(), spec.clone());
        Box::pin(self.write(Box::new(move |fake| {
            if fake.spec(&name).is_some() {
                return Err(SettingsError::Conflict);
            }
            fake.put(&name, spec);
            Ok(())
        })))
    }

    fn patch<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        spec: &'a Value,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        let (name, version, patch) = (name.to_owned(), version.to_owned(), spec.clone());
        Box::pin(self.write(Box::new(move |fake| {
            let refused = |e: serde_json::Error| SettingsError::Refused(e.to_string());
            fake.change(&name, &version, |stored| {
                let mut merged = serde_json::to_value(&*stored).map_err(refused)?;
                merge(&mut merged, &patch);
                *stored = serde_json::from_value(merged).map_err(refused)?;
                Ok(())
            })
        })))
    }

    fn fence<'a>(
        &'a self,
        name: &'a str,
        version: &'a str,
        fence: &'a str,
    ) -> BoxFuture<'a, Result<(), SettingsError>> {
        let (name, version, fence) = (name.to_owned(), version.to_owned(), fence.to_owned());
        Box::pin(self.write(Box::new(move |fake| {
            fake.change(&name, &version, |_| Ok(()))?;
            fake.fences.lock().unwrap().insert(name, fence);
            Ok(())
        })))
    }

    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), SettingsError>> {
        Box::pin(async move {
            self.check().map_err(SettingsError::Other)?;
            if *self.refusing.lock().unwrap() {
                return Err(SettingsError::Refused("forbidden".to_owned()));
            }
            let gone = self.objects.lock().unwrap().remove(name);
            gone.map(|_| ()).ok_or(SettingsError::NotFound)
        })
    }
}
