//! Permission prompts of a structured session on `/api/ws` (#2061 M3c, contracts/structured-ws.md
//! *Permission prompts*): the wire shape of a daemon's [`PermissionRequest`], its resolution, and
//! the client's answer, with their conversions to and from the daemon protocol.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::platform::protocol::messages::{
    PermissionRequest, PromptChoice, QuestionAnswer, Resolution,
};
use crate::sessions::structured::permission::RequestKind;

/// A pending permission prompt, shown under its tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermissionPrompt {
    /// The prompt's id on its daemon, named by `answer_permission`.
    pub id: u64,
    /// The tool call it belongs to: the transcript entry it is shown under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    /// The tool asking.
    pub tool_name: String,
    /// The tool's input as JSON text, perhaps cut.
    pub input_preview: String,
    /// Whether `input_preview` was cut.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub input_truncated: bool,
    /// What is asked.
    pub ask: PromptAsk,
    /// The rule Always allow would add, as a sentence; absent when it is not offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always_allow: Option<String>,
}

/// What a [`PermissionPrompt`] asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PromptAsk {
    /// May this tool call run? Allow, Always allow or Deny.
    Tool,
    /// Leave plan mode with this plan?
    PlanApproval {
        /// The plan, markdown.
        plan: String,
    },
    /// Answer these questions.
    Question {
        /// The questions, in order.
        questions: Vec<PromptQuestion>,
    },
}

/// One question of a question prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptQuestion {
    /// A short heading.
    pub header: String,
    /// The question.
    pub text: String,
    /// The options' labels and descriptions.
    pub options: Vec<PromptOption>,
    /// Several options may be chosen.
    pub multi_select: bool,
}

/// One option of a [`PromptQuestion`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptOption {
    /// The label, sent back as the answer.
    pub label: String,
    /// Empty when there is none.
    pub description: String,
}

/// The user's answer to a [`PermissionPrompt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PermissionChoice {
    /// Run the tool call.
    Allow,
    /// Run it, and this session's later identical calls.
    AlwaysAllow,
    /// Do not run it; the agent is told `message`, or a standard one.
    Deny {
        /// What the agent is told.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// Approve the plan, for Accept edits (`true`) or Default.
    ApprovePlan {
        /// Leave plan mode for Accept edits.
        accept_edits: bool,
    },
    /// Stay in plan mode; the agent is told `note`, or a standard one.
    KeepPlanning {
        /// What the agent is told.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// One answer per question, in order.
    Answer {
        /// The answers.
        answers: Vec<PromptAnswer>,
    },
    /// Answer no question.
    DeclineQuestion,
}

/// The answer to one question: chosen labels, a free answer, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptAnswer {
    /// The chosen options' labels.
    #[serde(default)]
    pub labels: Vec<String>,
    /// A free answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// How a permission prompt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionResolution {
    /// Allowed once.
    Allowed,
    /// Allowed, and later identical calls too.
    AllowedAlways,
    /// Denied.
    Denied,
    /// The plan was approved.
    PlanApproved,
    /// The agent stays in plan mode.
    KeptPlanning,
    /// The questions were answered.
    Answered,
    /// The questions were declined.
    Declined,
    /// It could no longer be answered (the turn, process or session ended).
    Withdrawn,
}

impl From<&PermissionRequest> for PermissionPrompt {
    fn from(request: &PermissionRequest) -> Self {
        Self {
            id: request.id.0,
            tool_use_id: request.tool_use_id.clone(),
            tool_name: request.tool_name.clone(),
            input_preview: request.input_preview.clone(),
            input_truncated: request.input_bytes > request.input_preview.len() as u64,
            ask: match &request.kind {
                RequestKind::Tool => PromptAsk::Tool,
                RequestKind::PlanApproval { plan } => {
                    PromptAsk::PlanApproval { plan: plan.clone() }
                }
                RequestKind::Question { questions } => PromptAsk::Question {
                    questions: questions
                        .iter()
                        .map(|q| PromptQuestion {
                            header: q.header.clone(),
                            text: q.text.clone(),
                            options: q
                                .options
                                .iter()
                                .map(|o| PromptOption {
                                    label: o.label.clone(),
                                    description: o.description.clone(),
                                })
                                .collect(),
                            multi_select: q.multi_select,
                        })
                        .collect(),
                },
            },
            always_allow: request.always_allow.clone(),
        }
    }
}

impl From<PermissionChoice> for PromptChoice {
    fn from(choice: PermissionChoice) -> Self {
        match choice {
            PermissionChoice::Allow => Self::Allow,
            PermissionChoice::AlwaysAllow => Self::AlwaysAllow,
            PermissionChoice::Deny { message } => Self::Deny { message },
            PermissionChoice::ApprovePlan { accept_edits } => Self::ApprovePlan { accept_edits },
            PermissionChoice::KeepPlanning { note } => Self::KeepPlanning { note },
            PermissionChoice::Answer { answers } => Self::Answer {
                answers: answers
                    .into_iter()
                    .map(|a| QuestionAnswer {
                        labels: a.labels,
                        other: a.other,
                    })
                    .collect(),
            },
            PermissionChoice::DeclineQuestion => Self::DeclineQuestion,
        }
    }
}

