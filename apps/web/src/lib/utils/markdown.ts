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

/**
 * Render Markdown with KaTeX display (`$$...$$`) and inline (`$...$`) LaTeX math,
 * sanitizing user-supplied markup BEFORE restoring trusted KaTeX SVG/HTML fragments.
 */
export function renderMarkdownWithLatex(source: string): string {
  if (!source.trim()) return '';

  const placeholders: string[] = [];
  const stash = (rendered: string): string => {
    const token = `@@SITASIA_MATH_${placeholders.length}@@`;
    placeholders.push(rendered);
    return token;
  };

  // Preserve fenced code blocks from math replacement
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

  // Restore code blocks before Markdown parsing
  const restoredForMarkdown = withInline.replace(/@@SITASIA_MATH_(\d+)@@/g, (full, idxStr: string) => {
    const value = placeholders[Number(idxStr)];
    if (value && (value.startsWith('```') || value.startsWith('`'))) {
      return value;
    }
    return full;
  });

  const parsed = marked.parse(restoredForMarkdown, { async: false, breaks: true, gfm: true });
  const rawHtml = typeof parsed === 'string' ? parsed : '';

  // Sanitize user-generated HTML (including user <svg>/<style>/event handlers)
  // before restoring trusted KaTeX fragments.
  const cleanHtml = sanitizeHtml(rawHtml);

  return cleanHtml.replace(/@@SITASIA_MATH_(\d+)@@/g, (_m, idxStr: string) => {
    return placeholders[Number(idxStr)] ?? '';
  });
}
