import { useState, type CSSProperties, type ReactNode } from "react";
import type { Model } from "../lib/types";
import { usePopover } from "../app/usePopover";

/** Effort levels both CLIs accept; "" leaves the CLI's default. */
export const EFFORTS = ["", "low", "medium", "high", "xhigh", "max"] as const;

const effortLabel = (e: string) => (e ? e[0].toUpperCase() + e.slice(1) : "Default");

/**
 * The name on the chip: "Sonnet (balanced)" -> "Sonnet"; a built-in level stays,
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
  /** The provider this session is tied to (e.g. "Claude"); others are unavailable. */
  sessionProvider?: string;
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
  children,
}: {
  checked: boolean;
  disabled?: boolean;
  title?: string;
  onPick: () => void;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div
      role="menuitemradio"
      aria-checked={checked}
      aria-disabled={disabled || undefined}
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
  sessionProvider,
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
        {name}
        {chipLevel && <span className="model-chip-effort">{chipLevel}</span>}
        <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M3 4.5 6 7.5 9 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
        </svg>
      </button>
      {open && (
        <div className="menu menu-up model-picker" role="menu" aria-label="Model and effort">
          <input
            autoFocus
            className="menu-search model-picker-search"
            aria-label="Search models"
            placeholder="Search models"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              const first = listed.find((m) => !m.locked);
              if (e.key === "Enter" && first) {
                e.preventDefault();
                onChange?.(first.id);
                setOpen(false);
              }
            }}
          />
          <div className="model-picker-body">
            {showServices && (
              <div role="group" aria-label="AI service" className="model-picker-services">
                {groups.map(([provider, group]) => {
                  // A started session stays with its provider: the others are not a login matter.
                  const other = !!sessionProvider && provider !== sessionProvider;
                  const locked = !other && group.every((m) => m.locked);
                  return (
                    <div key={provider} className="menu-service-row">
                      <Item
                        checked={provider === viewed}
                        disabled={other || locked}
                        title={
                          other
                            ? `This session uses ${sessionProvider}; start a new session to use ${provider}`
                            : locked
                              ? `Log in to use ${provider}`
                              : undefined
                        }
                        onPick={() => setViewed(provider)}
                        className="menu-item model-service"
                      >
                        <span
                          className="provider-badge"
                          data-provider={provider.toLowerCase()}
                          aria-hidden="true"
                        >
                          {provider.slice(0, 1)}
                        </span>
                        <span className="model-service-name">{provider}</span>
                        {other && <span className="menu-note">new session</span>}
                        {locked && (
                          <span className="menu-lock-icon" aria-hidden="true">
                            🔒
                          </span>
                        )}
                      </Item>
                      {locked && (
                        <button
                          type="button"
                          className="menu-login"
                          aria-label={`Log in to ${provider}`}
                          onClick={() => {
                            onLogin?.(provider.toLowerCase());
                            setOpen(false);
                          }}
                        >
                          Log in
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
            <div
              role="group"
              aria-label={words.length ? "Matching models" : viewed ? `${viewed} models` : "Models"}
              className="model-picker-models"
            >
              <div className="menu-head" aria-hidden="true">
                {words.length ? "Matching models" : viewed || "Models"}
              </div>
              {listed.length === 0 && <p className="menu-empty">No model matches.</p>}
              {listed.map((m) => (
                <Item
                  key={m.id}
                  checked={m.id === selected}
                  disabled={m.locked}
                  onPick={() => {
                    onChange?.(m.id);
                    setOpen(false);
                  }}
                >
                  <span>{m.label}</span>
                  {m.id === selected && <Check />}
                </Item>
              ))}
            </div>
          </div>
          {takesEffort && (current.provider ?? "") === viewed && !words.length && (
            <div role="group" aria-label="Effort" className="model-picker-effort">
              <div className="menu-head" aria-hidden="true">
                Effort <span className="model-picker-effort-value">{effortLabel(effort)}</span>
              </div>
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
