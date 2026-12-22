import type { TokenUsage } from "../chat/chatState";

/** Claude's context window, in tokens. */
export const CONTEXT_WINDOW = 200_000;

export interface ContextCircleProps {
  usage: TokenUsage;
  disabled?: boolean;
  onCompact: () => void;
}

/**
 * How full the conversation is, as a small ring. Clicking it shortens the
 * conversation to a summary, so long sessions keep working.
 */
export default function ContextCircle({ usage, disabled, onCompact }: ContextCircleProps) {
  const used = Math.min(1, usage.inputTokens / CONTEXT_WINDOW);
  const percent = Math.round(used * 100);
  const r = 6;
  const length = 2 * Math.PI * r;
  return (
    <button
      type="button"
      className="icon-btn context-circle"
      data-level={percent >= 80 ? "hot" : percent >= 60 ? "warm" : undefined}
      aria-label={`Context ${percent}% full. Compact the conversation`}
      title={`Context ${percent}% full · click to compact the conversation`}
      disabled={disabled}
      onClick={onCompact}
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <circle cx="8" cy="8" r={r} fill="none" stroke="currentColor" strokeOpacity="0.25" strokeWidth="2" />
        <circle
          cx="8"
          cy="8"
          r={r}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeDasharray={`${used * length} ${length}`}
          transform="rotate(-90 8 8)"
        />
      </svg>
    </button>
  );
}
