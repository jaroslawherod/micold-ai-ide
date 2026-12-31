//! What a project's settings show of its combined flow (#3061 US3, FR-019, FR-020), read out of the
//! bundle that a start of a task would take.

use serde::Deserialize;
use serde_json::Value;

use super::task_flow::{FlowNames, TaskFlow};
use crate::platform::client_api::project_flow::{
    FlowLayer, ProjectFlow, ProjectFlowAction, ProjectFlowStep,
};
use crate::platform::client_api::task_steps::StepPart;

/// A step as the combined flow has it (`micold-flow combine`).
#[derive(Deserialize)]
struct Combined {
    id: String,
    name: String,
    kind: String,
    layer: FlowLayer,
    part: StepPart,
    when: When,
}

#[derive(Deserialize)]
struct When {
    paths: Vec<String>,
    labels: Vec<String>,
    flow: Option<FlowNames>,
}

fn step_of(step: Value) -> Result<ProjectFlowStep, serde_json::Error> {
    let Combined {
        id,
        name,
        kind,
        layer,
        part,
        when,
    } = serde_json::from_value(step)?;
    Ok(ProjectFlowStep {
        id,
        name,
        kind,
        layer,
        part,
        paths: when.paths,
        labels: when.labels,
        flow: FlowNames::of(when.flow),
    })
}

/// The settings' view of `flow`, combined from the files of `commit` of the harness repository
/// `repository`. An error names a step that this release cannot read.
pub fn shown(
    flow: TaskFlow,
    commit: String,
    repository: String,
    has_files: bool,
) -> Result<ProjectFlow, serde_json::Error> {
    let actions = flow.actions.into_iter().map(|action| {
        let steps = action.steps.into_iter().map(step_of);
        Ok(ProjectFlowAction {
            action: action.action,
            column: action.column,
            skipped: action.skipped,
            steps: steps.collect::<Result<_, serde_json::Error>>()?,
        })
    });
    Ok(ProjectFlow::Combined {
        commit,
        repository,
        has_files,
        worker_prompt: flow.worker_prompt.form,
        flows: flow.flows,
        actions: actions.collect::<Result<_, serde_json::Error>>()?,
        warnings: flow.warnings,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn flow(step: Value) -> TaskFlow {
        let text = json!({
            "format": 1, "framework": 1, "release": "0.1.0", "commit": "c", "preset": "light",
            "worker_prompt": {"form": "addition", "text": "Speak plainly."}, "index": "", "agents": "",
            "actions": [{"action": "check", "column": "implement", "skipped": null, "steps": [step]}],
            "mcp": {}, "files": {}, "warnings": ["w"],
        });
        TaskFlow::read(&text.to_string()).unwrap()
    }

    /// FR-019: a step has its kind, its layer and each of its conditions.
    #[test]
    fn a_step_has_its_kind_layer_and_conditions() {
        let step = json!({"id": "check/1", "name": "test", "kind": "command", "layer": "project",
            "part": "replace", "when": {"paths": ["src/**"], "labels": [], "flow": "default"}});
        let flow = shown(flow(step), "c".into(), "app".into(), true).unwrap();
        let shown = serde_json::to_value(flow).unwrap();
        assert_eq!(shown["kind"], "combined");
        assert_eq!(shown["worker_prompt"], "addition");
        assert_eq!(shown["warnings"], json!(["w"]));
        assert_eq!(
            shown["actions"],
            json!([{"action": "check", "column": "implement", "steps": [{"id": "check/1", "name": "test",
                "kind": "command", "layer": "project", "part": "replace", "paths": ["src/**"], "labels": [],
                "flow": ["default"]}]}])
        );
    }

    /// #3062 FR-015: the flows of a step, one name or several, and those of the preset.
    #[test]
    fn a_step_has_each_of_its_flows_and_the_preset_its_names() {
        for (when, flows) in [
            (json!(["bug", "chore"]), json!(["bug", "chore"])),
            (json!("design"), json!(["design"])),
        ] {
            let step = json!({"id": "build/1", "name": "fix", "kind": "prompt", "layer": "preset",
                "part": "default", "when": {"paths": [], "labels": [], "flow": when}});
            let mut flow = flow(step);
            flow.flows = vec!["bug".into(), "design".into()];
            let shown = shown(flow, "c".into(), "app".into(), false).unwrap();
            let shown = serde_json::to_value(shown).unwrap();
            assert_eq!(shown["flows"], json!(["bug", "design"]));
            assert_eq!(shown["actions"][0]["steps"][0]["flow"], flows);
        }
    }

    /// A step of another format is no flow with that step left out.
    #[test]
    fn a_step_that_cannot_be_read_is_an_error() {
        let flow = shown(flow(json!({})), "c".into(), "app".into(), true);
        assert!(flow.is_err());
    }
}
