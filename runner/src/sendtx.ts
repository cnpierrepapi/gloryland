// Sending to Solana without websockets, and patient with rate limits (28-29 Nov: the public devnet RPC refused
// the live world with "429 Connection rate limits exceeded"; every web3.js confirm opens a websocket).
// Send over HTTP, poll the signature, resend if the blockhash expires, back off on 429. A program error that
// lands on chain is reported as "custom program error: 0x<code>", the same text a preflight refusal gives.
import type { Connection, Signer, Transaction } from "@solana/web3.js";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
export const is429 = (e: unknown) => /429|rate limit/i.test(String((e as Error)?.message ?? e));

/** Run an RPC call, waiting 2 s, 4 s, then 8 s between tries while it is rate limited. */
export async function rpc<T>(f: () => Promise<T>): Promise<T> {
  for (let a = 0; ; a++) {
    try {
      return await f();
    } catch (e) {
      if (!is429(e) || a >= 8) throw e;
      await sleep(2000 * 2 ** Math.min(a, 2));
    }
  }
}

function describe(err: unknown): string {
  const custom = (err as { InstructionError?: [number, { Custom?: number }] })?.InstructionError?.[1]?.Custom;
  return custom != null ? `custom program error: 0x${custom.toString(16)}` : JSON.stringify(err);
}

export async function sendTx(conn: Connection, tx: Transaction, signers: Signer[]): Promise<string> {
  for (let round = 0; round < 4; round++) {
    const { blockhash, lastValidBlockHeight } = await rpc(() => conn.getLatestBlockhash("confirmed"));
    tx.recentBlockhash = blockhash;
    tx.feePayer = signers[0].publicKey;
    tx.signatures = [];
    tx.sign(...signers);
    const sig = await rpc(() => conn.sendRawTransaction(tx.serialize(), { maxRetries: 5 }));
    for (let i = 0; i < 90; i++) {
      await sleep(1000);
      const st = (await rpc(() => conn.getSignatureStatuses([sig]))).value[0];
      if (st?.err) throw new Error(`transaction ${sig} failed: ${describe(st.err)}`);
      if (st && (st.confirmationStatus === "confirmed" || st.confirmationStatus === "finalized")) return sig;
      if (i % 10 === 9 && (await rpc(() => conn.getBlockHeight("confirmed"))) > lastValidBlockHeight) break;
    }
  }
  throw new Error("transaction not confirmed after four tries");
}
