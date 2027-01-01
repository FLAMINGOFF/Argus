import { useEffect, useRef, useState } from "react";
import {
  ArrowRight,
  Bookmark,
  BookOpen,
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  FileText,
  FileUp,
  NotebookPen,
  Plus,
  Search,
} from "lucide-react";
import type { Article, Detail, ImportOptions } from "./api";
import { ArchiveCard } from "./Exchange";
import { UseControl } from "./Publication";
import { Empty, Load, Modal, Title, useData, useUI, type T } from "./ui";

type Guide = {
  score: number;
  topics: string[];
  reasons: string[];
  interpretation: string;
  practice: string;
};
type Study = {
  event_id: string;
  reference: string;
  title: string;
  authors: string[];
  observed_at: string;
  versions: number;
  recommended: Guide;
  starred: boolean;
  warnings: string[];
};
type Passage = {
  text: string;
  locator: string;
  physical?: number;
  printed?: string;
  start: number;
  end: number;
  quote_hash: string;
};
type Page = {
  physical: number;
  printed?: string;
  text: string;
  layout: string;
  warnings: string[];
};
type Info = {
  authors?: string[];
  version?: string;
  doi?: string;
  arxiv?: string;
  venue?: string;
  pdf?: string;
  fields?: Record<string, Passage>;
  formal?: boolean;
  pages?: Page[];
  license?: string;
  warnings?: string[];
};
type Paper = Omit<Article, "meta"> & { meta: Info };
type Reading = {
  current: string;
  articles: Paper[];
  notes: Detail["notes"];
  recommended: Record<string, Guide>;
  damaged: string[];
  similar: [number, string, string][];
};
declare module "./api" {
  interface Commands {
    studies: [{ q: string; favorites: boolean; offset: number }, Study[]];
    study: [{ id: string }, Reading];
  }
}
export function quality(t: T, code: string) {
  const messages: Record<string, string> = {
    metadata_only: t("仅保留书目信息", "Metadata only"),
    check_columns: t(
      "双栏排版，请核对阅读顺序",
      "Two columns. Verify reading order.",
    ),
    check_reading_order: t(
      "阅读顺序不确定，未生成引文",
      "Reading order uncertain. No citations.",
    ),
    no_text: t("未识别到可定位文本", "No locatable text found"),
    check_encoding: t(
      "部分字形无法识别，请核对原件",
      "Some glyphs are unreadable. Check the original.",
    ),
  };
  return messages[code] ?? t("请核对原件", "Check the original") + " · " + code;
}
type Inputs = NonNullable<ImportOptions["paper"]>;
export function PaperFields({
  opts,
  update,
}: {
  opts: ImportOptions;
  update: (value: Inputs) => void;
}) {
  const { t } = useUI();
  const p = opts.paper ?? {};
  const pdf = opts.format === "paper_pdf";
  const single = pdf || opts.format === "paper_id";
  const text = (
    key: "title" | "doi" | "arxiv" | "url" | "version" | "venue" | "license",
    name: string,
    required = false,
  ) => (
    <label>
      {name}
      <input
        required={required}
        value={p[key] ?? ""}
        onChange={(e) => update({ [key]: e.target.value })}
      />
    </label>
  );
  return (
    <fieldset className="stack">
      <legend>{t("保留范围", "Retention")}</legend>
      {single && (
        <>
          {text("title", t("英文原题或论文原题", "Original title"), pdf)}
          <div className="columns">
            {text("doi", "DOI")}
            {text("arxiv", "arXiv ID")}
          </div>
          <details>
            <summary>
              {t("版本、作者与来源", "Edition, authors and source")}
            </summary>
            <div className="stack">
              <label>
                {t("作者（分号分隔）", "Authors (separate with semicolons)")}
                <input
                  value={p.authors?.join(";") ?? ""}
                  onChange={(e) =>
                    update({
                      authors: e.target.value
                        ? e.target.value.split(/[;；]/)
                        : [],
                    })
                  }
                />
              </label>
              <div className="columns">
                {text("version", t("版本", "Version"))}
                {text("venue", t("期刊或会议", "Publication"))}
              </div>
              {text("url", t("公开链接 · HTTPS", "Public link · HTTPS"))}
              {text("license", t("许可信息", "License details"))}
              <label className="check">
                <input
                  type="checkbox"
                  checked={p.formal ?? false}
                  onChange={(e) => update({ formal: e.target.checked })}
                />
                {t("正式出版版本", "Published edition")}
              </label>
            </div>
          </details>
          <small>
            {t(
              "仅在原文确认对应关系时同时填写两项标识。编号导入不会自动联网获取正文。",
              "Supply both identifiers only for confirmed editions. Identifiers do not download content.",
            )}
          </small>
        </>
      )}
      <label className="check">
        <input
          type="checkbox"
          required={pdf}
          checked={p.retain_text ?? false}
          onChange={(e) => update({ retain_text: e.target.checked })}
        />
        {t(
          "我有权在本地保留正文与摘录",
          "I may retain the text and excerpts locally",
        )}
      </label>
      {p.retain_text && single ? (
        <label>
          {t("阅读解读（选填）", "Reading guide (optional)")}
          <textarea
            rows={2}
            value={p.interpretation ?? ""}
            onChange={(e) => update({ interpretation: e.target.value })}
          />
        </label>
      ) : (
        <small>
          {pdf
            ? t(
                "导入 PDF 需确认保留权限。扫描件可能无法提取文本。",
                "PDF retention needs permission. Scans may not yield text.",
              )
            : t(
                "未确认时仅读取书目信息和链接。",
                "Without permission, retain bibliographic metadata and links only.",
              )}
        </small>
      )}
    </fieldset>
  );
}
const fields = (t: T): Record<string, string> => ({
  question: t("研究问题", "Question"),
  method: t("研究方法", "Method"),
  dataset: t("数据集", "Dataset"),
  baseline: t("基线", "Baseline"),
  metrics: t("指标", "Metrics"),
  conclusion: t("主要结论", "Conclusion"),
  scope: t("适用边界", "Scope"),
  reproduction: t("复现条件", "Reproduction"),
  limitations: t("局限", "Limitations"),
  practice: t("工程用途", "Practical value"),
  priority: t("作者建议的阅读优先级", "Author’s reading priority"),
});
function location(t: T, q: Passage) {
  return q.physical
    ? t("物理页 ", "Physical page ") +
        q.physical +
        (q.printed ? " · " + t("印刷页 ", "Printed page ") + q.printed : "")
    : q.locator;
}
function Citation({
  paper,
  quote,
  close,
}: {
  paper: Paper;
  quote: Passage;
  close: () => void;
}) {
  const { t } = useUI();
  const ref = useRef<HTMLElement>(null);
  const page = paper.meta.pages?.find((p) => p.physical === quote.physical);
  const chars = Array.from(page?.text ?? quote.text);
  const span = chars.slice(quote.start, quote.end).join("");
  useEffect(() => {
    const id = requestAnimationFrame(() =>
      ref.current?.scrollIntoView({ block: "center" }),
    );
    return () => cancelAnimationFrame(id);
  }, []);
  return (
    <Modal
      wide
      title={t("原文引文", "Source passage") + " · " + location(t, quote)}
      close={close}
    >
      <h3>{paper.title}</h3>
      <small>
        {paper.meta.version} · {quote.locator} · {paper.evidence_id}
      </small>
      <div className="page-text" lang="en">
        {span !== quote.text ? (
          t(
            "原文位置已变化，请核对原件。",
            "Location mismatch. Check the original.",
          )
        ) : (
          <>
            {chars.slice(0, quote.start).join("")}
            <mark ref={ref}>{span}</mark>
            {chars.slice(quote.end).join("")}
          </>
        )}
      </div>
      <small className="break">SHA-256 · {quote.quote_hash}</small>
    </Modal>
  );
}

