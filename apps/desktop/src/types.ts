// Mirror of `crates/protocol/src/rpc.rs`; keep the two in step.

export type InstanceState = "stopped" | "running" | "stopping" | "crashed";

export interface Instance {
  id: string;
  name: string;
  state: InstanceState;
  server?: {
    provider: string;
    version: string;
    build: string | null;
    memoryMb: number;
    port: number;
    lan: boolean;
  };
}

export type Level = "ok" | "warning" | "error" | "pending";

export interface Validation {
  slots: { slot: string; level: Level; message: string }[];
  plan: { javaMajor: number | null; javaInstalled: boolean; serverBytes: number | null; memoryMb: number | null };
  ready: boolean;
}

export interface Job {
  jobId: number;
  state: "running" | "done" | "failed" | "cancelled";
  stage: string;
  done: number;
  total: number | null;
  result: unknown;
  error: string | null;
}

export interface Backup {
  id: string;
  createdAt: number;
  kind: "manual" | "auto" | "before_restore" | "before_change";
  note: string;
  files: number;
  bytes: number;
  newBytes: number;
}

export interface Backups {
  backups: Backup[];
  policy: { everyHours: number; keep: number };
}

export interface Finding {
  id: string;
  title: string;
  advice: string;
  fix: "mods" | "memory" | "port" | "backups" | null;
  line: string;
}

export interface Metrics {
  samples: { at: number; cpuPercent: number; memoryBytes: number }[];
  players: string[];
  memoryLimitMb: number | null;
  tick: { p50: number; p95: number; p99: number } | null;
  governor: { view: number; simulation: number } | null;
}

export interface Logs {
  lines: string[];
  nextOffset: number;
}

export interface DaemonEvent {
  topic: string;
  data: { instanceId?: string; state?: InstanceState };
}

interface Tool {
  installed: boolean;
  running: boolean;
  ip: string | null;
}

export interface ShareStatus {
  crossplay: { available: boolean; enabled: boolean; port: number | null; open: boolean };
  port: number;
  lan: boolean;
  network: { localIp: string; gateway: string } | null;
  tailscale: Tool;
  playit: Tool;
  plugin: { available: boolean; enabled: boolean; claim: string | null; address: string | null };
  address: string | null;
  routerPortOpen: number | null;
  os: "windows" | "macos";
}

export interface RouterCheck {
  upnp: boolean;
  upnpError: string | null;
  routerIp: string | null;
  publicIp: string | null;
  reachability: "direct" | "carrier_nat" | "double_nat" | "unknown";
}

export interface ModEntry {
  file: string;
  ids: string[];
  name: string;
  quarantined: boolean;
  reason: string;
  ask: boolean;
}

export interface Review {
  draftId: number;
  name: string;
  minecraft: string;
  loader: string;
  loaderVersion: string | null;
  mods: ModEntry[];
  missing: { id: string; requiredBy: string }[];
  warnings: string[];
}

export type Setting = { type: "auto" } | { type: "pinned"; value: number } | { type: "range"; min: number; max: number };

export interface Measure {
  at: number;
  scenario: string;
  seconds: number;
  samples: number;
  tps: number | null;
  tickAverage: number | null;
  tickP95: number | null;
  tickWorst: number | null;
  cpuPercent: number | null;
  memoryPeakMb: number | null;
  gcPauses: number | null;
  gcTotalMs: number | null;
  players: number;
}

export interface Tuner {
  mode: "auto" | "manual";
  preset: "eco" | "balanced" | "max" | "smart";
  governor: boolean;
  governorAvailable: boolean;
  allowGameplay: boolean;
  slowMs: number;
  calmMs: number;
  hardware: { performanceCores: number; efficiencyCores: number; coresKnown: boolean; totalMemoryMb: number };
  machine: {
    system: string | null;
    threads: number;
    physicalCores: number | null;
    availableMemoryMb: number | null;
    cpuPercent: number | null;
    freeDiskMb: number | null;
    disk: string | null;
    onBattery: boolean | null;
  };
  java: string | null;
  canRestore: boolean;
  scenarios: string[];
  measuring: number | null;
  measures: Measure[];
  reasons: string[];
  values: { key: string; setting: Setting; current: number | null; planned: number }[];
}

export interface Drift {
  changes: { key: string; expected: string; found: string; canKeep: boolean }[];
  offline: boolean;
}

export interface AuditEntry {
  at: number;
  key: string;
  old: string;
  new: string;
}

export interface BotsStatus {
  node: boolean;
  installed: boolean;
  installing: boolean;
  installError: string | null;
  blocker: "lan" | "online" | null;
  count: number;
  most: number;
  log: string[];
}
