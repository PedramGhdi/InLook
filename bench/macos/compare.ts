// App comparison on macOS: launch time to first window, idle memory and idle CPU.
//
// bun bench/macos/compare.ts [--runs 5] [--settle 20] [--idle 30]
//
// Memory is phys_footprint (what Activity Monitor calls Memory), summed over
// the app process, every process running from inside its bundle, and the
// WebKit service processes that appeared after launch. CPU is measured only
// on processes that live through the whole idle window.
// An app that is already running is measured as it is, without a relaunch,
// and its helpers are not counted.

import { $ } from "bun";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

interface Target {
  name: string;
  app: string;
  binary: string;
  env?: Record<string, string>;
}

interface Sample {
  launchMs: number | null;
  footprintMb: number;
  processes: number;
  cpuPercent: number;
}

const root = join(import.meta.dir, "..", "..");
const waitWindow = join(root, "target", "wait-window");
const dataDir = process.env.INLOOK_BENCH_DATA ?? join(root, "target", "bench-data");

function flag(name: string, fallback: number): number {
  const i = process.argv.indexOf(`--${name}`);
  const value = i >= 0 ? Number(process.argv[i + 1]) : Number.NaN;
  return Number.isFinite(value) ? value : fallback;
}

const RUNS = flag("runs", 5);
const SETTLE_S = flag("settle", 20);
const IDLE_S = flag("idle", 30);

const targets: Target[] = [
  {
    name: "InLook",
    app: join(root, "target", "release", "bundle", "macos", "InLook.app"),
    binary: "Contents/MacOS/inlook-desktop",
    env: { INLOOK_DATA_DIR: dataDir },
  },
  { name: "Apple Mail", app: "/System/Applications/Mail.app", binary: "Contents/MacOS/Mail" },
  { name: "Microsoft Outlook", app: "/Applications/Microsoft Outlook.app", binary: "Contents/MacOS/Microsoft Outlook" },
];

const sleep = (s: number) => new Promise((r) => setTimeout(r, s * 1000));

async function pids(): Promise<Set<number>> {
  return new Set((await processTable()).keys());
}

/** pid to executable path, for every process on the system. */
async function processTable(): Promise<Map<number, string>> {
  const out = await $`ps -axo pid=,comm=`.text();
  const table = new Map<number, string>();
  for (const line of out.split("\n")) {
    const m = line.match(/^\s*(\d+)\s+(.+)$/);
    if (m?.[1] && m[2]) table.set(Number(m[1]), m[2].trim());
  }
  return table;
}

/** Processes that belong to the app: its own bundle, plus WebKit services started after `before`. */
async function belongingTo(app: string, main: number, before: Set<number>): Promise<number[]> {
  const table = await processTable();
  const mine = [main];
  for (const [pid, path] of table) {
    if (pid === main) continue;
    const inBundle = path.startsWith(app);
    const webkit = !before.has(pid) && /com\.apple\.WebKit\./.test(path);
    if (inBundle || webkit) mine.push(pid);
  }
  return mine;
}

async function pidOf(binaryPath: string): Promise<number | null> {
  const out = await $`pgrep -f ${binaryPath}`.nothrow().text();
  const first = out.split("\n").map(Number).find((n) => n > 0);
  return first ?? null;
}

async function footprintMb(list: number[]): Promise<number> {
  if (list.length === 0) return 0;
  const args = list.flatMap((p) => ["-p", String(p)]);
  const out = await $`footprint --noCategories -f bytes ${args}`.nothrow().text();
  const bytes = [...out.matchAll(/^\s*phys_footprint:\s*(\d+)\s*B/gm)].reduce((sum, m) => sum + Number(m[1]), 0);
  return bytes / 1024 / 1024;
}

/** CPU seconds used so far, per pid. */
async function cpuSeconds(list: number[]): Promise<Map<number, number>> {
  const out = await $`ps -o pid=,time= -p ${list.join(",")}`.nothrow().text();
  const times = new Map<number, number>();
  for (const line of out.split("\n")) {
    const m = line.trim().match(/^(\d+)\s+([\d:.]+)$/);
    if (!m?.[1] || !m[2]) continue;
    times.set(Number(m[1]), m[2].split(":").map(Number).reduce((acc, v) => acc * 60 + v, 0));
  }
  return times;
}

async function alive(list: number[]): Promise<number[]> {
  const now = await pids();
  return list.filter((p) => now.has(p));
}

