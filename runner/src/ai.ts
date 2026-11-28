// The AI calls (his rules): one call per leader per decision on claude-haiku-5-5, structured output so the
// reply is always the menu's JSON, low effort, no sampling settings (Haiku 5.5 refuses them; replies are
// logged and reused instead, so a rerun never asks again). The SDK's own retries are off: the one public
// retry below is the only retry, and every attempt's request ID is logged. Two failed attempts -> the
// public fallback (HOLD, or no name).
import Anthropic from "@anthropic-ai/sdk";
import { zodOutputFormat } from "@anthropic-ai/sdk/helpers/zod";
import { z } from "zod";
import type { Prompt } from "./prompts.ts";

export const MODEL = "claude-haiku-5-5";
export const MAX_TOKENS = 2048;
export const EFFORT = "low";

export const ChoiceSchema = z.object({ choice: z.enum(["EXPAND", "SPLIT", "HOLD"]), line: z.string() });
export const NameSchema = z.object({ name: z.string() });
export const schemaFor = (kind: Prompt["kind"]) => (kind === "choice" ? ChoiceSchema : NameSchema);

/** Everything about a call that decides its answer: this is what `commit_prompts` fingerprints. */
export function callSpec(p: Prompt) {
  return {
    people: p.people,
    kind: p.kind,
    model: MODEL,
    max_tokens: MAX_TOKENS,
    effort: EFFORT,
    schema: z.toJSONSchema(schemaFor(p.kind)),
    system: p.system,
    user: p.user,
  };
}

export class AskError extends Error {
  requestId: string | null;
  constructor(message: string, requestId: string | null) {
    super(message);
    this.requestId = requestId;
  }
}

export type Usage = { input_tokens: number; output_tokens: number };

export interface Asker {
  /** One attempt. Resolves with the parsed reply, its request ID and token use, or throws (an AskError carries the ID). */
  ask(p: Prompt): Promise<{ value: unknown; requestId: string | null; usage?: Usage }>;
}

export class ClaudeAsker implements Asker {
  client: Anthropic;
  constructor() {
    this.client = new Anthropic({ maxRetries: 0, timeout: 90_000 });
  }
  async ask(p: Prompt) {
    try {
      // Measured 28 Nov: messages.parse() is create().then(rebuild), which drops `_request_id` and has no
      // withResponse(). So: create() + withResponse() (documented), and the format's own parse() on the
      // reply text (the SDK's zodOutputFormat docs: "passed directly to .create() ... parse it yourself").
      const format = zodOutputFormat(schemaFor(p.kind));
      const { data: r, request_id } = await this.client.messages
        .create({
          model: MODEL,
          max_tokens: MAX_TOKENS,
          output_config: { effort: EFFORT, format },
          system: p.system,
          messages: [{ role: "user", content: p.user }],
        })
        .withResponse();
      const requestId = request_id ?? null;
      if (r.stop_reason === "refusal") throw new AskError("refusal", requestId);
      const text = r.content.flatMap((b) => (b.type === "text" ? [b.text] : [])).join("");
      let value: unknown;
      try {
        value = format.parse(text);
      } catch (e) {
        throw new AskError(`reply not readable (${r.stop_reason}): ${(e as Error).message}`, requestId);
      }
      const usage = { input_tokens: r.usage.input_tokens, output_tokens: r.usage.output_tokens };
      return { value, requestId, usage };
    } catch (e) {
      if (e instanceof AskError) throw e;
      const id = e instanceof Anthropic.APIError ? (e.headers?.get("request-id") ?? null) : null;
      throw new AskError(e instanceof Error ? `${e.name}: ${e.message}` : String(e), id);
    }
  }
}

export type Attempt = { requestId: string | null; ok: boolean; error?: string; usage?: Usage };
export type Asked<T> = { value: T | null; attempts: Attempt[] };

/** Ask, retry once on any failure (error, refusal, a reply off the schema). `value` is null after two failures. */
export async function askWithRetry<T>(asker: Asker, p: Prompt): Promise<Asked<T>> {
  const attempts: Attempt[] = [];
  for (let i = 0; i < 2; i++) {
    try {
      const { value, requestId, usage } = await asker.ask(p);
      const checked = schemaFor(p.kind).safeParse(value);
      if (!checked.success) {
        attempts.push({ requestId, ok: false, error: "reply off the schema", usage });
        continue;
      }
      attempts.push({ requestId, ok: true, usage });
      return { value: checked.data as T, attempts };
    } catch (e) {
      attempts.push({ requestId: e instanceof AskError ? e.requestId : null, ok: false, error: String((e as Error).message ?? e) });
    }
  }
  return { value: null, attempts };
}
