import katex from 'katex';
import { marked } from 'marked';

function escapeHtml(raw: string): string {
  return raw
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function sanitizeHtml(html: string): string {
  return html
    .replace(/<script[\s\S]*?<\/script>/gi, '')
    .replace(/<style[\s\S]*?<\/style>/gi, '')
    .replace(/<svg[\s\S]*?<\/svg>/gi, '')
    .replace(/<iframe[\s\S]*?<\/iframe>/gi, '')
    .replace(/<object[\s\S]*?<\/object>/gi, '')
    .replace(/<embed[^>]*>/gi, '')
    .replace(/<form[\s\S]*?<\/form>/gi, '')
    .replace(/<base[^>]*>/gi, '')
    .replace(/<meta[^>]*>/gi, '')
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
    .replace(/(href|src|action)\s*=\s*(["'])\s*(?:javascript|vbscript|data\s*:\s*text\/html)[^"']*\2/gi, '$1=$2#$2')
    .replace(/(?:javascript|vbscript):/gi, '');
}

export interface RenderMarkdownOptions {
  resolveWikilink?: (key: string) => { label: string; exists: boolean };
}

/**
 * Extract unique Obsidian-style `[[citation_key]]` / `[[citation_key|Alias]]`
 * targets outside fenced and inline code blocks.
 */
export function extractWikilinks(source: string): string[] {
  if (!source.trim()) return [];
  const stripped = source.replace(/```[\s\S]*?```|`[^`\n]+`/g, '');
  const found = new Set<string>();
  const re = /\[\[([^\]|\n]+)(?:\|[^\]\n]*)?\]\]/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(stripped)) !== null) {
    const key = match[1].trim();
    if (key) found.add(key);
  }
  return Array.from(found);
}

/**
 * Render Markdown with KaTeX display (`$$...$$`) and inline (`$...$`) LaTeX math,
 * optional `[[citation_key]]` wikilinks, sanitizing user-supplied markup BEFORE
 * restoring trusted KaTeX and wikilink fragments.
 */
export function renderMarkdownWithLatex(
  source: string,
  options?: RenderMarkdownOptions
): string {
  if (!source.trim()) return '';

  const placeholders: string[] = [];
  const stash = (rendered: string): string => {
    const token = `@@SITASIA_MATH_${placeholders.length}@@`;
    placeholders.push(rendered);
    return token;
  };

  // Preserve fenced code blocks from math & wikilink replacement
  const codeProtected = source.replace(/```[\s\S]*?```|`[^`\n]+`/g, (match) => stash(match));

  // Display math $$...$$
  const withDisplay = codeProtected.replace(/\$\$([\s\S]+?)\$\$/g, (_m, expr: string) => {
    try {
      return stash(katex.renderToString(expr.trim(), { displayMode: true, throwOnError: false }));
    } catch {
      return stash(`<pre>${escapeHtml(expr)}</pre>`);
    }
  });

  // Inline math $...$
  const withInline = withDisplay.replace(
    /(^|[^\\$])\$([^\n$]+?)\$/g,
    (_m, lead: string, expr: string) => {
      try {
        return `${lead}${stash(
          katex.renderToString(expr.trim(), { displayMode: false, throwOnError: false })
        )}`;
      } catch {
        return `${lead}${stash(`<code>${escapeHtml(expr)}</code>`)}`;
      }
    }
  );

  // Wikilinks [[citation_key]] or [[citation_key|Alias]]
  const withLinks = withInline.replace(
    /\[\[([^\]|\n]+)(?:\|([^\]\n]*))?\]\]/g,
    (_m, rawKey: string, rawAlias?: string) => {
      const key = rawKey.trim();
      if (!key) return _m;
      const resolved = options?.resolveWikilink?.(key);
      const label = rawAlias?.trim() || resolved?.label || key;
      const exists = resolved?.exists ?? false;
      const cls = exists ? 'sitasia-wikilink' : 'sitasia-wikilink sitasia-wikilink-missing';
      return stash(
        `<button type="button" class="${cls}" data-wikilink="${escapeHtml(key)}">${escapeHtml(label)}</button>`
      );
    }
  );

  // Restore code blocks before Markdown parsing
  const restoredForMarkdown = withLinks.replace(/@@SITASIA_MATH_(\d+)@@/g, (full, idxStr: string) => {
    const value = placeholders[Number(idxStr)];
    if (value && (value.startsWith('```') || value.startsWith('`'))) {
      return value;
    }
    return full;
  });

  const parsed = marked.parse(restoredForMarkdown, { async: false, breaks: true, gfm: true });
  const rawHtml = typeof parsed === 'string' ? parsed : '';

  // Sanitize user-generated HTML (including user <svg>/<style>/event handlers)
  // before restoring trusted KaTeX and wikilink fragments.
  const cleanHtml = sanitizeHtml(rawHtml);

  return cleanHtml.replace(/@@SITASIA_MATH_(\d+)@@/g, (_m, idxStr: string) => {
    return placeholders[Number(idxStr)] ?? '';
  });
}
