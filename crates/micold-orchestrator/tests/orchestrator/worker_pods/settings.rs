//! The project's values and the workers' instances (#2996 M1): the reference to them, also on an
//! instance from before the upgrade, and their end with the project.

use micold_core::fleet::daemon_instance::worker_settings::settings_name;
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;

use super::*;

fn values(project: &str) -> (String, WorkerSettingsSpec) {
    let spec = WorkerSettingsSpec {
        project: project.to_owned(),
        ..WorkerSettingsSpec::default()
    };
    (settings_name(TenantId::default().as_str(), project), spec)
}

/// Research R1: a worker's instance names the values of its project from the start; one that was
/// made before there were any gets the name when the orchestrator starts, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_refers_to_the_values_of_its_project_also_after_an_upgrade() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let started = stand
        .call(&office, "start_task", json!({"task": task}))
        .await;
    started.unwrap();
    let row = stand
        .worker_when("the worker runs", |w| w.state == WorkerState::Running)
        .await;
    let name = instance_name(&row.instance.unwrap());
    let instances = Arc::clone(&stand.listener.instances);
    let named = |name: &str| {
        let view = instances.instance(name).unwrap();
        view.spec.worker_settings_ref.map(|r| r.name)
    };
    let (settings, _) = values(A);
    assert_eq!(named(&name), Some(settings.clone()));
    assert_eq!(named(&instance_name(&office.daemon)), None);
    assert_eq!(instances.referred(), Vec::<String>::new());

    instances.forget_reference(&name);
    let _stand = stand.restart().await;
    until("the instance refers to the values", async || {
        named(&name).is_some()
    })
    .await;
    assert_eq!(named(&name), Some(settings));
    assert_eq!(instances.referred(), [name], "patched once");
    assert_eq!(named(&instance_name(&office.daemon)), None);
}

/// Spec, *Edge Cases*: a removed project takes its values along, also when the cluster does not
/// answer at first; those of other projects stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_project_takes_its_values_along() {
    let stand = Stand::start().await;
    let settings = Arc::clone(&stand.listener.settings);
    let gone = "remote:github.com/acme/gone";
    let mut ws = stand.api.client().await;
    let made = ws
        .ask(
            json!({"id":1,"type":"update_project","project":gone,"patch":{"default_branch":"main"}}),
        )
        .await;
    assert_eq!(made["type"], "project_registry", "{made}");
    let (gone_name, spec) = values(gone);
    settings.put(&gone_name, spec);
    let (kept, spec) = values(A);
    settings.put(&kept, spec);

    let refused = ws
        .ask(json!({"id":2,"type":"delete_project","project":gone,"remove_credentials":["x"]}))
        .await;
    assert_eq!(refused["reason"], "credentials_changed", "{refused}");
    settings.set_down(true);
    let deleted = ws
        .ask(json!({"id":3,"type":"delete_project","project":gone}))
        .await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    tokio::time::sleep(LOOK * 3).await;
    assert_eq!(settings.names().len(), 2, "the cluster does not answer");
    settings.set_down(false);
    until("its values are gone", async || {
        !settings.names().contains(&gone_name)
    })
    .await;
    assert_eq!(settings.names(), [kept]);
}
