import assert from "node:assert/strict";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";

const __dirname = dirname(fileURLToPath(import.meta.url));
const scraperEntry = resolve(__dirname, "..", "src", "scraper.ts");

async function loadScraper() {
  const result = await esbuild.build({
    entryPoints: [scraperEntry],
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node20",
  });
  const code = result.outputFiles[0].text;
  const url = `data:text/javascript;base64,${Buffer.from(code, "utf8").toString("base64")}`;
  return await import(url);
}

const scraper = await loadScraper();

/**
 * Lightweight DOM adapter for exercising `extractMetadataFromDocument` in Node
 * without external DOM dependencies.
 */
function createMockDoc({ title = "", bodyText = "", metas = [], jsonLd = [], nodes = {} }) {
  const metaEls = metas.map((m) => ({
    textContent: null,
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(m, name) ? m[name] : null;
    },
  }));

  const scriptEls = jsonLd.map((payload) => ({
    textContent: typeof payload === "string" ? payload : JSON.stringify(payload),
    getAttribute(name) {
      return name === "type" ? "application/ld+json" : null;
    },
  }));

  const normalizeNode = (item) =>
    typeof item === "string"
      ? { textContent: item, getAttribute: () => null }
      : {
          textContent: item.text ?? null,
          getAttribute: (name) => item.attrs?.[name] ?? null,
        };

  return {
    title,
    body: { textContent: bodyText },
    querySelectorAll(selector) {
      if (selector === "meta") return metaEls;
      if (selector === 'script[type="application/ld+json"]') return scriptEls;
      const list = nodes[selector];
      if (!list) return [];
      return (Array.isArray(list) ? list : [list]).map(normalizeNode);
    },
    querySelector(selector) {
      const list = this.querySelectorAll(selector);
      return list.length > 0 ? list[0] : null;
    },
  };
}

test("extracts Highwire citation_* metadata from Nature / Springer article", () => {
  const doc = createMockDoc({
    title: "Highly accurate protein structure prediction with AlphaFold - Nature",
    metas: [
      { name: "citation_title", content: "Highly accurate protein structure prediction with AlphaFold" },
      { name: "citation_author", content: "Jumper, John" },
      { name: "citation_author", content: "Richard Evans" },
      { name: "citation_publication_date", content: "2021/07/15" },
      { name: "citation_journal_title", content: "Nature" },
      { name: "citation_volume", content: "596" },
      { name: "citation_issue", content: "7873" },
      { name: "citation_firstpage", content: "583" },
      { name: "citation_lastpage", content: "589" },
      { name: "citation_doi", content: "https://doi.org/10.1038/s41586-021-03819-2" },
      { name: "citation_pdf_url", content: "https://www.nature.com/articles/s41586-021-03819-2.pdf" },
    ],
  });

  const paper = scraper.extractMetadataFromDocument(
    doc,
    "https://www.nature.com/articles/s41586-021-03819-2",
  );

  assert.equal(paper.source_site, "Nature");
  assert.equal(paper.item_type, "article-journal");
  assert.equal(paper.title, "Highly accurate protein structure prediction with AlphaFold");
  assert.deepEqual(paper.authors, [
    { given: "John", family: "Jumper" },
    { given: "Richard", family: "Evans" },
  ]);
  assert.equal(paper.year, 2021);
  assert.equal(paper.venue, "Nature");
  assert.equal(paper.volume, "596");
  assert.equal(paper.issue, "7873");
  assert.equal(paper.pages, "583-589");
  assert.equal(paper.doi, "10.1038/s41586-021-03819-2");
  assert.equal(paper.pdf_url, "https://www.nature.com/articles/s41586-021-03819-2.pdf");
  assert.ok(paper.detected_via.includes("citation_*"));
});

