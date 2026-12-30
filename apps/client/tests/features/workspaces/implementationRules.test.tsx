// #3160 US3: a project's implementation rules beside its other settings.
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { localeStore } from "../../../src/i18n/localeStore";
import { openSettings } from "../../support/settings";
import { PROJECT } from "../../support/workerTuning";

jest.setTimeout(20_000);
beforeEach(() => localeStore.getState().setLocale("en"));

const field = () => screen.getByTestId(`rules-text-${PROJECT}`);
const press = (testID: string) => act(async () => void fireEvent.press(screen.getByTestId(testID)));
const type = (text: string) => act(async () => void fireEvent.changeText(field(), text));

it("saves the rules, and keeps the draft when another window saved first", async () => {
  const mock = createMockApi();
  await openSettings(mock);
  await type("Write the test first.");
  await press(`rules-save-${PROJECT}`);
  expect((await mock.api.orchestrator.implementationRules(PROJECT)).text).toBe("Write the test first.");

  await type("Mine.");
  mock.control.setRules(PROJECT, "Theirs.");
  await press(`rules-save-${PROJECT}`);
  expect(screen.getByTestId(`rules-conflict-${PROJECT}`)).toBeTruthy();
  expect(field().props.value).toBe("Mine.");
  expect((await mock.api.orchestrator.implementationRules(PROJECT)).text).toBe("Theirs.");
});

it("cancels a draft, and overwrites or reloads after a conflict", async () => {
  const mock = createMockApi();
  await openSettings(mock);
  await type("Gone.");
  await press(`rules-cancel-${PROJECT}`);
  expect(field().props.value).toBe("");

  await type("Mine.");
  mock.control.setRules(PROJECT, "Theirs.");
  await press(`rules-save-${PROJECT}`);
  await press(`rules-conflict-${PROJECT}-overwrite`);
  await press(`rules-conflict-${PROJECT}-confirm-confirm`);
  expect((await mock.api.orchestrator.implementationRules(PROJECT)).text).toBe("Mine.");

  await type("Again.");
  mock.control.setRules(PROJECT, "Newest.");
  await press(`rules-save-${PROJECT}`);
  await press(`rules-conflict-${PROJECT}-reload`);
  await press(`rules-conflict-${PROJECT}-confirm-confirm`);
  expect(field().props.value).toBe("Newest.");
});
