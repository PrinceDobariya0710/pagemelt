/** A link from a document is opened only when it is an absolute web address. */
export function webUrl(href: string | undefined): string | null {
  try {
    const url = new URL(href ?? "");
    return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}
