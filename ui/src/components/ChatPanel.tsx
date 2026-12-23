import {
  Fragment,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import type { ChatItem, PlanUsage, TokenUsage } from "../chat/chatState";
import type { Attachment } from "../lib/bindings/Attachment";
import type { Model } from "../lib/types";
import Markdown from "./Markdown";
import ModelMenu from "./ModelMenu";
import ToolSteps from "./ToolSteps";
import UsageMeter from "./UsageMeter";
import ContextCircle from "./ContextCircle";
import PermissionMenu from "./PermissionMenu";
import type { Access } from "../lib/bindings/Access";
import { tokenAt, versionTokens } from "../lib/versionTokens";

export interface ChatPanelProps {
  items: ChatItem[];
  running: boolean;
  hasSession: boolean;
  /** `attachments` only when some are attached to this message. */
  onSend: (text: string, attachments?: Attachment[]) => void;
  onStop: () => void;
  models?: Model[];
  selectedModel?: string;
  onModelChange?: (id: string) => void;
  /** Reasoning effort ("" = the CLI's default). */
  effort?: string;
  onEffortChange?: (effort: string) => void;
  onLogin?: (provider: string) => void;
  usage?: TokenUsage;
  /** Subscription limit usage; when known it replaces the raw token count. */
  plan?: PlanUsage;
  /** Claude's plan limits apply: false for Antigravity, which reports none. */
  showUsage?: boolean;
  /** Chips under the composer: the session's database and hosting. */
  composerExtras?: ReactNode;
  /** What the AI may do on the session's database. */
  access?: Access;
  onAccessChange?: (access: Access) => void;
  /** Shorten the conversation to a summary. */
  onCompact?: () => void;
  /** Versions on this computer, offered as "/version-…" tokens in the message. */
  versions?: string[];
  /** Skills, offered as "/id" tokens: the AI follows the ones a message names. */
  skills?: { id: string; name: string; description: string }[];
  /** A question for the person above the composer (e.g. which Odoo version). */
  question?: ReactNode;
  /** Pick and prepare a file to attach; null when the person cancels. */
  onAttach?: () => Promise<Attachment | null>;
  notice?: string;
  onOpenSpec?: () => void;
}

const NO_USAGE: TokenUsage = { inputTokens: 0, outputTokens: 0 };

const TOOL_STATUS_LABEL = { running: "…", ok: "✓", error: "✗" } as const;

export default function ChatPanel({
  items,
  running,
  hasSession,
  onSend,
  onStop,
  models = [],
  selectedModel = "",
  onModelChange,
  effort = "",
  onEffortChange,
  onLogin,
  usage = NO_USAGE,
  plan,
  composerExtras,
  access,
  onAccessChange,
  onCompact,
  versions = [],
  skills = [],
  question,
  showUsage = true,
  onAttach,
  onOpenSpec,
  notice,
}: ChatPanelProps) {
  const [draft, setDraft] = useState("");
  const [attached, setAttached] = useState<Attachment[]>([]);
  const [attaching, setAttaching] = useState(false);
  const [attachError, setAttachError] = useState<string | null>(null);
  const bottom = useRef<HTMLDivElement>(null);
  // Until the first words of the answer arrive, show that the assistant is working.
  // (A running step already shows that it is working.)
  const lastItem = items.at(-1);
  const thinking =
    running &&
    lastItem?.role !== "assistant" &&
    !(lastItem?.role === "tool" && lastItem.status === "running");

  useEffect(() => {
    bottom.current?.scrollIntoView?.({ block: "end" });
  }, [items, thinking]);

  function send(e?: FormEvent) {
    e?.preventDefault();
    const text = draft.trim();
    if (!text || running || !hasSession) return;
    if (attached.length) onSend(text, attached);
    else onSend(text);
    setDraft("");
    setAttached([]);
  }

  async function attach() {
    if (!onAttach) return;
    setAttaching(true);
    setAttachError(null);
    try {
      const file = await onAttach();
      if (file) setAttached((list) => [...list.filter((a) => a.storedFile !== file.storedFile), file]);
    } catch (e) {
      setAttachError(String(e));
    } finally {
      setAttaching(false);
    }
  }

  // "/ver" at the end of the message: offer the matching version tokens.
  const typed = tokenAt(draft);
  const suggestions = typed ? slashOptions(typed, versions, skills) : [];
  const [pickedSuggestion, setPickedSuggestion] = useState(0);
  const suggestion = suggestions[Math.min(pickedSuggestion, suggestions.length - 1)]?.token;
  const highlight = useRef<HTMLDivElement>(null);
  const known = new Set(["/compact", ...skills.map((s) => `/${s.id}`), ...versionTokens(versions)]);
  function complete(token: string) {
    setDraft(draft.slice(0, draft.length - (typed?.length ?? 0)) + token + " ");
    setPickedSuggestion(0);
  }

  function onKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (suggestions.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : suggestions.length - 1;
      setPickedSuggestion((i) => (i + step) % suggestions.length);
      return;
    }
    if (suggestion && (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey))) {
      e.preventDefault();
      complete(suggestion);
      return;
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      send();
    }
  }

  return (
    <section className="chat">
      <div className="chat-messages">
        {!hasSession && (
          <div className="chat-empty">
            <h2>Describe the feature to spec</h2>
            <p>Start one with New session (Ctrl+N), or find one with Search (Ctrl+K).</p>
          </div>
        )}
        {hasSession && items.length === 0 && (
          <div className="chat-empty">
            <h2>Describe the feature to spec</h2>
            <p>
              The assistant reads the Odoo source and helps you turn the request into a clear spec on the
              right.
            </p>
          </div>
        )}
        {groupSteps(items).map((group, i) =>
          Array.isArray(group) ? (
            <div key={i}>
              <ToolSteps steps={group} />
              {onOpenSpec && drewSpec(group) && <SpecCard onOpen={onOpenSpec} />}
            </div>
          ) : (
            <Message key={i} item={group} />
          ),
        )}
        {thinking && (
          <div role="status" className="chat-thinking">
            <span className="spinner" aria-hidden="true" /> Thinking…
          </div>
        )}
        <div ref={bottom} />
      </div>
      {notice && (
        <div role="status" className="chat-notice">
          <span className="spinner spinner-small" aria-hidden="true" /> {notice}
        </div>
      )}
      {question}
      <form className="composer" onSubmit={send}>
        {suggestions.length > 0 && (
          <div className="token-suggestions" role="listbox" aria-label="Commands and skills">
            {suggestions.map((o, n) => (
              <Fragment key={o.token}>
                {o.group !== suggestions[n - 1]?.group && (
                  <div className="token-group" aria-hidden="true">
                    {o.group}
                  </div>
                )}
                <div
                  role="option"
                  aria-selected={o.token === suggestion}
                  aria-label={o.token}
                  className="token-suggestion"
                  onMouseDown={(e) => {
                    e.preventDefault();
                    complete(o.token);
                  }}
                >
                  <code>{o.token}</code>
                  <small>{o.detail}</small>
                </div>
              </Fragment>
            ))}
          </div>
        )}
        {attached.length > 0 && (
          <div className="attachments" role="group" aria-label="Attached">
            {attached.map((a) => (
              <span key={a.storedFile} className="attachment-chip">
                <span className="attachment-name">{a.name}</span>
                <small>{attachmentText(a)}</small>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={`Remove ${a.name}`}
                  onClick={() => setAttached((list) => list.filter((x) => x !== a))}
                >
                  ×
                </button>
              </span>
            ))}
          </div>
        )}
        {attachError && (
          <div role="alert" className="attachment-error">
            {attachError}
          </div>
        )}
        <div className="composer-input">
          {/* Behind the transparent textarea: the same text, with known tokens marked. */}
          <div className="composer-highlight" ref={highlight} aria-hidden="true">
            {markTokens(draft, known)}
          </div>
          <textarea
            aria-label="Message"
            title="Enter to send · Shift+Enter for a new line"
            placeholder={
              hasSession
                ? "Ask anything about Odoo, or describe the feature to spec…"
                : "Open a session first"
            }
            rows={2}
            value={draft}
            disabled={!hasSession}
            onChange={(e) => {
              setDraft(e.target.value);
              setPickedSuggestion(0);
            }}
            onKeyDown={onKeyDown}
            onScroll={(e) => {
              if (highlight.current) highlight.current.scrollTop = e.currentTarget.scrollTop;
            }}
          />
        </div>
        <div className="composer-bar">
          <div className="composer-chips">
            {onAttach && hasSession && (
              <button
                type="button"
                className="icon-btn attach-btn"
                aria-label="Attach a file"
                title="Attach a file"
                disabled={running || attaching}
                aria-busy={attaching || undefined}
                onClick={attach}
              >
                {attaching ? (
                  <span className="spinner spinner-small" aria-hidden="true" />
                ) : (
                  <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
                    <path
                      d="M8 3v10M3 8h10"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.5"
                      strokeLinecap="round"
                    />
                  </svg>
                )}
              </button>
            )}
            {access && onAccessChange && hasSession && (
              <PermissionMenu access={access} disabled={running} onChange={onAccessChange} />
            )}
          </div>
          <div className="composer-chips composer-chips-end">
            {models.length > 0 && (
              <ModelMenu
                models={models}
                selected={selectedModel}
                disabled={running || !hasSession}
                onChange={onModelChange}
                effort={effort}
                onEffortChange={onEffortChange}
                onLogin={onLogin}
              />
            )}
            {onCompact && hasSession && (
              <ContextCircle
                usage={usage}
                disabled={running || usage.inputTokens === 0}
                onCompact={onCompact}
              />
            )}
          </div>
          {running ? (
            <button
              type="button"
              className="send-btn send-btn-stop"
              aria-label="Stop"
              aria-busy="true"
              title="Stop"
              onClick={onStop}
            >
              <span className="stop-square" aria-hidden="true" />
            </button>
          ) : (
            <button
              type="submit"
              className="send-btn"
              aria-label="Send"
              title="Send"
              disabled={!hasSession || !draft.trim()}
            >
              <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
                <path
                  d="M12 19V5M5 12l7-7 7 7"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2.4"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              </svg>
            </button>
          )}
        </div>
      </form>
      <div className="composer-footer">
        <div className="composer-footer-chips">{hasSession && composerExtras}</div>
        {showUsage && <UsageMeter plan={plan} usage={usage} />}
      </div>
    </section>
  );
}

