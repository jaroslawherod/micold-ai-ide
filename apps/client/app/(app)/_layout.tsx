// Every route in this group needs a session (FR-008); sign-in and the dev spike sit outside it.
// An agent's request for a confirmation shows over whichever of these pages is open (#2816 FR-007),
// and stays while the user moves between them.
import React from "react";
import { Slot } from "expo-router";
import { AuthGate } from "../../src/features/access/AuthGate";
import { ConfirmationHost } from "../../src/features/sessions/ConfirmationHost";

export default function ProtectedLayout() {
  return (
    <AuthGate>
      <Slot />
      <ConfirmationHost />
    </AuthGate>
  );
}