test("extracts Dublin Core metadata from Garuda / SINTA / OJS journal", () => {
  const doc = createMockDoc({
    title: "Penerapan Transformer untuk Klasifikasi Teks Bahasa Indonesia",
    metas: [
      { name: "generator", content: "Open Journal Systems 3.3.0.14" },
      { name: "DC.Title", content: "Penerapan Transformer untuk Klasifikasi Teks Bahasa Indonesia" },
      { name: "DC.Creator", content: "Santoso, Budi" },
      { name: "DC.Creator", content: "Siti Aminah" },
      { name: "DC.Date.issued", content: "2024-03-10" },
      { name: "DC.Source", content: "Jurnal Ilmu Komputer Indonesia" },
      { name: "DC.Identifier.DOI", content: "doi:10.12345/jiki.v12i1.88" },
      { name: "DC.Description", content: "Evaluasi model transformer pada korpus berita Indonesia." },
      { name: "DC.Language", content: "id" },
    ],
  });

  const paper = scraper.extractMetadataFromDocument(
    doc,
    "https://garuda.kemdikbud.go.id/documents/detail/999001",
  );

  assert.equal(paper.source_site, "Garuda / SINTA");
  assert.equal(paper.item_type, "article-journal");
  assert.equal(paper.title, "Penerapan Transformer untuk Klasifikasi Teks Bahasa Indonesia");
  assert.deepEqual(paper.authors, [
    { given: "Budi", family: "Santoso" },
    { given: "Siti", family: "Aminah" },
  ]);
  assert.equal(paper.year, 2024);
  assert.equal(paper.venue, "Jurnal Ilmu Komputer Indonesia");
  assert.equal(paper.doi, "10.12345/jiki.v12i1.88");
  assert.equal(paper.language, "id");
  assert.ok(paper.detected_via.includes("DC.*"));
});

test("extracts arXiv /abs/ page metadata and constructs PDF URL", () => {
  const doc = createMockDoc({
    title: "[1706.03762] Attention Is All You Need",
    nodes: {
      "h1.title": "Title:Attention Is All You Need",
      ".authors a": ["Ashish Vaswani", "Noam Shazeer", "Niki Parmar"],
      "blockquote.abstract": "Abstract: The dominant sequence transduction models are based on complex recurrent or convolutional neural networks.",
      ".dateline": "[Submitted on 12 Jun 2017 (v1), last revised 2 Aug 2023]",
      "td.doi a": { text: "10.48550/arXiv.1706.03762", attrs: { href: "https://doi.org/10.48550/arXiv.1706.03762" } },
    },
  });

  const paper = scraper.extractMetadataFromDocument(doc, "https://arxiv.org/abs/1706.03762");

  assert.equal(paper.source_site, "arXiv");
  assert.equal(paper.item_type, "article");
  assert.equal(paper.title, "Attention Is All You Need");
  assert.equal(paper.arxiv_id, "1706.03762");
  assert.equal(paper.doi, "10.48550/arXiv.1706.03762");
  assert.equal(paper.year, 2017);
  assert.equal(paper.pdf_url, "https://arxiv.org/pdf/1706.03762.pdf");
  assert.equal(paper.authors.length, 3);
  assert.ok(paper.detected_via.includes("arxiv"));
});

test("extracts PubMed metadata including PMID and skipping non-DOI id-links", () => {
  const doc = createMockDoc({
    title: "Deep learning - PubMed",
    nodes: {
      "h1.heading-title": "Deep learning",
      ".authors-list .full-name": ["Yann LeCun", "Yoshua Bengio", "Geoffrey Hinton"],
      "#full-view-journal-trigger": "Nature",
      ".cit": "2015 May 28;521(7553):436-44.",
      ".id-link": [
        { text: "26017442", attrs: { href: "https://pubmed.ncbi.nlm.nih.gov/26017442/" } },
        { text: "10.1038/nature14539", attrs: { href: "https://doi.org/10.1038/nature14539" } },
      ],
      ".abstract-content": "Deep learning allows computational models composed of multiple processing layers.",
    },
  });

  const paper = scraper.extractMetadataFromDocument(
    doc,
    "https://pubmed.ncbi.nlm.nih.gov/26017442/",
  );

  assert.equal(paper.source_site, "PubMed");
  assert.equal(paper.item_type, "article-journal");
  assert.equal(paper.title, "Deep learning");
  assert.equal(paper.pmid, "26017442");
  assert.equal(paper.doi, "10.1038/nature14539");
  assert.equal(paper.venue, "Nature");
  assert.equal(paper.year, 2015);
  assert.equal(paper.authors.length, 3);
  assert.ok(paper.detected_via.includes("pubmed"));
});

