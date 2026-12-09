// The kit's hooks for OpenCode: the state of the project at the start of
// each session (scripts/status.py, in the system prompt), and the refusal
// of a pull request whose change has no code review recorded
// (scripts/review.py gate), as Claude Code's hooks do. OpenCode reads
// AGENTS.md and the skills in .claude/skills by itself. Plain JavaScript,
// with no package to install; each part lets everything through when its
// script is missing (an old branch) or fails.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";

function python(dir, args, input) {
  return spawnSync("python3", args, { cwd: dir, input, encoding: "utf8", timeout: 30000 });
}

export const ProjectKit = async ({ worktree, directory }) => {
  const dir = worktree || directory;
  const states = new Map();          // one state per session, so the prompt stays the same within it
  return {
    "experimental.chat.system.transform": async (input, output) => {
      if (!existsSync(join(dir, "scripts/status.py"))) return;
      const key = input.sessionID || "";
      if (!states.has(key)) {
        const run = python(dir, ["scripts/status.py"]);
        states.set(key, `${run.stdout || ""}${run.stderr || ""}`.trim());
      }
      if (states.get(key)) output.system.push(states.get(key));
    },
    "tool.execute.before": async (input, output) => {
      if (input.tool !== "bash" || !existsSync(join(dir, "scripts/review.py"))) return;
      const run = python(dir, ["scripts/review.py", "gate"], JSON.stringify({ command: output.args?.command || "" }));
      if (run.status === 2) throw new Error((run.stderr || "Pull request refused: no code review recorded").trim());
    },
  };
};
