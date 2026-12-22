import { Fragment, useState, type CSSProperties, type ReactNode } from "react";
import type { Model } from "../lib/types";
import { usePopover } from "../app/usePopover";
import { Icon } from "./Icon";
import ProviderLogo from "./ProviderLogo";

/** Effort levels both CLIs accept; "" leaves the CLI's default. */
export const EFFORTS = ["", "low", "medium", "high", "xhigh", "max"] as const;

/** Short, as Orca shows them: "Med", "XHigh". */
const EFFORT_LABELS: Record<string, string> = {
  "": "Default",
  low: "Low",
  medium: "Med",
  high: "High",
  xhigh: "XHigh",
  max: "Max",
};
const effortLabel = (e: string) => EFFORT_LABELS[e] ?? e;

/**
 * The name on the chip: "Sonnet 5.5" stays "Sonnet 5.5"; a built-in level stays,
 * quietly: "Gemini 3.8 Flash (Low)" -> ["Gemini 3.8 Flash", "Low"].
 */
export function chipName(model: Model): [string, string] {
  const match = /^(.*?)\s*\(([^)]*)\)$/.exec(model.label);
  if (!match) return [model.label, ""];
  return [match[1], model.effort ? match[2] : ""];
}

interface ModelMenuProps {
  models: Model[];
  selected: string;
  effort?: string;
  disabled?: boolean;
  onChange?: (id: string) => void;
  onEffortChange?: (effort: string) => void;
  /** Start the login of a provider (its lower-case id, e.g. "antigravity"). */
  onLogin?: (provider: string) => void;
}

/** Group models by provider, keeping first-seen order; "" holds models with no provider. */
function groupByProvider(models: Model[]): [string, Model[]][] {
  const groups = new Map<string, Model[]>();
  for (const m of models) {
    const key = m.provider ?? "";
    groups.set(key, [...(groups.get(key) ?? []), m]);
  }
  return [...groups];
}

function Item({
  checked,
  disabled,
  title,
  onPick,
  className = "menu-item",
  label,
  children,
}: {
  checked: boolean;
  disabled?: boolean;
  title?: string;
  /** Accessible name, when the content is only an icon. */
  label?: string;
  onPick: () => void;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div
      role="menuitemradio"
      aria-checked={checked}
      aria-disabled={disabled || undefined}
      aria-label={label}
      tabIndex={disabled ? -1 : 0}
      className={className}
      title={title}
      onClick={() => !disabled && onPick()}
      onKeyDown={(e) => {
        if (!disabled && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          onPick();
        }
      }}
    >
      {children}
    </div>
  );
}

const Check = () => (
  <span className="menu-check" aria-hidden="true">
    ✓
  </span>
);

