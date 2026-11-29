// Builds the app with the e2e feature, runs the suite against a seeded
// 50,000-message store and prints the results. Exit code follows the suite.

import { $ } from "bun";
import { cpSync, existsSync, rmSync, writeFileSync } from "node:fs";
import { connect } from "node:net";
import { join } from "node:path";

const desktop = join(import.meta.dir, "..");
const root = join(desktop, "..", "..");
const template = join(root, "target", "e2e-template");
const dataDir = join(root, "target", "e2e-data");
// A local IMAP and SMTP server for the sign-in test, e.g. GreenMail in Docker.
const imap = process.env.INLOOK_E2E_IMAP ?? "";
const smtp = process.env.INLOOK_E2E_SMTP ?? "";
const signInUser = `e2e${Date.now()}@example.com`;
const suite = join(root, "target", "e2e-suite.js");
const binary = join(root, "target", "debug", process.platform === "win32" ? "inlook-desktop.exe" : "inlook-desktop");

interface Result {
  name: string;
  ok: boolean;
  ms: number;
  error?: string;
}

interface Report {
  passed: number;
  failed: number;
  results: Result[];
  metrics: Record<string, number>;
}

function isReport(value: unknown): value is Report {
  return typeof value === "object" && value !== null && "results" in value && Array.isArray(value.results);
}

/** Delivers one message over plain SMTP, so the sign-in test has mail to find. */
async function deliver(address: string, to: string): Promise<void> {
  const [host = "127.0.0.1", port = "3025"] = address.split(":");
  const socket = connect(Number(port), host);
  socket.setEncoding("utf8");
  let buffer = "";
  const waitFor = (code: string) =>
    new Promise<void>((resolve, reject) => {
      const check = () => {
        const line = buffer.split("\r\n").find((l) => /^\d{3} /.test(l));
        if (!line) return;
        buffer = "";
        socket.off("data", onData);
        if (line.startsWith(code)) resolve();
        else reject(new Error(`SMTP said: ${line}`));
      };
      const onData = (chunk: string) => {
        buffer += chunk;
        check();
      };
      socket.on("data", onData);
      check();
    });
  const send = async (line: string, code: string) => {
    socket.write(`${line}\r\n`);
    await waitFor(code);
  };
  await waitFor("220");
  await send("HELO e2e", "250");
  await send("MAIL FROM:<sara@example.com>", "250");
  await send(`RCPT TO:<${to}>`, "250");
  await send("DATA", "354");
  await send(
    [
      "From: Sara <sara@example.com>",
      `To: ${to}`,
      "Subject: Welcome from the test server",
      "Date: Fri, 01 Jan 2027 09:00:00 +0000",
      "",
      "Delivered by the end-to-end runner.",
      ".",
    ].join("\r\n"),
    "250",
  );
  await send("QUIT", "221");
  socket.end();
}

if (!existsSync(join(template, "inlook.sqlite3"))) {
  await $`cargo run -q --release -p inlook-bench --bin seed -- ${template} 50000`.cwd(root);
}
// Every run starts from the same store, so an account added by one run never leaks into the next.
rmSync(dataDir, { recursive: true, force: true });
cpSync(template, dataDir, { recursive: true });
if (imap && smtp) await deliver(smtp, signInUser);

await $`bun build ${join(desktop, "e2e", "suite.ts")} --target browser --format iife --outfile ${suite}`.quiet();
const config = imap ? { imap, user: signInUser } : {};
writeFileSync(suite, `window.__E2E__ = ${JSON.stringify(config)};\n${await Bun.file(suite).text()}`);
await $`bunx tauri build --debug --no-bundle --features e2e`.cwd(desktop).quiet();

const child = Bun.spawn([binary], {
  env: { ...process.env, INLOOK_DATA_DIR: dataDir, INLOOK_E2E_SCRIPT: suite, INLOOK_SECRET_STORE: "memory" },
  stdout: "pipe",
  stderr: "inherit",
});
const timer = setTimeout(() => child.kill(), 90_000);
const out = await new Response(child.stdout).text();
const code = await child.exited;
clearTimeout(timer);

const line = out.split("\n").find((l) => l.startsWith("{"));
const parsed: unknown = line ? JSON.parse(line) : null;
if (!isReport(parsed)) {
  console.error(`suite did not report (exit ${code})\n${out}`);
  process.exit(1);
}

for (const r of parsed.results) {
  console.log(`${r.ok ? "pass" : "FAIL"}  ${r.name}  (${r.ms.toFixed(0)} ms)${r.error ? `\n      ${r.error}` : ""}`);
}
console.log(`\n${parsed.passed} passed, ${parsed.failed} failed`);
for (const [k, v] of Object.entries(parsed.metrics)) console.log(`${k}: ${v.toFixed(1)} ms`);
process.exit(parsed.failed === 0 && code === 0 ? 0 : 1);
