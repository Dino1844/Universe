import type { AgentTool, ToolResult, Knowledge } from "../types";

let capturedKnowledge: Knowledge | null = null;

export function getCapturedKnowledge(): Knowledge | null {
  return capturedKnowledge;
}

export function resetCapturedKnowledge(): void {
  capturedKnowledge = null;
}

export function createWriteKnowledgeTool(): AgentTool {
  return {
    name: "write_knowledge",
    description:
      "Call this tool to output the final extracted knowledge. This signals the end of the agent run. " +
      "Provide a structured knowledge entry with title, summary, key points, and detailed explanation.",
    parameters: {
      type: "object",
      properties: {
        title: {
          type: "string",
          description: "A concise title for this knowledge entry.",
        },
        summary: {
          type: "string",
          description: "A 2-3 sentence summary of the key knowledge.",
        },
        key_points: {
          type: "array",
          items: { type: "string" },
          description: "A list of the most important takeaways (3-7 points).",
        },
        details: {
          type: "string",
          description:
            "Detailed explanation in markdown format, including code examples if relevant.",
        },
      },
      required: ["title", "summary", "key_points", "details"],
    },
    async execute(params: Record<string, unknown>): Promise<ToolResult> {
      capturedKnowledge = {
        title: params.title as string,
        summary: params.summary as string,
        key_points: params.key_points as string[],
        details: params.details as string,
      };
      return { content: "Knowledge captured successfully. Agent run complete." };
    },
  };
}
