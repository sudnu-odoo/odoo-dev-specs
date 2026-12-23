import { useCallback, useEffect, useState } from "react";
import { usePopover } from "../app/usePopover";
import type { ProviderUsage } from "../lib/bindings/ProviderUsage";
import type { UsageWindow } from "../lib/bindings/UsageWindow";
import { Icon } from "./Icon";
import ProviderLogo from "./ProviderLogo";

/** Checked this often while the app is open; the refresh button checks at once. */
const EVERY_MS = 5 * 60 * 1000;
const NAMES: Record<string, string> = { claude: "Claude", antigravity: "Antigravity" };

/** "2026-12-25T13:00:00Z" or Unix seconds as digits, in milliseconds. */
function resetMs(w: UsageWindow): number | null {
  if (!w.resetsAt) return null;
  const ms = /^\d+$/.test(w.resetsAt) ? Number(w.resetsAt) * 1000 : Date.parse(w.resetsAt);
  return Number.isFinite(ms) ? ms : null;
}

/** "2d 14h", "3h 20m", "12m". */
export function untilText(ms: number, now = Date.now()): string {
  const mins = Math.max(0, Math.round((ms - now) / 60000));
  const d = Math.floor(mins / 1440);
  const h = Math.floor((mins % 1440) / 60);
  const m = mins % 60;
  return d > 0 ? `${d}d ${h}h` : h > 0 ? `${h}h ${m}m` : `${m}m`;
}

/** "just now", "5 min ago", "2 h ago". */
function updatedText(ms: number, now = Date.now()): string {
  const mins = Math.floor((now - ms) / 60000);
  return mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : `${Math.floor(mins / 60)} h ago`;
}

/** The window closest to its limit: what the status bar shows. */
function busiest(u: ProviderUsage): UsageWindow | null {
  const windows = [u.session, u.weekly].filter((w): w is UsageWindow => w !== null);
  return windows.reduce<UsageWindow | null>((a, w) => (!a || w.usedPercent > a.usedPercent ? w : a), null);
}

const level = (p: number) => (p >= 90 ? "hot" : p >= 70 ? "warm" : "");
const pct = (w: UsageWindow) => Math.round(w.usedPercent);

function Bar({ w, label }: { w: UsageWindow; label: string }) {
  return (
    <span
      className={`usage-track ${level(pct(w))}`}
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct(w)}
    >
      <i style={{ width: `${pct(w)}%` }} />
    </span>
  );
}

function RefreshButton({ busy, onClick, label }: { busy: boolean; onClick: () => void; label: string }) {
  return (
    <button
      type="button"
      className="icon-btn usage-refresh"
      aria-label={label}
      title={label}
      aria-busy={busy || undefined}
      disabled={busy}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      <Icon name="reset" size={14} />
    </button>
  );
}

/**
 * The bottom of the sidebar: each AI service's plan usage, like Orca's status bar.
 * A click opens every service; pointing at one shows its windows.
 */
