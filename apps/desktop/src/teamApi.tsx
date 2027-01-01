import { createContext, useContext, type ReactNode } from "react";
import {
  LoaderCircle,
  RotateCcw,
  ShieldCheck,
  AlertCircle,
} from "lucide-react";
import { connect, type Task } from "./api";
import { errorLabel, labels, type T } from "./ui";

type Request = Record<string, unknown>;
declare module "./api" {
  interface Commands {
    team: [{ operation: Request }, unknown];
  }
}
const request = connect("");
export const transport = <R,>(
  kind: string,
  args: Request = {},
  requestId?: string,
) =>
  request(
    "team",
    { operation: { kind, ...args } },
    undefined,
    requestId,
  ) as Promise<R>;
export type Identity = { subject: string; server: string; expires_at: string };
export type Rights = {
  role: "reader" | "analyst" | "reviewer";
  admin: boolean;
  can_export: boolean;
};
export type Space = Rights & { id: string; name: string };
export type TeamPage =
  "events" | "tasks" | "reports" | "sources" | "members" | "audit";
export type TeamTask = Task & {
  review_ready: boolean;
  review_blocked: boolean;
  submitted_by?: string;
  reviewed_by?: string;
};
export type List<V> = { items: V[]; more?: boolean };
export type TeamContextValue = {
  t: T;
  who: Identity;
  space: Space;
  canWrite: boolean;
  cycle: number;
  api: <R>(
    action: string,
    payload?: Request,
    id?: string,
    rid?: string,
  ) => Promise<R>;
  refresh: () => void;
  notify: (message: string) => void;
  go: (name: TeamPage, id?: string) => void;
  selected?: string;
  format: (text?: string) => string;
};
export const TeamContext = createContext<TeamContextValue | null>(null);
export const useTeam = () => useContext(TeamContext)!;
export function roleName(t: T, space: Rights) {
  return (
    {
      reader: t("只读者", "Reader"),
      analyst: t("分析员", "Analyst"),
      reviewer: t("复核员", "Reviewer"),
    }[space.role] + (space.admin ? t(" · 管理员", " · Admin") : "")
  );
}
export function Busy({
  error,
  retry,
}: {
  error?: unknown;
  retry?: () => void;
}) {
  const { t } = useTeam();
  return (
    <div className="placeholder" role="status">
      {error ? (
        <>
          <AlertCircle />
          <p>{errorLabel(t, error)}</p>
          {retry && (
            <button onClick={retry}>
              <RotateCcw />
              {t("重试", "Retry")}
            </button>
          )}
        </>
      ) : (
        <>
          <LoaderCircle className="spin" />
          {t("读取团队数据", "Loading team data")}
        </>
      )}
    </div>
  );
}
export function ErrorText({ error }: { error?: unknown }) {
  const { t } = useTeam();
  return error == null ? null : (
    <p role="alert" className="danger break">
      {errorLabel(t, error)}
    </p>
  );
}
export function Heading({
  title,
  children,
  subtitle,
}: {
  title: string;
  children?: ReactNode;
  subtitle?: string;
}) {
  const { t, space } = useTeam();
  return (
    <div className="section-title row between wrap">
      <div>
        <h1>{title}</h1>
        <p className="muted">
          {subtitle ?? space.name + " · " + roleName(t, space)}
        </p>
      </div>
      {children}
    </div>
  );
}
export function Pill({ value }: { value: string }) {
  const { t } = useTeam();
  const tone = [
    "verified",
    "confirmed",
    "unaffected",
    "clear",
    "done",
    "ok",
  ].includes(value)
    ? "good"
    : ["P0", "failed", "access_denied"].includes(value)
      ? "bad"
      : [
            "P1",
            "needs_review",
            "pending_verification",
            "reopened",
            "in_progress",
          ].includes(value)
        ? "warn"
        : "";
  return (
    <span className={"badge " + tone}>
      {tone === "good" && <ShieldCheck />}
      {labels(t)[value] ?? value}
    </span>
  );
}
export function Pages({
  offset,
  next,
  change,
}: {
  offset: number;
  next: boolean;
  change: (value: number) => void;
}) {
  const { t } = useTeam();
  return !offset && !next ? null : (
    <div className="row between">
      <button disabled={!offset} onClick={() => change(offset - 50)}>
        {t("上一页", "Previous page")}
      </button>
      <small>{offset / 50 + 1}</small>
      <button disabled={!next} onClick={() => change(offset + 50)}>
        {t("下一页", "Next page")}
      </button>
    </div>
  );
}
