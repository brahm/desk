// The kit's hooks for OpenCode: the state of the project in the system
// prompt of each call to the model (scripts/status.py), and the refusal of
// a pull request whose change has no code review recorded
// (scripts/review.py gate), as Claude Code's hooks do. OpenCode reads
// AGENTS.md and the skills in .claude/skills by itself. Plain JavaScript,
// with no package to install; each part lets everything through when its
// script is missing (an old branch) or fails.
//
// OpenCode 2 runs `setup` (its plugin API, where `Plugin.define` returns
// the object as it is); OpenCode 1 runs `server`, from 1.18.29 on.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";

function root(cwd) {
  const git = spawnSync("git", ["rev-parse", "--show-toplevel"], { cwd, encoding: "utf8" });
  return git.status === 0 ? git.stdout.trim() : cwd;
}

function python(dir, args, input) {
  return spawnSync("python3", args, { cwd: dir, input, encoding: "utf8", timeout: 30000 });
}

// The state of the project, once per session, so that the prompt stays the same within it.
function stateOf(dir, states, session) {
  if (!existsSync(join(dir, "scripts/status.py"))) return "";
  if (!states.has(session)) {
    const run = python(dir, ["scripts/status.py"]);
    states.set(session, `${run.stdout || ""}${run.stderr || ""}`.trim());
  }
  return states.get(session);
}

// Throws when the command opens or readies a pull request without a code review recorded.
function gate(dir, command) {
  if (!existsSync(join(dir, "scripts/review.py"))) return;
  const run = python(dir, ["scripts/review.py", "gate"], JSON.stringify({ command: command || "" }));
  if (run.status === 2) throw new Error((run.stderr || "Pull request refused: no code review recorded").trim());
}

export default {
  id: "project-kit",

  async setup(ctx) {
    const dir = root(ctx.location?.project?.directory || ctx.location?.directory || process.cwd());
    const states = new Map();
    await ctx.session.hook("context", (event) => {
      const text = stateOf(dir, states, event.sessionID || "");
      if (text) event.system.push({ type: "text", text });
    });
    await ctx.tool.hook("execute.before", (event) => {
      if (event.tool === "shell" || event.tool === "bash") gate(dir, event.input?.command);   // "shell" in OpenCode 2
    });
  },

  async server({ worktree, directory }) {
    const dir = worktree || directory;
    const states = new Map();
    return {
      "experimental.chat.system.transform": async (input, output) => {
        const text = stateOf(dir, states, input.sessionID || "");
        if (text) output.system.push(text);
      },
      "tool.execute.before": async (input, output) => {
        if (input.tool === "bash") gate(dir, output.args?.command);
      },
    };
  },
};
