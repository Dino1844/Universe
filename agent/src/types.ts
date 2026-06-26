export interface AgentTool {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
  execute(params: Record<string, unknown>, signal?: AbortSignal): Promise<ToolResult>;
}

export interface ToolResult {
  content: string;
  isError?: boolean;
}

export interface ContextItem {
  type: "url" | "repo" | "path";
  value: string;
}

export interface AgentTask {
  prompt: string;
  context: ContextItem[];
  apiKey: string;
  baseUrl: string;
  model: string;
}

export interface Knowledge {
  title: string;
  summary: string;
  key_points: string[];
  details: string;
}

export interface AgentResult {
  knowledge: Knowledge;
  tokenUsage: { input: number; output: number };
  durationMs: number;
}

export type StreamEvent =
  | { type: "stream"; text: string }
  | { type: "tool_call"; name: string; args: Record<string, unknown> }
  | { type: "tool_result"; name: string; summary: string; isError?: boolean }
  | { type: "done"; result: AgentResult }
  | { type: "error"; message: string };