export default function UsageStatus({ load }: { load: (force: boolean) => Promise<ProviderUsage[]> }) {
  const [usage, setUsage] = useState<ProviderUsage[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [shown, setShown] = useState<string | null>(null);
  const { open, setOpen, root } = usePopover();

  const refresh = useCallback(
    async (force: boolean) => {
      setBusy(true);
      try {
        setUsage(await load(force));
      } catch {
        // Usage is a nicety: keep what is shown.
      } finally {
        setBusy(false);
      }
    },
    [load],
  );
  useEffect(() => {
    void refresh(false);
    const timer = setInterval(() => void refresh(false), EVERY_MS);
    return () => clearInterval(timer);
  }, [refresh]);
  useEffect(() => {
    if (!open) setShown(null);
  }, [open]);

  const list = usage ?? [];
  const detail = list.find((u) => u.provider === shown && u.available);
  return (
    <div className="usage-status" ref={root}>
      <button
        type="button"
        className="usage-status-bar"
        aria-label="AI usage"
        aria-expanded={open}
        onClick={() => setOpen((o) => !o)}
      >
        <span className="usage-status-label">Used</span>
        {list.map((u) => {
          const w = busiest(u);
          return (
            <span key={u.provider} className="usage-status-item" title={NAMES[u.provider]}>
              <ProviderLogo provider={u.provider} size={13} />
              <span className={w ? `usage-num ${level(pct(w))}` : "usage-num muted"}>
                {w ? `${pct(w)}%` : "--"}
              </span>
              {u.error && w && (
                <span className="usage-warn" aria-label="Refresh failed">
                  ⚠
                </span>
              )}
            </span>
          );
        })}
      </button>
      <RefreshButton busy={busy} label="Refresh usage" onClick={() => void refresh(true)} />

      {open && (
        <div className="usage-panel" role="dialog" aria-label="Usage">
          <div className="usage-panel-head">
            <span>
              <strong>Usage</strong> <span className="muted">· all agents</span>
            </span>
            <RefreshButton busy={busy} label="Refresh usage" onClick={() => void refresh(true)} />
          </div>
          <ul className="usage-rows">
            {list.map((u) => {
              const w = busiest(u);
              const reset = w && resetMs(w);
              return (
                <li
                  key={u.provider}
                  className="usage-row"
                  data-active={shown === u.provider || undefined}
                  tabIndex={u.available ? 0 : -1}
                  onMouseEnter={() => setShown(u.provider)}
                  onFocus={() => setShown(u.provider)}
                >
                  <ProviderLogo provider={u.provider} size={16} />
                  <span className="usage-row-name">
                    {NAMES[u.provider] ?? u.provider}
                    {u.plan && <span className="muted"> · {u.plan}</span>}
                  </span>
                  {w ? (
                    <>
                      {reset && <span className="muted usage-row-reset">{untilText(reset)}</span>}
                      <Bar w={w} label={`${NAMES[u.provider]} usage`} />
                      <span className="usage-row-pct">{pct(w)}%</span>
                    </>
                  ) : (
                    <>
                      <span className="muted usage-row-reset">
                        {u.available ? (u.error ?? "No usage yet") : "Usage unavailable"}
                      </span>
                      <span className="usage-row-pct muted">--</span>
                    </>
                  )}
                  <Icon name="chevron" size={14} />
                </li>
              );
            })}
          </ul>
          {detail && <UsageDetail usage={detail} busy={busy} onRefresh={() => void refresh(true)} />}
        </div>
      )}
    </div>
  );
}

function UsageDetail({
  usage: u,
  busy,
  onRefresh,
}: {
  usage: ProviderUsage;
  busy: boolean;
  onRefresh: () => void;
}) {
  const name = NAMES[u.provider] ?? u.provider;
  const line = (label: string, w: UsageWindow | null) => {
    if (!w) return null;
    const reset = resetMs(w);
    return (
      <div className="usage-window">
        <div className="usage-window-row">
          <span>
            <strong>{label}</strong>
            {reset && <span className="muted"> · resets in {untilText(reset)}</span>}
          </span>
          <span>{pct(w)}%</span>
        </div>
        <Bar w={w} label={`${name} ${label}`} />
      </div>
    );
  };
  return (
    <section className="usage-detail" aria-label={`${name} usage`}>
      <div className="usage-panel-head">
        <span className="usage-detail-title">
          <ProviderLogo provider={u.provider} size={16} /> {name}
        </span>
        <span className="muted usage-updated">
          {u.updatedAt ? `Updated ${updatedText(Number(u.updatedAt))}` : ""}
          <RefreshButton busy={busy} label={`Refresh ${name} usage`} onClick={onRefresh} />
        </span>
      </div>
      <div className="usage-detail-card">
        {line("5h", u.session)}
        {line("Weekly", u.weekly)}
        {!u.session && !u.weekly && <p className="muted">No limits reported yet.</p>}
        {u.error && (
          <p className="usage-error">
            {u.updatedAt ? "Refresh failed — showing cached data" : "Refresh failed"}
            <span className="muted">{u.error}</span>
          </p>
        )}
      </div>
    </section>
  );
}
