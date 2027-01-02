import { invoke } from "@tauri-apps/api/core";
export type Workspace = {
  id: string;
  name: string;
  created_at: string;
  demo: boolean;
};
export type Preferences = {
  locale: "zh-CN" | "en";
  theme: "system" | "light" | "dark";
  timezone: string;
  online: boolean;
  topics: string[];
  reduced_motion: boolean;
  muted: boolean;
  daily: boolean;
  weekly: boolean;
  monthly: boolean;
};
export type EventRow = {
  id: string;
  title: string;
  current: string;
  product: string;
  latest: string;
  withdrawn: boolean;
  revisions: number;
  reprints: number;
  origins: number;
  active_refs: string[];
  signals: Signals;
};
export type Signals = {
  kev?: boolean;
  exploited?: boolean;
  epss?: number;
  percentile?: number;
  score_date?: string;
  cvss?: number;
  severity?: string;
};
export type Rule = {
  package: string;
  platform: string;
  ecosystem: string;
  introduced?: string;
  same_branch: boolean;
  exclusive_start: boolean;
  end?: string;
  inclusive_end: boolean;
  fixed?: string;
  branch: string;
  distro: string;
  arch: string;
  excluded: string[];
  affected: string[];
  requires: string[];
  unsupported: boolean;
};
export type Article = {
  evidence_id: string;
  event_id: string;
  external_id: string;
  source: string;
  kind: string;
  product: string;
  title: string;
  text: string;
  url?: string;
  observed_at: string;
  published_at?: string;
  modified_at?: string;
  aliases: string[];
  related: string[];
  cites?: string;
  rules: Rule[];
  revision: number;
  withdrawn: boolean;
  public: boolean;
  redistributable: boolean;
  meta: Record<string, unknown> | null;
};
export type ComponentRow = {
  asset: string;
  product: string;
  platform: string;
  version?: string;
  coverage: string;
  scope: string;
  critical: boolean;
  branch: string;
  conditions: string[];
  arch: string;
  distro: string;
  snapshot: string;
  observed_at: string;
  collected_at: string;
  ecosystem: string;
  purl?: string;
  dependency: string;
  path: string[];
  original_ref: string;
  license?: string;
  dependencies: string[];
};
export type Task = {
  id: string;
  event_id: string;
  product: string;
  asset: string;
  platform: string;
  installed?: string;
  fixed?: string;
  state: string;
  applicability: string;
  priority: string;
  outstanding: boolean;
  critical: boolean;
  inventory_ref: string;
  advisory_ref: string;
  reasons: string[];
  evidence_refs: string[];
  selected_ref?: string;
  rule_version: string;
  comparator: string;
  row_version: number;
  owner: string;
  until?: string;
  since: string;
  updated_at: string;
  scope: string;
};
export type Decision = {
  task_id: string;
  action: string;
  reason: string;
  owner: string;
  evidence_refs: string[];
  expected_version: number;
  actor: string;
  at: string;
  request_id: string;
  until?: string;
  selected_ref?: string;
};
export type Frame = {
  events: EventRow[];
  tasks: Task[];
  history: Task[];
  alerts: Alert[];
};
export type ModelOptions = {
  mode: "off" | "local" | "public_cloud";
  local: string;
  review: string;
  cloud: string;
};
export type Detail = {
  has_analyses: boolean;
  model_options?: ModelOptions | null;
  articles: Article[];
  components: ComponentRow[];
  frame: Frame;
  decisions: Decision[];
  notes: { id: string; text: string; at: number; kind: string; ref: string }[];
  policies: { version: string; at: string }[];
};
export type Alert = {
  key: string;
  task_id: string;
  at: string;
  channel: string;
  priority: string;
  platform: string;
  evidence_refs: string[];
};
export type Home = {
  marker: number;
  workspace: string;
  demo: boolean;
  now: string;
  preferences: Preferences;
  events: number;
  components: number;
  snapshots: number;
  open: number;
  review: number;
  verified: number;
  reopened: number;
  tasks: Task[];
  changes: { at: number; task: Task }[];
  notifications: number;
  last_success?: string;
  failed_sources: number;
  views: { name: string; query: Query }[];
  since: string;
};
export type Query = {
  q?: string;
  source?: string;
  product?: string;
  topic?: string;
  after?: string;
  before?: string;
  limit?: number;
  cursor?: string;
  oldest?: boolean;
};
export type PageResult = {
  items: EventRow[];
  next?: string;
  snapshot: string;
  coverage: number;
  stale: boolean;
};
export type Source = {
  id: string;
  name: string;
  category: string;
  format: string;
  url: string;
  license: string;
  mode: string;
  estimate: string;
  interval_minutes: number;
  enabled: boolean;
  save: boolean;
  ai: boolean;
  redistribute: boolean;
};
export type Health = {
  job_status?: string;
  config: Source;
  cursor?: string;
  last_success?: string;
  next_due?: string;
  error?: string;
  failures: number;
  isolated: number;
};
export type Issue = { row: number; code: string };
export type Preview = {
  id: string;
  hash: string;
  articles: number;
  components: number;
  unknown: number;
  duplicates: number;
  issues: Issue[];
  coverage: string[];
  sample: {
    articles: {
      title: string;
      id: string;
      product: string;
      warnings?: string[];
      pages?: number;
      allowed: boolean;
      share: boolean;
    }[];
    components: ComponentRow[];
  };
};
export type Stats = {
  added: number;
  components: number;
  skipped: number;
  alerts: number;
  duplicates: number;
  events: number;
};
export type Failure = {
  code: string;
  retryable: boolean;
  trace_id: string;
  details?: { current?: Task };
};
export type Job = {
  id: string;
  source: string;
  status: string;
  attempt: number;
  progress: number;
  heartbeat?: number;
  next_run?: number;
  error?: string;
  at: number;
};
export type ImportOptions = {
  format: string;
  project?: string;
  scope?: string;
  mapping?: Record<string, string>;
  allow_analysis: boolean;
  allow_exchange: boolean;
  input?: string;
  paper?: {
    title?: string;
    doi?: string;
    arxiv?: string;
    url?: string;
    authors?: string[];
    venue?: string;
    version?: string;
    license?: string;
    retain_text?: boolean;
    interpretation?: string;
    formal?: boolean;
  };
};
export type ImportProgress = {
  phase:
    | "ready"
    | "checking"
    | "writing"
    | "recomputing"
    | "cancelling"
    | "committing"
    | "done"
    | "cancelled"
    | "failed";
  completed: number;
  total: number;
  projection_ms: number;
  error?: string | null;
};
type Empty = Record<never, never>;
export interface Commands {
  list: [Empty, Workspace[]];
  create: [{ name: string; demo: boolean }, Workspace];
  home: [Empty, Home];
  events: [{ query: Query }, PageResult];
  event_sources: [Empty, { id: string; name: string }[]];
  detail: [{ id: string; current_rules?: boolean }, Detail];
  tasks: [{ filter?: string; offset?: number; state?: string }, Task[]];
  coverage: [
    Empty,
    { ecosystem: string; count: number; last: number; stale: number }[],
  ];
  snapshots: [
    { offset?: number },
    {
      id: string;
      observed: number;
      collected: number;
      format: string;
      coverage: string;
      count: number;
    }[],
  ];
  inventory: [
    { filter?: string; offset?: number; snapshot?: string },
    ComponentRow[],
  ];
  import_preview: [{ options: ImportOptions }, Preview];
  import_status: [{ preview_id: string }, ImportProgress];
  cancel_import: [
    { preview_id: string; attempt: string },
    { cancelled: boolean },
  ];
  import_commit: [{ preview_id: string; hash: string }, Stats];
  export_issues: [{ issues: Issue[] }, { saved: boolean }];
  save_preferences: [{ preferences: Preferences }, Preferences];
  save_view: [{ name: string; query?: Query }, { name: string }];
  note: [
    { event_id: string; reference: string; text: string; kind: string },
    { id: string },
  ];
  decide: [{ decision: Decision }, Task];
  configure_source: [{ config: Source }, Source];
  sources: [Empty, Health[]];
  sync: [
    { source: string },
    { job_id: string; status: string; error?: string; stats?: Stats },
  ];
  rebuild: [Empty, { events: number }];
  cancel: [{ job: string }, { cancelled: boolean }];
  diagnostics: [Empty, { jobs: Job[]; issues: Issue[] }];
  change_marker: [Empty, number];
  notifications: [Empty, Alert[]];
  open_source: [{ reference: string }, boolean];
  open_directory_link: [{ source: string }, boolean];
}
export type Op = keyof Commands;
export type Call = <K extends Op>(
  op: K,
  data: Commands[K][0],
  as_of?: string,
  request_id?: string,
) => Promise<Commands[K][1]>;
export function connect(workspace: string): Call {
  return (op, data, as_of, request_id = crypto.randomUUID()) =>
    invoke("request", { input: { op, workspace, request_id, as_of, ...data } });
}
