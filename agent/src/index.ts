import { agentLoop } from "./agent-loop";
import type { AgentTask, StreamEvent } from "./types";

async function main() {
  const inputChunks: string[] = [];

  process.stdin.setEncoding("utf-8");
  for await (const chunk of process.stdin) {
    inputChunks.push(chunk as string);
  }

  const raw = inputChunks.join("");
  let task: AgentTask;
  try {
    task = JSON.parse(raw);
  } catch {
    const errEvent: StreamEvent = {
      type: "error",
      message: "Invalid JSON input on stdin",
    };
    process.stdout.write(JSON.stringify(errEvent) + "\n");
    process.exit(1);
  }

  const emit = (event: StreamEvent) => {
    process.stdout.write(JSON.stringify(event) + "\n");
  };

  try {
    const result = await agentLoop(task, emit);
    emit({ type: "done", result });
  } catch (err: unknown) {
    const msg = err instanceof Error ? err.message : String(err);
    emit({ type: "error", message: msg });
    process.exit(1);
  }
}

main();
