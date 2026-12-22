/**
 * "/version-…" tokens a message can name to compare Odoo versions by their
 * source: `/version-saas-19.3` for an Odoo Online branch, `/version-sh-19.0`
 * and `/version-saas-19.0` for a major version. The backend reads them back.
 */
export function versionTokens(versions: string[]): string[] {
  return versions.flatMap((v) =>
    v.startsWith("saas-") ? [`/version-${v}`] : [`/version-sh-${v}`, `/version-saas-${v}`],
  );
}

/** The "/…" word being typed at the end of `text`, if any. */
export function tokenAt(text: string): string | null {
  const match = /(?:^|\s)(\/[\w.-]*)$/.exec(text);
  return match ? match[1] : null;
}