function Reader({
  id,
  close,
  open,
}: {
  id: string;
  close: () => void;
  open: (id: string) => void;
}) {
  const { t, call, cycle, refresh, notify, fail, format, go } = useUI();
  const state = useData(() => call("study", { id }), [id, cycle]);
  const [ref, choose] = useState<string>(),
    [quote, show] = useState<Passage>(),
    [note, write] = useState(""),
    [prior, compare] = useState("");
  const [archiving, archive] = useState(false);
  const book = state.data;
  if (!book) return <Load {...state} />;
  const papers = book.articles.filter((a) => a.kind === "paper").reverse();
  const a =
    papers.find((p) => p.evidence_id === (ref ?? book.current)) ?? papers[0];
  const b = papers.find((p) => p.evidence_id === prior);
  const guide = book.recommended[a.evidence_id];
  const meta = a.meta;
  const starred =
    book.notes.find((n) => ["star", "unstar"].includes(n.kind))?.kind ===
    "star";
  function save(kind: string, text: string) {
    call("note", { event_id: id, reference: a.evidence_id, kind, text })
      .then(() => {
        refresh();
        if (kind === "note") write("");
        notify(t("已保存", "Saved"));
      })
      .catch(fail);
  }
  const edition = (p: Paper) =>
    [
      p.meta.formal ? t("正式版", "Publication") : t("研究记录", "Research"),
      p.meta.version,
      format(p.observed_at, true),
      p.evidence_id.slice(0, 6),
    ]
      .filter(Boolean)
      .join(" · ");
  const missing = t("未知", "Unknown");
  return (
    <article className="stack research-paper">
      <div className="row between wrap">
        <button className="quiet" onClick={close}>
          <ChevronLeft />
          {t("研究列表", "Library")}
        </button>
        <div className="row wrap">
          <button
            aria-pressed={starred}
            onClick={() => save(starred ? "unstar" : "star", "★")}
          >
            <Bookmark fill={starred ? "currentColor" : "none"} />
            {starred ? t("取消收藏", "Unsave") : t("收藏", "Save")}
          </button>
          {a.url && (
            <button
              onClick={() =>
                call("open_source", { reference: a.evidence_id }).catch(fail)
              }
            >
              <ExternalLink />
              {t("原文链接", "Original link")} · {new URL(a.url).hostname}
            </button>
          )}
          <button onClick={() => go("feed", id)}>
            {t("证据与版本", "Evidence")}
            <ArrowRight />
          </button>
        </div>
      </div>
      <div className="study-title">
        <small>
          {[
            meta.venue,
            meta.doi ? "DOI " + meta.doi : null,
            meta.arxiv ? "arXiv " + meta.arxiv : null,
            meta.license,
          ]
            .filter(Boolean)
            .join(" · ") || a.external_id}
        </small>
        <h1>{a.title}</h1>
        <p>{meta.authors?.join(" · ") || t("作者未知", "Unknown authors")}</p>
      </div>
      <div className="columns">
        <label>
          {t("当前版本", "Edition")}
          <select
            value={a.evidence_id}
            onChange={(e) => {
              choose(e.target.value);
              compare("");
            }}
          >
            {papers.map((p) => (
              <option key={p.evidence_id} value={p.evidence_id}>
                {edition(p)}
              </option>
            ))}
          </select>
        </label>
        {papers.length > 1 && (
          <label>
            {t("对照版本", "Compare with")}
            <select value={prior} onChange={(e) => compare(e.target.value)}>
              <option value="">{t("选择版本", "Select edition")}</option>
              {papers
                .filter((p) => p !== a)
                .map((p) => (
                  <option key={p.evidence_id} value={p.evidence_id}>
                    {edition(p)}
                  </option>
                ))}
            </select>
          </label>
        )}
      </div>
      {b && (
        <div className="analysis">
          <strong>
            {t("对照版本", "Compared edition")} · {b.title}
          </strong>
          <small>
            {b.meta.authors?.join(" · ")} · {b.url}
          </small>
          <p>
            {b.text === a.text
              ? t("文本相同", "Identical text")
              : b.text || missing}
          </p>
        </div>
      )}
      {!!meta.warnings?.length && (
        <div className="notice">
          {meta.warnings.map((w) => (
            <p key={w}>{quality(t, w)}</p>
          ))}
        </div>
      )}
      {book.damaged.includes(a.evidence_id) && (
        <p role="alert" className="danger">
          {t(
            "原件校验失败。当前显示提取副本，请从备份恢复原件。",
            "Original missing or damaged. Showing an extracted copy. Restore the original from backup.",
          )}
        </p>
      )}
      <div className="row wrap">
        <button
          onClick={() => archive(true)}
          disabled={!a.redistributable || a.withdrawn}
        >
          <FileUp /> {t("归档至 Aether", "Archive to Aether")}
        </button>
        {!a.redistributable && (
          <small>{t("该版本未获再分发授权", "No redistribution grant")}</small>
        )}
      </div>
      {archiving && (
        <ArchiveCard
          key={"archive-" + a.evidence_id}
          reference={a.evidence_id}
          close={() => archive(false)}
        />
      )}
      <UseControl key={a.evidence_id} reference={a.evidence_id} />
      <div className="study-guide">
        <strong>
          {t("阅读提示", "Reading guide")} · {guide.score}{" "}
          {guide.reasons.join(" / ")}
        </strong>
        <p>{guide.interpretation}</p>
        <p>{guide.practice}</p>
        <small>
          {t(
            "基于关注方向和导入解读，结论以原文为准。",
            "Based on followed topics and imported notes. Verify conclusions in the original.",
          )}
        </small>
      </div>
      {a.text && (
        <details open={!meta.pages?.length}>
          <summary>{t("摘要与摘录", "Abstract and excerpts")}</summary>
          <p>{a.text}</p>
        </details>
      )}
      <dl className="study-facts">
        {Object.entries(fields(t)).map(([key, title]) => {
          const q = meta.fields?.[key],
            other = b?.meta.fields?.[key];
          return (
            <div key={key}>
              <dt>{title}</dt>
              <dd>
                {q ? (
                  <>
                    <span>{q.text.replaceAll("\n", " ")}</span>
                    <button
                      className="link"
                      data-cite={key}
                      onClick={() => show(q)}
                    >
                      <FileText />
                      {location(t, q)}
                    </button>
                  </>
                ) : (
                  <span className="muted">{missing}</span>
                )}
                {b && other?.text !== q?.text && (
                  <p className="delta">
                    {t("对照版本", "Compared edition")} ·{" "}
                    {other?.text ?? missing}
                  </p>
                )}
              </dd>
            </div>
          );
        })}
      </dl>
      {meta.pdf && (
        <details>
          <summary>{t("原文分页与校验", "Source pages and integrity")}</summary>
          <small className="break">SHA-256 · {meta.pdf}</small>
          {meta.pages?.map((p) => (
            <details key={p.physical}>
              <summary>
                {t("物理页", "Physical page")} {p.physical} · {p.printed ?? "—"}
              </summary>
              <div className="page-text">{p.text || missing}</div>
            </details>
          ))}
        </details>
      )}
      {book.similar.length > 0 && (
        <section>
          <h3>{t("标题相似，未自动合并", "Similar titles, still separate")}</h3>
          {book.similar.map(([score, key, title]) => (
            <button className="list-row" key={key} onClick={() => open(key)}>
              <span>
                {title}
                <small>
                  {key} · {score}%
                </small>
              </span>
              <ChevronRight />
            </button>
          ))}
        </section>
      )}
      <section className="stack">
        <h3>{t("私人笔记", "Private notes")}</h3>
        {book.notes
          .filter((n) => n.kind === "note")
          .map((n) => (
            <div className="analysis" key={n.id}>
              {n.text}
              <small>
                {format(n.at)} · {n.ref.slice(0, 8)}
              </small>
            </div>
          ))}
        <textarea
          rows={3}
          maxLength={8192}
          placeholder={t(
            "仅在本机保存，关联当前版本",
            "Saved locally and linked to this edition",
          )}
          value={note}
          onChange={(e) => write(e.target.value)}
        />
        <div className="row right">
          <button disabled={!note.trim()} onClick={() => save("note", note)}>
            <NotebookPen />
            {t("保存笔记", "Add note")}
          </button>
        </div>
      </section>
      {quote && (
        <Citation paper={a} quote={quote} close={() => show(undefined)} />
      )}
    </article>
  );
}

