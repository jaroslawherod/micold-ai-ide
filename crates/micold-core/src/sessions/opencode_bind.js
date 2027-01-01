// Written by Micold and loaded only into the OpenCode processes it starts. `session.created`
// reaches a plugin only from its own process, so what is recorded here is a conversation this
// session's CLI created, never a neighbour's or one started outside the app.
import { writeFileSync } from "node:fs"

export const MicoldBind = async () => {
  const file = process.env.MICOLD_BIND_FILE
  // A CLI started from inside this one must not answer for it.
  delete process.env.MICOLD_BIND_FILE
  return {
    event: async ({ event }) => {
      if (!file || event.type !== "session.created") return
      const info = event.properties?.info
      // A sub-agent's session is not the session's conversation.
      if (!info?.id || info.parentID) return
      try {
        // The first one stays.
        writeFileSync(file, info.id, { flag: "wx" })
      } catch {}
    },
  }
}