export default function ModelMenu({
  models,
  selected,
  effort = "",
  disabled,
  onChange,
  onEffortChange,
  onLogin,
}: ModelMenuProps) {
  const groups = groupByProvider(models);
  const current = models.find((m) => m.id === selected);
  const { open, setOpen, root } = usePopover();
  // The service whose models are listed: the chosen model's, until another is picked.
  const [viewed, setViewed] = useState(current?.provider ?? groups[0]?.[0] ?? "");

  const [name, level] = current ? chipName(current) : ["Default model", ""];
  const takesEffort = !!onEffortChange && !!current && !current.effort;
  const chipLevel = level || (takesEffort && effort ? effortLabel(effort) : "");
  const [query, setQuery] = useState("");
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  // Searching looks through every service's models; otherwise the viewed service's.
  const listed = words.length
    ? models.filter((m) => words.every((w) => `${m.label} ${m.provider ?? ""}`.toLowerCase().includes(w)))
    : (groups.find(([p]) => p === viewed)?.[1] ?? groups[0]?.[1] ?? []);
  const showServices = groups.length > 1 && !words.length;
  const viewedLocked = (groups.find(([p]) => p === viewed)?.[1] ?? []).every((m) => m.locked);

  return (
    <div className="model-menu" ref={root}>
      <button
        type="button"
        className="model-chip"
        aria-label={`Model: ${current?.label ?? name}${chipLevel && !level ? `, ${chipLevel} effort` : ""}`}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => {
          // Opening shows the chosen model's service; the person can then browse others.
          if (!open) {
            setViewed(current?.provider ?? groups[0]?.[0] ?? "");
            setQuery("");
          }
          setOpen((o) => !o);
        }}
      >
        {current?.provider && <ProviderLogo provider={current.provider} size={14} />}
        <span className="model-chip-name">{name}</span>
        {chipLevel && <span className="model-chip-effort">{chipLevel}</span>}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <div className="menu menu-up model-picker" role="menu" aria-label="Model and effort">
          <label className="model-picker-find">
            <Icon name="search" size={15} />
            <input
              autoFocus
              aria-label="Search models"
              placeholder="Search all models"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                const first = listed.find((m) => !m.locked && !m.needsUpdate);
                if (e.key === "Enter" && first) {
                  e.preventDefault();
                  onChange?.(first.id);
                  setOpen(false);
                }
              }}
            />
          </label>
          <div className="model-picker-body">
            {showServices && (
              <div role="group" aria-label="AI service" className="model-picker-services">
                {groups.map(([provider, group]) => {
                  const locked = group.every((m) => m.locked);
                  return (
                    <Item
                      key={provider}
                      checked={provider === viewed}
                      title={locked ? `${provider}: log in to use it` : provider}
                      label={provider}
                      onPick={() => setViewed(provider)}
                      className="menu-item model-service"
                    >
                      <ProviderLogo provider={provider} />
                      {locked && <span className="model-service-lock" aria-hidden="true" />}
                    </Item>
                  );
                })}
              </div>
            )}
            <div
              key={words.length ? "search" : viewed}
              role="group"
              aria-label={words.length ? "Matching models" : viewed ? `${viewed} models` : "Models"}
              className="model-picker-models"
            >
              {(words.length > 0 || viewedLocked) && (
                <div className="model-picker-head">
                  <span>{words.length ? "Matching models" : viewed || "Models"}</span>
                  {!words.length && viewedLocked && (
                    <button
                      type="button"
                      className="btn btn-small"
                      aria-label={`Log in to ${viewed}`}
                      onClick={() => {
                        onLogin?.(viewed.toLowerCase());
                        setOpen(false);
                      }}
                    >
                      Log in
                    </button>
                  )}
                </div>
              )}
              {listed.length === 0 && <p className="menu-empty">No model matches.</p>}
              {listed.map((m, i) => (
                <Fragment key={m.id}>
                  {m.needsUpdate && !listed[i - 1]?.needsUpdate && (
                    <div className="model-picker-head">Needs a newer Claude Code</div>
                  )}
                  {!m.needsUpdate && listed[i - 1]?.needsUpdate && (
                    <div className="model-picker-sep" role="separator" />
                  )}
                  <Item
                    checked={m.id === selected}
                    disabled={m.locked || m.needsUpdate}
                    title={m.needsUpdate ? "Update Claude Code to use this model" : undefined}
                    onPick={() => {
                      onChange?.(m.id);
                      setOpen(false);
                    }}
                  >
                    <span>{m.label}</span>
                    {words.length > 0 && m.provider && <span className="model-row-detail">{m.provider}</span>}
                    {m.id === selected && <Check />}
                  </Item>
                </Fragment>
              ))}
            </div>
          </div>
          {takesEffort && (current.provider ?? "") === viewed && !words.length && (
            <div role="group" aria-label="Effort" className="model-picker-effort">
              <span className="model-picker-effort-value" aria-hidden="true">
                {effortLabel(effort)}
              </span>
              {/* A slider of stops: each stop is still a radio item for keyboards and readers. */}
              <div
                className="effort-slider"
                style={
                  {
                    "--at": EFFORTS.indexOf(effort as (typeof EFFORTS)[number]) / (EFFORTS.length - 1),
                  } as CSSProperties
                }
              >
                {EFFORTS.map((e) => (
                  <Item
                    key={e || "default"}
                    className="effort-stop"
                    checked={e === effort}
                    title={effortLabel(e)}
                    onPick={() => onEffortChange?.(e)}
                  >
                    <span className="effort-dot" aria-hidden="true" />
                    <span className="effort-name">{effortLabel(e)}</span>
                  </Item>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