export function Research() {
  const { t, cycle, call, selected, format, openImport, go } = useUI();
  const [q, type] = useState(""),
    [favorites, toggle] = useState(false),
    [offset, seek] = useState(0);
  const [id, select] = useState(selected);
  const area = useRef<HTMLElement>(null);
  const studies = useData(
    () => call("studies", { q, favorites, offset }),
    [cycle, q, favorites, offset],
  );
  useEffect(() => {
    if (area.current) area.current.scrollTop = 0;
  }, [id, offset]);
  return (
    <section ref={area} className="scroll padded">
      <Title
        title={t("研究中心", "Research")}
        subtitle={t(
          "按关注方向推荐 · 每周五 09:00 生成周报",
          "Ranked by interests · Weekly review on Fridays at 09:00",
        )}
      >
        <button onClick={() => openImport("paper_id")}>
          <Plus />
          {t("添加书目", "Add reference")}
        </button>
        <button className="primary" onClick={() => openImport("paper_pdf")}>
          <FileUp />
          {t("导入论文", "Import PDF")}
        </button>
      </Title>
      {id ? (
        <Reader
          key={id}
          id={id}
          close={() => select(undefined)}
          open={select}
        />
      ) : (
        <>
          <div className="row wrap toolbar">
            <div className="searchbox">
              <Search />
              <input
                type="search"
                maxLength={256}
                aria-label={t("搜索论文", "Search papers")}
                placeholder={t(
                  "题名、作者、DOI 或摘录",
                  "Title, author, DOI or passage",
                )}
                value={q}
                onChange={(e) => {
                  type(e.target.value);
                  seek(0);
                }}
              />
            </div>
            <button
              className={favorites ? "soft" : ""}
              aria-pressed={favorites}
              onClick={() => {
                toggle(!favorites);
                seek(0);
              }}
            >
              <Bookmark fill={favorites ? "currentColor" : "none"} />
              {t("我的收藏", "Saved")}
            </button>
            <button onClick={() => go("reports")}>
              {t("研究周报", "Weekly review")}
              <ArrowRight />
            </button>
          </div>
          {!studies.data ? (
            <Load {...studies} />
          ) : studies.data.length === 0 ? (
            <Empty
              title={
                q || favorites
                  ? t("没有匹配的论文", "No matching papers")
                  : t("还没有研究资料", "Your library is empty")
              }
            >
              <p>
                {t(
                  "支持 DOI、arXiv、BibTeX、元数据和授权 PDF。",
                  "Add a DOI, arXiv ID, BibTeX, metadata or an authorized PDF.",
                )}
              </p>
              <button onClick={() => openImport("bibliography")}>
                <BookOpen />
                {t("导入书目", "Import BibTeX")}
              </button>
            </Empty>
          ) : (
            <div className="library">
              {studies.data.slice(0, 100).map((s) => (
                <button
                  className="list-row"
                  key={s.event_id}
                  onClick={() => select(s.event_id)}
                >
                  <span>
                    {s.title}
                    <small>
                      {[
                        s.authors.join(", "),
                        format(s.observed_at),
                        s.versions + " " + t("个版本", "editions"),
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </small>
                    <small>
                      {s.recommended.reasons.join(" / ")}
                      {s.recommended.score > 0
                        ? " · " + s.recommended.score
                        : ""}
                    </small>
                  </span>
                  {s.starred && (
                    <Bookmark
                      fill="currentColor"
                      aria-label={t("我的收藏", "Saved")}
                    />
                  )}
                  <ChevronRight />
                </button>
              ))}
            </div>
          )}
          {(offset > 0 || (studies.data?.length ?? 0) > 100) && (
            <div className="row right">
              <button disabled={!offset} onClick={() => seek(offset - 100)}>
                <ChevronLeft />
                {t("上一页", "Previous")}
              </button>
              <button
                disabled={(studies.data?.length ?? 0) <= 100}
                onClick={() => seek(offset + 100)}
              >
                {t("下一页", "Next")}
                <ChevronRight />
              </button>
            </div>
          )}
        </>
      )}
    </section>
  );
}
