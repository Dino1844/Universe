import { execSync } from "child_process";
import type { AgentTool, ToolResult } from "../types";

export function createSearchTool(): AgentTool {
  return {
    name: "search",
    description:
      "Search for a text pattern or regex in files within a directory using ripgrep. Returns matching lines with file paths and line numbers.",
    parameters: {
      type: "object",
      properties: {
        pattern: {
          type: "string",
          description: "The text or regex pattern to search for.",
        },
        path: {
          type: "string",
          description: "Directory path to search within.",
        },
        include: {
          type: "string",
          description:
            'Optional glob pattern to filter files (e.g., "*.ts", "*.py"). Default: all files.',
        },
      },
      required: ["pattern", "path"],
    },
    async execute(params: Record<string, unknown>): Promise<ToolResult> {
      const pattern = params.pattern as string;
      const searchPath = params.path as string;
      const include = params.include as string | undefined;

      try {
        let cmd = `rg --no-heading --line-number --max-count 50 --max-columns 200`;
        if (include) {
          cmd += ` --glob '${include.replace(/'/g, "'\\''")}'`;
        }
        cmd += ` '${pattern.replace(/'/g, "'\\''")}' '${searchPath.replace(/'/g, "'\\''")}'`;

        const output = execSync(cmd, {
          encoding: "utf-8",
          timeout: 30000,
          maxBuffer: 1024 * 1024,
        });

        const lines = output.split("\n").filter(Boolean);
        if (lines.length === 0) {
          return { content: "No matches found." };
        }
        const truncated =
          lines.length >= 50
            ? `\n... (showing first 50 matches)`
            : "";
        return { content: lines.join("\n") + truncated };
      } catch (err: unknown) {
        const msg = err instanceof Error ? err.message : String(err);
        if (msg.includes("No matches") || (err as { status?: number })?.status === 1) {
          return { content: "No matches found." };
        }
        return { content: `Search error: ${msg}`, isError: true };
      }
    },
  };
}
