import Anthropic from "@anthropic-ai/sdk";
import type { AgentTool } from "./types";

interface LlmMessage {
  role: "user" | "assistant";
  content: string | Anthropic.ContentBlockParam[];
}

interface LlmResponse {
  stopReason: string;
  text: string;
  toolUseBlocks: Array<{
    id: string;
    name: string;
    input: Record<string, unknown>;
  }>;
  usage: { input: number; output: number };
}

export async function streamAnthropic(
  apiKey: string,
  baseUrl: string,
  model: string,
  systemPrompt: string,
  messages: LlmMessage[],
  tools: AgentTool[],
  signal?: AbortSignal
): Promise<LlmResponse> {
  const clientOpts: Record<string, unknown> = { apiKey };
  if (baseUrl) {
    clientOpts.baseURL = baseUrl;
  }
  const client = new Anthropic(clientOpts as ConstructorParameters<typeof Anthropic>[0]);

  const toolDefs: Anthropic.Tool[] = tools.map((t) => ({
    name: t.name,
    description: t.description,
    input_schema: t.parameters as Anthropic.Tool.InputSchema,
  }));

  const response = await client.messages.create(
    {
      model,
      max_tokens: 8192,
      system: systemPrompt,
      messages: messages as Anthropic.MessageParam[],
      tools: toolDefs.length > 0 ? toolDefs : undefined,
    },
    { signal }
  );

  let text = "";
  const toolUseBlocks: LlmResponse["toolUseBlocks"] = [];
  let usage = { input: 0, output: 0 };

  for (const block of response.content) {
    if (block.type === "text") {
      text += block.text;
    } else if (block.type === "tool_use") {
      toolUseBlocks.push({
        id: block.id,
        name: block.name,
        input: block.input as Record<string, unknown>,
      });
    }
  }

  usage = {
    input: response.usage.input_tokens,
    output: response.usage.output_tokens,
  };

  return {
    stopReason: response.stop_reason ?? "end_turn",
    text,
    toolUseBlocks,
    usage,
  };
}
