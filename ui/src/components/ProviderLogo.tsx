/** A small mark for each AI service, as in the model picker. */
export default function ProviderLogo({ provider, size = 20 }: { provider: string; size?: number }) {
  const id = provider.toLowerCase();
  if (id === "claude") {
    // A sunburst, in Claude's orange.
    const rays = Array.from({ length: 12 }, (_, i) => i * 30);
    return (
      <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" className="provider-logo">
        {rays.map((deg, i) => (
          <rect
            key={deg}
            x="11"
            y={i % 2 ? 3.5 : 2}
            width="2"
            height={i % 2 ? 7.5 : 9}
            rx="1"
            fill="#d97757"
            transform={`rotate(${deg} 12 12)`}
          />
        ))}
      </svg>
    );
  }
  if (id === "antigravity") {
    // An arch rising to a point, in Google's colours.
    return (
      <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" className="provider-logo">
        <defs>
          <linearGradient id="agy" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#4285f4" />
            <stop offset="0.5" stopColor="#9b72cb" />
            <stop offset="1" stopColor="#d96570" />
          </linearGradient>
        </defs>
        <path
          d="M3 20c2.5 0 3.6-2.6 4.8-5.6C9.3 10.6 10.2 4 12 4s2.7 6.6 4.2 10.4c1.2 3 2.3 5.6 4.8 5.6"
          fill="none"
          stroke="url(#agy)"
          strokeWidth="3"
          strokeLinecap="round"
        />
      </svg>
    );
  }
  return (
    <span className="provider-badge" aria-hidden="true" style={{ width: size, height: size }}>
      {provider.slice(0, 1)}
    </span>
  );
}
