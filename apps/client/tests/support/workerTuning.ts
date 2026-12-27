// A coordinator's proposal and its question, for the component tests (#2996 M9).
import type { QuestionRow, WorkerProposal } from "@micold/protocol";

export const PROJECT = "remote:github.com/acme-org/app";

export const proposalRow = (coordinator: string, id: string, over: Partial<WorkerProposal> = {}): WorkerProposal => ({
  id,
  project: PROJECT,
  setting: "memory",
  old_value: "4Gi",
  new_value: "8Gi",
  reason: "The build was killed while linking.",
  evidence: [{ id: "e1", kind: "out_of_memory", count: 3, first_at: 1, last_at: 60, measured: "2 killed", value_in_force: "4Gi", task: "t1" }, { id: "e2", kind: "memory_use", count: 1, first_at: 1, last_at: 60, measured: "3891Mi", value_in_force: "4Gi" }],
  user_asked: false,
  affects: { workers: 2, restarts: 1 },
  coordinator,
  created_at: 1,
  state: "open",
  ...over,
});

export const proposalQuestion = (proposal: WorkerProposal, over: Partial<QuestionRow> = {}): QuestionRow => ({
  request_id: proposal.id,
  coordinator: proposal.coordinator,
  asker_session: "s1",
  subject: "server subject",
  body: proposal.reason,
  options: ["Confirm", "Decline"],
  created_at: 1,
  escalated: true,
  user_only: true,
  status: "pending",
  proposal,
  ...over,
});