type ToolItem = Extract<ChatItem, { role: "tool" }>;

/** Consecutive tool steps become one group, shown as a single line. */
function groupSteps(items: ChatItem[]): (ChatItem | ToolItem[])[] {
  const out: (ChatItem | ToolItem[])[] = [];
  for (const item of items) {
    const last = out[out.length - 1];
    if (item.role === "tool" && Array.isArray(last)) last.push(item);
    else out.push(item.role === "tool" ? [item] : item);
  }
  return out;
}

function Message({ item }: { item: ChatItem }) {
  switch (item.role) {
    case "user":
      return <div className="msg msg-user">{item.text}</div>;
    case "assistant":
      return (
        <div className="msg msg-assistant markdown">
          <Markdown text={item.text} />
        </div>
      );
    case "tool":
      return (
        <div className="msg-tool" data-status={item.status}>
          {item.status === "running" ? <span className="spinner spinner-small" aria-hidden="true" /> : null}
          {item.status === "running" ? "" : TOOL_STATUS_LABEL[item.status]} {item.name}
        </div>
      );
    case "error":
      return (
        <div role="alert" className="msg msg-error">
          {item.message}
        </div>
      );
  }
}

/** "2 pages · 5 items removed", or that a scan only gives its layout. */
function attachmentText(a: Attachment): string {
  const pages = `${a.pages} page${a.pages === 1 ? "" : "s"}`;
  if (a.scanned) return `${pages} · scan: layout only`;
  return a.removed ? `${pages} · ${a.removed} items removed` : pages;
}

