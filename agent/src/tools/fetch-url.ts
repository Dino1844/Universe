import * as https from "https";
import * as http from "http";
import type { AgentTool, ToolResult } from "../types";

export function createFetchUrlTool(): AgentTool {
  return {
    name: "fetch_url",
    description:
      "Fetch the text content of a URL. HTML pages are stripped to plain text. Returns up to 50000 characters of content.",
    parameters: {
      type: "object",
      properties: {
        url: {
          type: "string",
          description: "The HTTP or HTTPS URL to fetch.",
        },
      },
      required: ["url"],
    },
    async execute(params: Record<string, unknown>, signal?: AbortSignal): Promise<ToolResult> {
      const url = params.url as string;
      const maxChars = 50000;

      try {
        const raw = await fetchText(url, signal);
        const text = stripHtml(raw);
        const trimmed =
          text.length > maxChars
            ? text.slice(0, maxChars) + `\n... (truncated, ${text.length - maxChars} chars omitted)`
            : text;
        const finalText = trimmed || "(empty response)";

        if (raw.length > 5000 && text.length < 400) {
          return {
            content:
              finalText +
              `\n\n[SPA detected: this site renders content via JavaScript, so fetch_url only retrieved an empty shell. ` +
              `Try: (1) read the equivalent local file if the user provided a repo/path context, ` +
              `(2) search the repo for the topic, ` +
              `(3) use a GitHub/mirror URL that serves static HTML, ` +
              `(4) ask the user to paste the content as a local file.]`,
          };
        }

        return { content: finalText };
      } catch (err: unknown) {
        const msg = err instanceof Error ? err.message : String(err);
        const match = err instanceof Error ? err.message.match(/^HTTP \d+[^:]*:([\s\S]*)$/) : null;
        if (match && match[1] && match[1].trim().length > 0) {
          const preview = stripHtml(match[1]).slice(0, maxChars);
          return {
            content:
              `(Fetch returned non-OK status: ${msg.split(":")[0]})\n\n` +
              (preview || "(no readable body)") +
              `\n\n[Hint: this site may block automated fetch. Try a different URL or provide the content via a local file path.]`,
          };
        }
        return { content: `Error fetching URL: ${msg}`, isError: true };
      }
    },
  };
}

function fetchText(url: string, signal?: AbortSignal): Promise<string> {
  return new Promise((resolve, reject) => {
    const mod = url.startsWith("https") ? https : http;
    const req = mod.get(
      url,
      {
        headers: {
          "User-Agent": "curl/8.4",
          Accept: "*/*",
          "Accept-Language": "en-US,en;q=0.9",
        },
      },
      (res) => {
        if (
          res.statusCode &&
          res.statusCode >= 300 &&
          res.statusCode < 400 &&
          res.headers.location
        ) {
          fetchText(res.headers.location, signal).then(resolve).catch(reject);
          return;
        }
        const chunks: Buffer[] = [];
        res.on("data", (chunk: Buffer) => chunks.push(chunk));
        res.on("end", () => {
          const body = Buffer.concat(chunks).toString("utf-8");
          if (res.statusCode && res.statusCode >= 400) {
            const preview = body.length > 500 ? body.slice(0, 500) + "..." : body;
            reject(
              new Error(
                `HTTP ${res.statusCode} ${res.statusMessage || ""}: ${preview}`
              )
            );
            return;
          }
          resolve(body);
        });
        res.on("error", reject);
      }
    );
    req.on("error", reject);
    if (signal) {
      signal.addEventListener("abort", () => req.destroy(new Error("Aborted")));
    }
  });
}

function stripHtml(html: string): string {
  let text = html
    .replace(/<script[\s\S]*?<\/script>/gi, "")
    .replace(/<style[\s\S]*?<\/style>/gi, "")
    .replace(/<[^>]+>/g, " ")
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/\s+/g, " ")
    .trim();
  return text;
}