test("extracts JSON-LD ScholarlyArticle from @graph on IEEE Xplore", () => {
  const doc = createMockDoc({
    title: "Gradient-Based Learning Applied to Document Recognition | IEEE Xplore",
    jsonLd: [
      {
        "@context": "https://schema.org",
        "@graph": [
          { "@type": "WebPage", name: "Generic wrapper page" },
          {
            "@type": "ScholarlyArticle",
            headline: "Gradient-Based Learning Applied to Document Recognition",
            author: [
              { "@type": "Person", givenName: "Yann", familyName: "LeCun" },
              { "@type": "Person", name: "Leon Bottou" },
            ],
            datePublished: "1998-11-01",
            isPartOf: { "@type": "Periodical", name: "Proceedings of the IEEE", volumeNumber: 86 },
            issueNumber: "11",
            pageStart: "2278",
            pageEnd: "2324",
            identifier: { "@type": "PropertyValue", propertyID: "doi", value: "10.1109/5.726791" },
            publisher: { "@type": "Organization", name: "IEEE" },
            abstract: "Multilayer neural networks trained with back-propagation.",
          },
        ],
      },
    ],
  });

  const paper = scraper.extractMetadataFromDocument(
    doc,
    "https://ieeexplore.ieee.org/document/726791",
  );

  assert.equal(paper.source_site, "IEEE Xplore");
  assert.equal(paper.item_type, "article-journal");
  assert.equal(paper.title, "Gradient-Based Learning Applied to Document Recognition");
  assert.equal(paper.year, 1998);
  assert.equal(paper.venue, "Proceedings of the IEEE");
  assert.equal(paper.volume, "86");
  assert.equal(paper.issue, "11");
  assert.equal(paper.pages, "2278-2324");
  assert.equal(paper.doi, "10.1109/5.726791");
  assert.equal(paper.publisher, "IEEE");
  assert.deepEqual(paper.authors, [
    { given: "Yann", family: "LeCun" },
    { given: "Leon", family: "Bottou" },
  ]);
  assert.ok(paper.detected_via.includes("json-ld"));
});

test("extracts Google Scholar .gs_ri result and falls back to body DOI regex", () => {
  const doc = createMockDoc({
    title: "attention is all you need - Google Scholar",
    bodyText: "Cite this paper using DOI: 10.1145/3292500.3330919.",
    nodes: {
      ".gs_ri": [{ text: "card" }],
      ".gs_ri .gs_rt a": [
        {
          text: "[PDF] Attention is all you need",
          attrs: { href: "https://proceedings.neurips.cc/paper/2017/hash/3f5ee243547dee91fbd053c1c4a845aa-Abstract.html" },
        },
      ],
      ".gs_ri .gs_a": [
        "A Vaswani, N Shazeer, N Parmar… - Advances in neural information processing systems, 2017 - proceedings.neurips.cc",
      ],
      ".gs_ri .gs_rs": ["We propose a new simple network architecture, the Transformer."],
    },
  });

  const paper = scraper.extractMetadataFromDocument(
    doc,
    "https://scholar.google.com/scholar?q=attention+is+all+you+need",
  );

  assert.equal(paper.source_site, "Google Scholar");
  assert.equal(paper.title, "Attention is all you need");
  assert.equal(paper.year, 2017);
  assert.equal(paper.venue, "Advances in neural information processing systems");
  assert.equal(paper.authors.length, 3);
  assert.equal(paper.doi, "10.1145/3292500.3330919");
  assert.ok(paper.detected_via.includes("google-scholar"));
  assert.ok(paper.detected_via.includes("doi-regex"));
});

test("normalizes DOIs, arXiv IDs, and formats/parses author lists", () => {
  assert.equal(scraper.normalizeDoi("https://dx.doi.org/10.1145/3292500.3330919."), "10.1145/3292500.3330919");
  assert.equal(scraper.normalizeDoi("DOI: 10.1000/xyz123;"), "10.1000/xyz123");
  assert.equal(scraper.normalizeDoi("not-a-doi"), undefined);

  assert.equal(scraper.normalizeArxivId("https://arxiv.org/pdf/2401.12345v2.pdf"), "2401.12345v2");
  assert.equal(scraper.normalizeArxivId("arXiv:1706.03762"), "1706.03762");

  const authors = scraper.parseAuthorsInput("Vaswani, Ashish; Noam Shazeer");
  assert.deepEqual(authors, [
    { given: "Ashish", family: "Vaswani" },
    { given: "Noam", family: "Shazeer" },
  ]);
  assert.equal(scraper.formatAuthorsInput(authors), "Vaswani, Ashish; Shazeer, Noam");
});
