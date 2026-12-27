import type { Author, Collection, DuplicateReason, ItemType } from '../api/types';

export function formatAuthorsShort(authors: Author[]): string {
  if (!authors || authors.length === 0) return 'Unknown author';
  const last = (a: Author) => a.family || a.literal || a.given || 'Unknown';
  if (authors.length === 1) return last(authors[0]);
  if (authors.length === 2) return `${last(authors[0])} & ${last(authors[1])}`;
  return `${last(authors[0])} et al.`;
}

export function formatAuthorsFull(authors: Author[]): string {
  if (!authors || authors.length === 0) return 'Unknown author';
  return authors
    .map((a) => {
      if (a.literal) return a.literal;
      if (a.given && a.family) return `${a.given} ${a.family}`;
      return a.family || a.given || '';
    })
    .filter(Boolean)
    .join(', ');
}

export const ITEM_TYPE_OPTIONS: { value: ItemType; label: string }[] = [
  { value: 'article-journal', label: 'Journal article' },
  { value: 'paper-conference', label: 'Conference paper' },
  { value: 'book', label: 'Book' },
  { value: 'chapter', label: 'Book chapter' },
  { value: 'thesis', label: 'Thesis' },
  { value: 'report', label: 'Report' },
  { value: 'article', label: 'Preprint / article' },
  { value: 'webpage', label: 'Webpage' },
  { value: 'dataset', label: 'Dataset' },
  { value: 'software', label: 'Software' },
  { value: 'manuscript', label: 'Manuscript' },
  { value: 'misc', label: 'Other' }
];

export function formatItemType(type: ItemType): string {
  return ITEM_TYPE_OPTIONS.find((o) => o.value === type)?.label ?? type;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function formatDuplicateReason(reason: DuplicateReason): string {
  switch (reason.kind) {
    case 'exact_doi':
      return 'Exact DOI match';
    case 'exact_arxiv_id':
      return 'Exact arXiv ID match';
    case 'exact_isbn':
      return 'Exact ISBN match';
    case 'exact_pmid':
      return 'Exact PMID match';
    case 'fuzzy_title_match':
      return `Title similarity ${Math.round(reason.title_similarity * 100)}%`;
  }
}

export interface CollectionTreeNode {
  collection: Collection;
  children: CollectionTreeNode[];
}

export function buildCollectionTree(collections: Collection[]): CollectionTreeNode[] {
  const byId = new Map<string, CollectionTreeNode>();
  for (const col of collections) {
    byId.set(col.id, { collection: col, children: [] });
  }
  const roots: CollectionTreeNode[] = [];
  for (const col of collections) {
    const node = byId.get(col.id)!;
    if (col.parent_id && byId.has(col.parent_id)) {
      byId.get(col.parent_id)!.children.push(node);
    } else {
      roots.push(node);
    }
  }
  const sortNodes = (nodes: CollectionTreeNode[]) => {
    nodes.sort(
      (a, b) =>
        a.collection.sort_order - b.collection.sort_order ||
        a.collection.name.localeCompare(b.collection.name)
    );
    for (const n of nodes) sortNodes(n.children);
  };
  sortNodes(roots);
  return roots;
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    try {
      const textarea = document.createElement('textarea');
      textarea.value = text;
      textarea.style.position = 'fixed';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.focus();
      textarea.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(textarea);
      return ok;
    } catch {
      return false;
    }
  }
}

export function downloadTextFile(filename: string, content: string, mimeType: string): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}
