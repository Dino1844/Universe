import * as fs from "fs";
import * as path from "path";
import type { AgentTool, ToolResult } from "../types";

export function createReadTool(): AgentTool {
  return {
    name: "read",
    description:
      "Read the contents of a file from disk. Returns the file content as text. Supports optional offset and limit for reading portions of large files.",
    parameters: {
      type: "object",
      properties: {
        path: {
          type: "string",
          description: "Absolute or relative path to the file to read.",
        },
        offset: {
          type: "number",
          description: "Line number to start reading from (1-indexed). Default: 1.",
        },
        limit: {
          type: "number",
          description: "Maximum number of lines to read. Default: 500.",
        },
      },
      required: ["path"],
    },
    async execute(params: Record<string, unknown>): Promise<ToolResult> {
      const filePath = params.path as string;
      const offset = (params.offset as number) ?? 1;
      const limit = (params.limit as number) ?? 500;

      try {
        const resolved = path.resolve(filePath);
        const stat = fs.statSync(resolved);
        if (stat.isDirectory()) {
          const entries = fs.readdirSync(resolved).slice(0, 100);
          return { content: `Directory listing of ${resolved}:\n${entries.join("\n")}` };
        }
        const raw = fs.readFileSync(resolved, "utf-8");
        const lines = raw.split("\n");
        const start = Math.max(0, offset - 1);
        const slice = lines.slice(start, start + limit);
        const numbered = slice
          .map((line, i) => `${start + i + 1}\t${line}`)
          .join("\n");
        const truncated =
          start + limit < lines.length
            ? `\n... (${lines.length - start - limit} more lines)`
            : "";
        return { content: numbered + truncated };
      } catch (err: unknown) {
        const msg = err instanceof Error ? err.message : String(err);
        return { content: `Error reading file: ${msg}`, isError: true };
      }
    },
  };
}
