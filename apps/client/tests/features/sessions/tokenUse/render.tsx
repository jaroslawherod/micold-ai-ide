// The page Token use of a project or a coordinator against the fake backend, for the tests beside it.
import React from "react";
import { act } from "@testing-library/react-native";
import type { TokenSubject, TokenUseView } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { TokenUsePage, type TokenUsePageProps } from "../../../../src/features/sessions/tokenUse/TokenUsePage";
import { renderWithApi } from "../../../support/renderWithApi";

export const APP = "remote:github.com/acme-org/app";
export const PROJECT: TokenSubject = { kind: "project", id: APP };
export const COORDINATOR: TokenSubject = { kind: "coordinator", id: "use-removed" };

export const settle = () => act(async () => void (await new Promise((r) => setTimeout(r, 0))));

/** Shows the page of `subject`; `change` edits the view the mock answers with. */
export async function show(subject: TokenSubject, props: Partial<TokenUsePageProps> = {}, change: (view: TokenUseView) => TokenUseView = (v) => v) {
  const mock = createMockApi();
  const real = mock.api.orchestrator.getTokenUse.bind(mock.api.orchestrator);
  const asked = jest.fn(async (s: TokenSubject, period: Parameters<typeof real>[1]) => change(await real(s, period)));
  mock.api.orchestrator.getTokenUse = asked;
  const calls = { onBack: jest.fn(), onOpen: jest.fn(), onSort: jest.fn(), onPeriod: jest.fn() };
  await renderWithApi(
    <SnapshotProvider>
      <TokenUsePage subject={subject} sort="total" period="d30" {...calls} {...props} />
    </SnapshotProvider>,
    mock,
  ).view;
  await settle();
  return { mock, asked, ...calls };
}
