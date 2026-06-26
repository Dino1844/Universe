import type { AgentTool } from "../types";
import { createReadTool } from "./read";
import { createSearchTool } from "./search";
import { createFetchUrlTool } from "./fetch-url";
import { createWriteKnowledgeTool } from "./write-knowledge";

export function createTools(): AgentTool[] {
  return [
    createReadTool(),
    createSearchTool(),
    createFetchUrlTool(),
    createWriteKnowledgeTool(),
  ];
}
