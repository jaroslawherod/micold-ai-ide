# MCP `create_session`, `create_worktree`
Input schema adds `"structured": {"type": "boolean", "description": "Run Claude Code as a structured session. Omitted: structured for Claude Code, terminal otherwise. false: terminal."}`. Non-boolean is rejected with a reason. Result unchanged.