impl From<Resolution> for PermissionResolution {
    fn from(resolution: Resolution) -> Self {
        match resolution {
            Resolution::Allowed => Self::Allowed,
            Resolution::AllowedAlways => Self::AllowedAlways,
            Resolution::Denied => Self::Denied,
            Resolution::PlanApproved { .. } => Self::PlanApproved,
            Resolution::KeptPlanning => Self::KeptPlanning,
            Resolution::Answered => Self::Answered,
            Resolution::Declined => Self::Declined,
            Resolution::Withdrawn { .. } => Self::Withdrawn,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::protocol::messages::PromptId;
    use crate::sessions::session::SessionId;
    use crate::sessions::structured::permission::{Question, QuestionOption};
    use serde_json::json;

    fn request(kind: RequestKind, preview: &str, bytes: u64) -> PermissionRequest {
        PermissionRequest {
            id: PromptId(7),
            session: SessionId::new(),
            tool_use_id: Some("toolu_1".into()),
            tool_name: "Bash".into(),
            input_preview: preview.into(),
            input_bytes: bytes,
            kind,
            always_allow: None,
        }
    }

    #[test]
    fn a_tool_request_becomes_a_prompt_flagged_cut_only_when_cut() {
        let whole = PermissionPrompt::from(&request(RequestKind::Tool, "{}", 2));
        assert_eq!(
            serde_json::to_value(&whole).unwrap(),
            json!({"id":7,"tool_use_id":"toolu_1","tool_name":"Bash","input_preview":"{}",
                "ask":{"kind":"tool"}})
        );
        let cut = PermissionPrompt::from(&request(RequestKind::Tool, "{", 900));
        assert!(cut.input_truncated);
    }

    #[test]
    fn a_question_request_keeps_its_questions_in_order() {
        let kind = RequestKind::Question {
            questions: vec![Question {
                header: "Db".into(),
                text: "Which?".into(),
                options: vec![
                    QuestionOption {
                        label: "pg".into(),
                        description: String::new(),
                    },
                    QuestionOption {
                        label: "sqlite".into(),
                        description: "small".into(),
                    },
                ],
                multi_select: false,
            }],
        };
        let prompt = PermissionPrompt::from(&request(kind, "{}", 2));
        assert_eq!(
            serde_json::to_value(&prompt.ask).unwrap(),
            json!({"kind":"question","questions":[{"header":"Db","text":"Which?",
                "options":[{"label":"pg","description":""},{"label":"sqlite","description":"small"}],
                "multi_select":false}]})
        );
    }

    #[test]
    fn each_choice_maps_to_the_daemons_choice() {
        let cases = [
            (json!({"kind":"allow"}), PromptChoice::Allow),
            (json!({"kind":"always_allow"}), PromptChoice::AlwaysAllow),
            (
                json!({"kind":"deny","message":"no"}),
                PromptChoice::Deny {
                    message: Some("no".into()),
                },
            ),
            (
                json!({"kind":"approve_plan","accept_edits":true}),
                PromptChoice::ApprovePlan { accept_edits: true },
            ),
            (
                json!({"kind":"keep_planning"}),
                PromptChoice::KeepPlanning { note: None },
            ),
            (
                json!({"kind":"answer","answers":[{"labels":["pg"]}]}),
                PromptChoice::Answer {
                    answers: vec![QuestionAnswer {
                        labels: vec!["pg".into()],
                        other: None,
                    }],
                },
            ),
            (
                json!({"kind":"decline_question"}),
                PromptChoice::DeclineQuestion,
            ),
        ];
        for (value, want) in cases {
            let choice: PermissionChoice =
                serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(serde_json::to_value(&choice).unwrap(), value);
            assert_eq!(PromptChoice::from(choice), want);
        }
    }

    #[test]
    fn a_withdrawn_or_approved_resolution_drops_its_detail() {
        use crate::platform::protocol::messages::WithdrawReason;
        use crate::sessions::session::PermissionMode;
        assert_eq!(
            PermissionResolution::from(Resolution::Withdrawn {
                reason: WithdrawReason::TurnEnded
            }),
            PermissionResolution::Withdrawn
        );
        assert_eq!(
            PermissionResolution::from(Resolution::PlanApproved {
                mode: PermissionMode::Default
            }),
            PermissionResolution::PlanApproved
        );
        assert_eq!(
            serde_json::to_value(PermissionResolution::AllowedAlways).unwrap(),
            json!("allowed_always")
        );
    }
}
