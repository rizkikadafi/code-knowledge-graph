/**
 * Utility functions for handling links in different deployment environments
 */

/**
 * Creates a proper link path that works across all deployment environments
 * @param path - The target path (e.g., '/getting-started/usage')
 * @returns A properly formatted link that respects the current base path
 */
export function createLink(path: string): string {
  // Remove leading slash if present for consistency
  const cleanPath = path.startsWith("/") ? path.slice(1) : path;

  if (typeof window !== "undefined") {
    // Client-side: use the current base path from the document
    const base = document.querySelector("base")?.getAttribute("href") || "/";
    return new URL(cleanPath, base).pathname;
  }

  // Server-side: use Astro's base URL
  const base = import.meta.env.BASE_URL || "/";
  return new URL(cleanPath, base).pathname;
}

/**
 * Converts an absolute path to a relative path for use in markdown links
 * @param fromPath - Current page path
 * @param toPath - Target path
 * @returns Relative path string
 */
export function toRelativePath(fromPath: string, toPath: string): string {
  // Remove leading slashes and split into segments
  const fromSegments = fromPath
    .replace(/^\/+|\/+$/g, "")
    .split("/")
    .filter(Boolean);
  const toSegments = toPath
    .replace(/^\/+|\/+$/g, "")
    .split("/")
    .filter(Boolean);

  // Remove the filename from fromPath if present
  if (
    fromSegments.length > 0 &&
    fromSegments[fromSegments.length - 1].includes(".")
  ) {
    fromSegments.pop();
  }

  // Find common prefix
  let commonLength = 0;
  while (
    commonLength < fromSegments.length &&
    commonLength < toSegments.length &&
    fromSegments[commonLength] === toSegments[commonLength]
  ) {
    commonLength++;
  }

  // Build relative path
  const upLevels = fromSegments.length - commonLength;
  const relativeParts = Array(upLevels)
    .fill("..")
    .concat(toSegments.slice(commonLength));

  return relativeParts.length > 0 ? relativeParts.join("/") : ".";
}

/**
 * Validates if a link is internal (relative to the current site)
 * @param href - The link href
 * @returns true if the link is internal
 */
export function isInternalLink(href: string): boolean {
  // Check for external protocols
  if (/^https?:\/\//.test(href)) {
    return false;
  }

  // Check for other protocols
  if (/^[a-z][a-z0-9+.-]*:/.test(href)) {
    return false;
  }

  // Check for fragments only
  if (href.startsWith("#")) {
    return false;
  }

  return true;
}
