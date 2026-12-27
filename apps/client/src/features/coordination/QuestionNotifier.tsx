// Notifies about questions on the screen that mounts it (#2989 FR-014): the desk, "All sessions" and Settings,
// each under its own snapshot. Shows nothing itself.
import { useQuestionNotifications } from "./useQuestionNotifications";

export function QuestionNotifier(): null {
  useQuestionNotifications();
  return null;
}