async function measureIdle(processes: number[]): Promise<Pick<Sample, "footprintMb" | "processes" | "cpuPercent">> {
  const live = await alive(processes);
  const before = await cpuSeconds(live);
  await sleep(IDLE_S);
  const after = await cpuSeconds(live);
  let used = 0;
  for (const [pid, start] of before) {
    const end = after.get(pid);
    if (end !== undefined) used += end - start;
  }
  const survivors = await alive(live);
  return {
    footprintMb: await footprintMb(survivors),
    processes: survivors.length,
    cpuPercent: (used / IDLE_S) * 100,
  };
}

async function launch(t: Target): Promise<Sample> {
  const before = await pids();
  const started = performance.now();
  const child = Bun.spawn([join(t.app, t.binary)], {
    env: { ...process.env, ...t.env },
    stdout: "ignore",
    stderr: "ignore",
  });
  const waited = await $`${waitWindow} ${child.pid} 60`.nothrow().quiet();
  const launchMs = waited.exitCode === 0 ? Number(waited.stdout.toString().trim()) : null;
  const spawnOverhead = performance.now() - started - (launchMs ?? 0);
  if (spawnOverhead > 500) console.warn(`  note: ${Math.round(spawnOverhead)} ms spent outside the window wait`);

  await sleep(SETTLE_S);
  const idle = await measureIdle(await belongingTo(t.app, child.pid, before));

  child.kill("SIGTERM");
  await child.exited;
  await sleep(3);
  return { launchMs, ...idle };
}

const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b);
  const mid = Math.floor(s.length / 2);
  return s.length === 0 ? Number.NaN : s.length % 2 ? (s[mid] ?? Number.NaN) : ((s[mid - 1] ?? 0) + (s[mid] ?? 0)) / 2;
};

const rows: string[] = ["app,mode,runs,bundle_mb,launch_ms_median,launch_ms_min,launch_ms_max,footprint_mb_median,processes,idle_cpu_pct_median"];
const report: string[] = [];

for (const t of targets) {
  const bundleKb = Number((await $`du -sk ${t.app}`.nothrow().text()).split("\t")[0]);
  if (!Number.isFinite(bundleKb) || bundleKb === 0) {
    console.log(`${t.name}: not installed, skipped`);
    continue;
  }
  const bundleMb = bundleKb / 1024;
  const running = await pidOf(join(t.app, t.binary));

  if (running !== null) {
    console.log(`${t.name}: already running (pid ${running}), measuring it as is`);
    const idle = await measureIdle(await belongingTo(t.app, running, await pids()));
    rows.push(`${t.name},running,1,${bundleMb.toFixed(1)},,,,${idle.footprintMb.toFixed(1)},${idle.processes},${idle.cpuPercent.toFixed(2)}`);
    report.push(`| ${t.name} | already running, WebKit helpers not counted | ${bundleMb.toFixed(0)} MB | n/a | ${idle.footprintMb.toFixed(0)} MB | ${idle.cpuPercent.toFixed(2)}% |`);
    continue;
  }

  const samples: Sample[] = [];
  for (let i = 0; i < RUNS; i++) {
    const s = await launch(t);
    console.log(`${t.name} run ${i + 1}/${RUNS}: window ${s.launchMs ?? "none"} ms, ${s.footprintMb.toFixed(1)} MB in ${s.processes} processes, idle CPU ${s.cpuPercent.toFixed(2)}%`);
    samples.push(s);
  }
  const launches = samples.map((s) => s.launchMs).filter((v): v is number => v !== null);
  const fp = median(samples.map((s) => s.footprintMb));
  const cpu = median(samples.map((s) => s.cpuPercent));
  const procs = median(samples.map((s) => s.processes));
  rows.push(
    `${t.name},launched,${RUNS},${bundleMb.toFixed(1)},${median(launches).toFixed(0)},${Math.min(...launches)},${Math.max(...launches)},${fp.toFixed(1)},${procs},${cpu.toFixed(2)}`,
  );
  report.push(`| ${t.name} | launched ${RUNS} times | ${bundleMb.toFixed(0)} MB | ${median(launches).toFixed(0)} ms | ${fp.toFixed(0)} MB (${procs} processes) | ${cpu.toFixed(2)}% |`);
}

const platform = `${process.platform}-${process.arch}`;
const outDir = join(root, "bench", "results");
mkdirSync(outDir, { recursive: true });
writeFileSync(join(outDir, `apps-${platform}.csv`), `${rows.join("\n")}\n`);
console.log(`\n| App | How | Bundle | Launch to window (median) | Idle memory (median) | Idle CPU |\n|---|---|---|---|---|---|\n${report.join("\n")}`);
console.log(`\nwrote bench/results/apps-${platform}.csv`);