/** The assistant finished drawing the spec in these steps. */
function drewSpec(steps: ToolItem[]): boolean {
  return steps.some((s) => s.name.endsWith("spec_build") && s.status === "ok");
}

/** "The spec is ready", with the way to see it (the panel is hidden at first). */
function SpecCard({ onOpen }: { onOpen: () => void }) {
  return (
    <div className="spec-card">
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <rect
          x="1.5"
          y="2.5"
          width="13"
          height="11"
          rx="2"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.3"
        />
        <path d="M9.5 2.5v11M4 6h3M4 9h3" stroke="currentColor" strokeWidth="1.3" />
      </svg>
      <span className="spec-card-text">The spec is drawn.</span>
      <button className="btn btn-small btn-primary" onClick={onOpen}>
        Open spec
      </button>
    </div>
  );
}

interface SlashOption {
  token: string;
  detail: string;
  group: "Commands" | "Skills" | "Odoo source";
}

/** The message with each known "/token" in a mark; a trailing newline keeps heights equal. */
function markTokens(text: string, known: Set<string>) {
  const parts = text.split(/(\/[\w.-]+)/);
  return (
    <>
      {parts.map((p, i) => (i % 2 === 1 && known.has(p) ? <mark key={i}>{p}</mark> : p))}
      {"\n"}
    </>
  );
}

/** What "/…" can complete to: the commands, then skills, then version tokens. */
function slashOptions(
  typed: string,
  versions: string[],
  skills: { id: string; name: string; description: string }[],
): SlashOption[] {
  const word = typed.slice(1).toLowerCase();
  const commands: SlashOption[] = [
    { token: "/compact", detail: "Shorten the conversation to a summary, to free room", group: "Commands" },
  ];
  const fromSkills: SlashOption[] = skills
    .filter((s) => s.id.startsWith(word) || s.name.toLowerCase().includes(word))
    .map((s) => ({ token: `/${s.id}`, detail: s.description || s.name, group: "Skills" }));
  const fromVersions: SlashOption[] = versionTokens(versions)
    .filter((t) => t.startsWith(typed))
    .map((t) => ({ token: t, detail: "the AI reads this version's source code", group: "Odoo source" }));
  return [...commands.filter((c) => c.token.startsWith(typed)), ...fromSkills, ...fromVersions].filter(
    (o) => o.token !== typed,
  );
}
