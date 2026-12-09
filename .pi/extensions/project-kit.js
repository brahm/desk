// The kit's hooks for Pi: the state of the project when a session starts
// (scripts/status.py), and the refusal of a pull request whose change has
// no code review recorded (scripts/review.py gate), as Claude Code's hooks
// do. Pi loads it once the project is trusted. Plain JavaScript, with no
// package to install; each part lets everything through when its script is
// missing (an old branch) or fails.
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

export default function (pi) {
  let told = false;
  pi.on("session_start", () => { told = false; });

  pi.on("before_agent_start", (_event, ctx) => {
    if (told) return undefined;
    told = true;
    const dir = root(ctx.cwd);
    if (!existsSync(join(dir, "scripts/status.py"))) return undefined;
    const run = python(dir, ["scripts/status.py"]);
    const text = `${run.stdout || ""}${run.stderr || ""}`.trim();
    if (!text) return undefined;
    return { message: { customType: "project-kit-status", content: text, display: false } };
  });

  pi.on("tool_call", (event, ctx) => {
    if (event.toolName !== "bash") return undefined;
    const dir = root(ctx.cwd);
    if (!existsSync(join(dir, "scripts/review.py"))) return undefined;
    const run = python(dir, ["scripts/review.py", "gate"], JSON.stringify({ command: event.input.command || "" }));
    if (run.status !== 2) return undefined;
    return { block: true, reason: (run.stderr || "Pull request refused: no code review recorded").trim() };
  });
}
