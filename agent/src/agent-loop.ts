import { streamAnthropic } from "./llm";
import { createTools } from "./tools";
import { getCapturedKnowledge, resetCapturedKnowledge } from "./tools/write-knowledge";
import type { AgentTask, AgentResult, StreamEvent, AgentTool, ToolResult } from "./types";

const SYSTEM_PROMPT = `You are a knowledge extraction agent. Your job is to:

1. Understand the user's prompt and the context they provide (URLs, code repositories, file paths).
2. Use your tools to read and explore the provided context:
   - Use "fetch_url" to retrieve content from web URLs
   - Use "read" to read files from code repositories or paths
   - Use "search" to find relevant code or text within directories
3. Extract the key knowledge relevant to the user's prompt.
4. When you have gathered enough information, call "write_knowledge" to output a structured knowledge entry.

Guidelines:
- Focus on extracting knowledge that directly answers the user's question or relates to their topic.
- Include code examples when the context involves code.
- Be thorough but concise in your summary.
- The "details" field should be in markdown format with code blocks where appropriate.
- Always call "write_knowledge" when done. This is your primary output mechanism.`;

interface LlmMessage {
  role: "user" | "assistant";
  content: string | Array<
    | { type: "text"; text: string }
    | { type: "tool_use"; id: string; name: string; input: Record<string, unknown> }
    | { type: "tool_result"; tool_use_id: string; content: string; is_error?: boolean }
  >;
}

function buildUserMessage(task: AgentTask): string {
  const contextDesc =
    task.context.length > 0
      ? "\n\nContext provided:\n" +
        task.context
          .map((c) => {
            switch (c.type) {
              case "url":
                return `- URL: ${c.value}`;
              case "repo":
                return `- Code repository: ${c.value}`;
              case "path":
                return `- File/path: ${c.value}`;
              default:
                return `- ${c.type}: ${c.value}`;
            }
          })
          .join("\n")
      : "";

  return `Please extract knowledge about the following topic:\n\n${task.prompt}${contextDesc}\n\nExplore the context, gather information, and call write_knowledge when done.`;
}

export async function agentLoop(
  task: AgentTask,
  emit: (event: StreamEvent) => void,
  signal?: AbortSignal
): Promise<AgentResult> {
  const startTime = Date.now();
  const tools = createTools();
  resetCapturedKnowledge();

  let totalInput = 0;
  let totalOutput = 0;
  const maxTurns = 15;

  const messages: LlmMessage[] = [
    { role: "user", content: buildUserMessage(task) },
  ];

  for (let turn = 0; turn < maxTurns; turn++) {
    if (signal?.aborted) {
      break;
    }

    const response = await streamAnthropic(
      task.apiKey,
      task.baseUrl,
      task.model,
      SYSTEM_PROMPT,
      messages,
      tools,
      signal
    );

    totalInput += response.usage.input;
    totalOutput += response.usage.output;

    if (response.text) {
      emit({ type: "stream", text: response.text });
    }

    const knowledge = getCapturedKnowledge();
    if (knowledge) {
      return {
        knowledge,
        tokenUsage: { input: totalInput, output: totalOutput },
        durationMs: Date.now() - startTime,
      };
    }

    if (response.toolUseBlocks.length === 0) {
      const fallback = {
        title: "Agent Response",
        summary: response.text || "No knowledge extracted.",
        key_points: [],
        details: response.text || "The agent did not produce structured output.",
      };
      return {
        knowledge: fallback,
        tokenUsage: { input: totalInput, output: totalOutput },
        durationMs: Date.now() - startTime,
      };
    }

    const assistantContent: Array<
      | { type: "text"; text: string }
      | { type: "tool_use"; id: string; name: string; input: Record<string, unknown> }
    > = [];

    if (response.text) {
      assistantContent.push({ type: "text", text: response.text });
    }
    for (const block of response.toolUseBlocks) {
      assistantContent.push({
        type: "tool_use",
        id: block.id,
        name: block.name,
        input: block.input,
      });
    }

    messages.push({ role: "assistant", content: assistantContent });

    const toolResults: Array<{
      type: "tool_result";
      tool_use_id: string;
      content: string;
      is_error?: boolean;
    }> = [];

    for (const block of response.toolUseBlocks) {
      emit({ type: "tool_call", name: block.name, args: block.input });

      const tool = tools.find((t) => t.name === block.name);
      let result: ToolResult;
      if (!tool) {
        result = { content: `Unknown tool: ${block.name}`, isError: true };
      } else {
        result = await tool.execute(block.input, signal);
      }

      const chars = Array.from(result.content);
      const summary =
        chars.length > 200
          ? chars.slice(0, 200).join("") + "..."
          : result.content;
      emit({
        type: "tool_result",
        name: block.name,
        summary,
        isError: result.isError,
      });

      toolResults.push({
        type: "tool_result",
        tool_use_id: block.id,
        content: result.content,
        is_error: result.isError,
      });
    }

    messages.push({ role: "user", content: toolResults });

    const knowledgeAfterTools = getCapturedKnowledge();
    if (knowledgeAfterTools) {
      return {
        knowledge: knowledgeAfterTools,
        tokenUsage: { input: totalInput, output: totalOutput },
        durationMs: Date.now() - startTime,
      };
    }
  }

  const knowledge = getCapturedKnowledge();
  const fallback = knowledge ?? {
    title: "Agent Run Incomplete",
    summary: "The agent reached the maximum number of turns without completing.",
    key_points: [],
    details: "Max turns reached. Review the conversation for partial results.",
  };

  return {
    knowledge: fallback,
    tokenUsage: { input: totalInput, output: totalOutput },
    durationMs: Date.now() - startTime,
  };
}
