use std::io::Cursor;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use sitasia_core::ai::{
    build_grounded_prompt, chunk_pdf_pages, cosine_similarity, parse_structured_summary_text,
    rank_relevant_chunks, rank_semantic_candidates_bm25, rank_semantic_candidates_with_embeddings,
    validate_ai_endpoint_url, AiProvider, SemanticCandidate,
};
use sitasia_core::citation::{
    format_citations, list_builtin_styles, CitationFormat, StyleSource,
};
use sitasia_core::dedup::{find_duplicates, merge_items, DedupConfig, DuplicateReason};
use sitasia_core::lookup::arxiv::parse_arxiv_atom;
use sitasia_core::lookup::citation_graph::{
    build_citation_graph, parse_openalex_source_metrics, parse_openalex_work_summary,
    parse_openalex_works_list,
};
use sitasia_core::lookup::crossref::parse_crossref_json;
use sitasia_core::lookup::open_access::{
    arxiv_pdf_candidate, parse_openalex_oa_json, parse_unpaywall_json, validate_oa_pdf_url,
};
use sitasia_core::lookup::openlibrary::parse_openlibrary_json;
use sitasia_core::lookup::pubmed::parse_pubmed_json;
use sitasia_core::lookup::retraction::{
    apply_retraction_to_extra, parse_crossref_retraction_json, parse_openalex_retraction_json,
};
use sitasia_core::lookup::{detect_identifier, Identifier};
use sitasia_core::models::{
    format_pdf_filename, generate_citation_key, generate_citation_key_with_template,
    normalize_doi, Annotation, AnnotationType, Author, ItemDraft, ItemType, Note,
    DEFAULT_CITATION_KEY_TEMPLATE, DEFAULT_PDF_FILENAME_TEMPLATE,
};
use sitasia_core::parsers::bibtex::{export_bibtex, parse_bibtex};
use sitasia_core::parsers::csl_json::{export_csl_json, parse_csl_json};
use sitasia_core::parsers::endnote_xml::{export_endnote_xml, parse_endnote_xml};
use sitasia_core::parsers::obsidian::render_obsidian_note_markdown;
use sitasia_core::parsers::ris::{export_ris, parse_ris};
use sitasia_core::parsers::{export_references, parse_references, ReferenceFormat};
use sitasia_core::pdf::{extract_pdf_bytes, sha256_bytes, sha256_reader};
use uuid::Uuid;

#[test]
fn bibtex_parse_export_roundtrip() {
    let bib = r#"
@article{lecun2015deep,
  title = {Deep learning},
  author = {LeCun, Yann and Bengio, Yoshua and Hinton, Geoffrey},
  journal = {Nature},
  volume = {521},
  number = {7553},
  pages = {436--444},
  year = {2015},
  publisher = {Nature Publishing Group},
  doi = {https://doi.org/10.1038/nature14539},
  abstract = {Deep learning allows computational models composed of multiple processing layers.}
}

@inproceedings{vaswani2017attention,
  title = {Attention is All You Need},
  author = {Vaswani, Ashish and Shazeer, Noam and Parmar, Niki and Uszkoreit, Jakob},
  booktitle = {Advances in Neural Information Processing Systems},
  volume = {30},
  pages = {5998--6008},
  year = {2017},
  eprint = {1706.03762},
  eprinttype = {arXiv}
}

@book{goodfellow2016deep,
  title = {Deep Learning},
  author = {Goodfellow, Ian and Bengio, Yoshua and Courville, Aaron},
  publisher = {MIT Press},
  year = {2016},
  isbn = {978-0-262-03561-3}
}
"#;

    let parsed = parse_bibtex(bib).expect("parse bibtex");
    assert_eq!(parsed.len(), 3);

    let article = &parsed[0];
    assert_eq!(article.item_type, ItemType::ArticleJournal);
    assert_eq!(article.citation_key.as_deref(), Some("lecun2015deep"));
    assert_eq!(article.title, "Deep learning");
    assert_eq!(article.authors.len(), 3);
    assert_eq!(article.authors[0].family.as_deref(), Some("LeCun"));
    assert_eq!(article.authors[0].given.as_deref(), Some("Yann"));
    assert_eq!(article.year, Some(2015));
    assert_eq!(article.venue.as_deref(), Some("Nature"));
    assert_eq!(article.volume.as_deref(), Some("521"));
    assert_eq!(article.issue.as_deref(), Some("7553"));
    assert_eq!(article.pages.as_deref(), Some("436--444"));
    assert_eq!(article.doi.as_deref(), Some("10.1038/nature14539"));

    let conf = &parsed[1];
    assert_eq!(conf.item_type, ItemType::PaperConference);
    assert_eq!(
        conf.venue.as_deref(),
        Some("Advances in Neural Information Processing Systems")
    );
    assert_eq!(conf.arxiv_id.as_deref(), Some("1706.03762"));

    let book = &parsed[2];
    assert_eq!(book.item_type, ItemType::Book);
    assert_eq!(book.publisher.as_deref(), Some("MIT Press"));
    assert_eq!(book.isbn.as_deref(), Some("978-0-262-03561-3"));

    // Export and re-parse round-trip
    let exported = export_bibtex(&parsed);
    let reparsed = parse_bibtex(&exported).expect("re-parse exported bibtex");
    assert_eq!(reparsed.len(), 3);
    assert_eq!(reparsed[0].title, article.title);
    assert_eq!(reparsed[0].doi, article.doi);
    assert_eq!(reparsed[0].venue, article.venue);
    assert_eq!(reparsed[0].year, article.year);
    assert_eq!(reparsed[1].arxiv_id, conf.arxiv_id);
    assert_eq!(reparsed[2].isbn, book.isbn);
}

#[test]
fn ris_parse_export_roundtrip() {
    let ris = "\
TY  - JOUR\r\n\
ID  - lecun2015deep\r\n\
TI  - Deep learning\r\n\
AU  - LeCun, Yann\r\n\
AU  - Bengio, Yoshua\r\n\
AU  - Hinton, Geoffrey\r\n\
PY  - 2015\r\n\
DA  - 2015/05/28\r\n\
JO  - Nature\r\n\
VL  - 521\r\n\
IS  - 7553\r\n\
SP  - 436\r\n\
EP  - 444\r\n\
PB  - Nature Publishing Group\r\n\
DO  - 10.1038/nature14539\r\n\
SN  - 0028-0836\r\n\
KW  - machine learning\r\n\
KW  - neural networks\r\n\
ER  - \r\n\
\r\n\
TY  - CONF\r\n\
ID  - vaswani2017attention\r\n\
TI  - Attention is All You Need\r\n\
AU  - Vaswani, Ashish\r\n\
AU  - Shazeer, Noam\r\n\
PY  - 2017\r\n\
T2  - Advances in Neural Information Processing Systems\r\n\
SP  - 5998\r\n\
EP  - 6008\r\n\
ER  - \r\n";

    let parsed = parse_ris(ris).expect("parse ris");
    assert_eq!(parsed.len(), 2);

    assert_eq!(parsed[0].item_type, ItemType::ArticleJournal);
    assert_eq!(parsed[0].title, "Deep learning");
    assert_eq!(parsed[0].authors.len(), 3);
    assert_eq!(parsed[0].year, Some(2015));
    assert_eq!(parsed[0].date_issued.as_deref(), Some("2015-05-28"));
    assert_eq!(parsed[0].venue.as_deref(), Some("Nature"));
    assert_eq!(parsed[0].pages.as_deref(), Some("436-444"));
    assert_eq!(parsed[0].doi.as_deref(), Some("10.1038/nature14539"));
    assert_eq!(parsed[0].issn.as_deref(), Some("0028-0836"));
    assert_eq!(
        parsed[0].extra_json["keywords"],
        serde_json::json!(["machine learning", "neural networks"])
    );

    assert_eq!(parsed[1].item_type, ItemType::PaperConference);
    assert_eq!(parsed[1].pages.as_deref(), Some("5998-6008"));

    let exported = export_ris(&parsed);
    let reparsed = parse_ris(&exported).expect("re-parse exported ris");
    assert_eq!(reparsed.len(), 2);
    assert_eq!(reparsed[0].title, parsed[0].title);
    assert_eq!(reparsed[0].doi, parsed[0].doi);
    assert_eq!(reparsed[0].pages, parsed[0].pages);
    assert_eq!(reparsed[0].venue, parsed[0].venue);
    assert_eq!(reparsed[1].item_type, ItemType::PaperConference);
}

#[test]
fn csl_json_roundtrip_and_dispatch() {
    let draft = ItemDraft {
        item_type: ItemType::ArticleJournal,
        citation_key: Some("smith2024fast".to_string()),
        title: "Fast Citation Engines in Rust".to_string(),
        authors: vec![
            Author::person("Smith", Some("Alice".to_string())),
            Author::person("Doe", Some("Bob".to_string())),
        ],
        year: Some(2024),
        date_issued: Some("2024-03-15".to_string()),
        venue: Some("Journal of Open Research Software".to_string()),
        volume: Some("12".to_string()),
        issue: Some("1".to_string()),
        pages: Some("1-10".to_string()),
        doi: Some("https://doi.org/10.5334/JORS.999".to_string()),
        ..Default::default()
    };

    let exported = export_csl_json(std::slice::from_ref(&draft)).expect("export csl-json");
    let parsed = parse_csl_json(&exported).expect("parse csl-json array");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].doi.as_deref(), Some("10.5334/jors.999"));
    assert_eq!(parsed[0].date_issued.as_deref(), Some("2024-03-15"));
    assert_eq!(parsed[0].venue.as_deref(), Some("Journal of Open Research Software"));

    // Also accept single object JSON via unified dispatcher.
    let single_obj = r#"{
        "type": "book",
        "id": "knuth1997art",
        "title": "The Art of Computer Programming",
        "author": [{"family": "Knuth", "given": "Donald E."}],
        "issued": {"date-parts": [[1997]]},
        "publisher": "Addison-Wesley"
    }"#;
    let via_dispatch =
        parse_references(ReferenceFormat::CslJson, single_obj).expect("dispatch csl-json");
    assert_eq!(via_dispatch.len(), 1);
    assert_eq!(via_dispatch[0].item_type, ItemType::Book);
    let _ = export_references(ReferenceFormat::BibTeX, &via_dispatch).expect("dispatch export");
}

fn sample_journal_and_conf() -> Vec<ItemDraft> {
    vec![
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            citation_key: Some("lecun2015deep".to_string()),
            title: "Deep learning".to_string(),
            authors: vec![
                Author::person("LeCun", Some("Yann".to_string())),
                Author::person("Bengio", Some("Yoshua".to_string())),
                Author::person("Hinton", Some("Geoffrey".to_string())),
            ],
            year: Some(2015),
            venue: Some("Nature".to_string()),
            volume: Some("521".to_string()),
            issue: Some("7553".to_string()),
            pages: Some("436-444".to_string()),
            doi: Some("10.1038/nature14539".to_string()),
            ..Default::default()
        },
        ItemDraft {
            item_type: ItemType::PaperConference,
            citation_key: Some("vaswani2017attention".to_string()),
            title: "Attention is all you need".to_string(),
            authors: vec![
                Author::person("Vaswani", Some("Ashish".to_string())),
                Author::person("Shazeer", Some("Noam".to_string())),
                Author::person("Parmar", Some("Niki".to_string())),
            ],
            year: Some(2017),
            venue: Some("Advances in Neural Information Processing Systems".to_string()),
            volume: Some("30".to_string()),
            pages: Some("5998-6008".to_string()),
            ..Default::default()
        },
    ]
}

#[test]
fn citation_format_apa_ieee_vancouver_chicago_and_custom_csl() {
    let items = sample_journal_and_conf();
    assert!(list_builtin_styles().len() >= 6);

    // APA 7th
    let apa = format_citations(
        &items,
        &StyleSource::BuiltIn("apa".to_string()),
        CitationFormat::Plain,
    )
    .expect("format APA");
    assert_eq!(apa.in_text.len(), 2);
    assert_eq!(apa.bibliography.len(), 2);
    assert!(
        apa.in_text[0].contains("LeCun et al., 2015"),
        "unexpected APA in-text: {}",
        apa.in_text[0]
    );
    assert!(
        apa.in_text[1].contains("Vaswani et al., 2017"),
        "unexpected APA in-text: {}",
        apa.in_text[1]
    );
    let apa_lecun = apa
        .bibliography
        .iter()
        .find(|b| b.contains("LeCun"))
        .expect("APA bibliography contains LeCun");
    assert!(apa_lecun.contains("Nature"), "missing journal: {apa_lecun}");
    assert!(apa_lecun.contains("521"), "missing volume: {apa_lecun}");
    assert!(apa_lecun.contains("436"), "missing pages: {apa_lecun}");
    assert!(
        apa_lecun.contains("10.1038/nature14539"),
        "missing DOI: {apa_lecun}"
    );
    let apa_vaswani = apa
        .bibliography
        .iter()
        .find(|b| b.contains("Vaswani"))
        .expect("APA bibliography contains Vaswani");
    assert!(
        apa_vaswani.contains("Advances in Neural Information Processing Systems"),
        "missing proceedings title: {apa_vaswani}"
    );

    // IEEE
    let ieee = format_citations(
        &items,
        &StyleSource::BuiltIn("ieee".to_string()),
        CitationFormat::Plain,
    )
    .expect("format IEEE");
    assert_eq!(ieee.in_text[0], "[1]");
    assert_eq!(ieee.in_text[1], "[2]");
    assert_eq!(ieee.bibliography.len(), 2);
    assert!(
        ieee.bibliography[0].contains("Nature"),
        "IEEE entry missing journal: {}",
        ieee.bibliography[0]
    );
    assert!(
        ieee.bibliography[0].contains("10.1038/nature14539"),
        "IEEE entry missing DOI: {}",
        ieee.bibliography[0]
    );
    assert!(
        ieee.bibliography[1].contains("Attention is all you need"),
        "IEEE entry missing title: {}",
        ieee.bibliography[1]
    );

    // Vancouver & Chicago Author-Date
    let vancouver = format_citations(
        &items,
        &StyleSource::BuiltIn("vancouver".to_string()),
        CitationFormat::Html,
    )
    .expect("format Vancouver");
    assert_eq!(vancouver.bibliography.len(), 2);

    let chicago = format_citations(
        &items,
        &StyleSource::BuiltIn("chicago".to_string()),
        CitationFormat::Plain,
    )
    .expect("format Chicago");
    assert!(chicago.in_text[0].contains("2015"));

    // Custom CSL 1.0.2 XML
    let custom_csl = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
  <info>
    <title>Minimal Test Style</title>
    <id>http://example.org/styles/minimal-test</id>
    <updated>2026-01-01T00:00:00+00:00</updated>
  </info>
  <citation>
    <layout prefix="[" suffix="]">
      <text variable="title"/>
    </layout>
  </citation>
  <bibliography>
    <layout>
      <text variable="title"/>
    </layout>
  </bibliography>
</style>"#;
    let custom = format_citations(
        &items[..1],
        &StyleSource::CustomCslXml(custom_csl.to_string()),
        CitationFormat::Plain,
    )
    .expect("format custom CSL");
    assert_eq!(custom.in_text[0], "[Deep learning]");
    assert_eq!(custom.bibliography[0], "Deep learning");
}

#[test]
fn identifier_detection_and_offline_lookup_parsers() {
    assert_eq!(
        detect_identifier("10.1038/NATURE14539").unwrap(),
        Identifier::Doi("10.1038/nature14539".to_string())
    );
    assert_eq!(
        detect_identifier("https://doi.org/10.1145/3292500.3330701").unwrap(),
        Identifier::Doi("10.1145/3292500.3330701".to_string())
    );
    assert_eq!(
        detect_identifier("arXiv:1706.03762v7").unwrap(),
        Identifier::Arxiv("1706.03762v7".to_string())
    );
    assert_eq!(
        detect_identifier("https://arxiv.org/abs/2303.08774").unwrap(),
        Identifier::Arxiv("2303.08774".to_string())
    );
    assert_eq!(
        detect_identifier("hep-th/9901001").unwrap(),
        Identifier::Arxiv("hep-th/9901001".to_string())
    );
    assert_eq!(
        detect_identifier("978-0-262-03561-3").unwrap(),
        Identifier::Isbn("9780262035613".to_string())
    );
    assert_eq!(
        detect_identifier("0-306-40615-2").unwrap(),
        Identifier::Isbn("0306406152".to_string())
    );
    assert_eq!(
        detect_identifier("PMID: 26017442").unwrap(),
        Identifier::Pmid("26017442".to_string())
    );
    assert!(detect_identifier("not-an-identifier").is_err());

    // Crossref JSON fixture
    let crossref_json = r#"{
        "status": "ok",
        "message": {
            "type": "journal-article",
            "title": ["Deep learning"],
            "author": [
                {"given": "Yann", "family": "LeCun"},
                {"given": "Yoshua", "family": "Bengio"}
            ],
            "container-title": ["Nature"],
            "volume": "521",
            "issue": "7553",
            "page": "436-444",
            "publisher": "Springer Science and Business Media LLC",
            "DOI": "10.1038/NATURE14539",
            "ISSN": ["0028-0836"],
            "issued": {"date-parts": [[2015, 5, 28]]},
            "abstract": "<jats:p>Deep learning allows computational models.</jats:p>",
            "URL": "https://doi.org/10.1038/nature14539"
        }
    }"#;
    let cr = parse_crossref_json(crossref_json).expect("parse crossref");
    assert_eq!(cr.item_type, ItemType::ArticleJournal);
    assert_eq!(cr.doi.as_deref(), Some("10.1038/nature14539"));
    assert_eq!(cr.year, Some(2015));
    assert_eq!(cr.date_issued.as_deref(), Some("2015-05-28"));
    assert_eq!(
        cr.abstract_text.as_deref(),
        Some("Deep learning allows computational models.")
    );

    // arXiv Atom XML fixture
    let arxiv_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <entry>
    <id>http://arxiv.org/abs/1706.03762v7</id>
    <published>2017-06-12T17:57:34Z</published>
    <title>Attention Is All
      You Need</title>
    <summary>We propose a new simple network architecture, the Transformer.</summary>
    <author><name>Ashish Vaswani</name></author>
    <author><name>Noam Shazeer</name></author>
    <arxiv:doi>10.48550/arXiv.1706.03762</arxiv:doi>
  </entry>
</feed>"#;
    let ax = parse_arxiv_atom(arxiv_xml).expect("parse arxiv");
    assert_eq!(ax.title, "Attention Is All You Need");
    assert_eq!(ax.authors.len(), 2);
    assert_eq!(ax.year, Some(2017));
    assert_eq!(ax.arxiv_id.as_deref(), Some("1706.03762v7"));
    assert_eq!(ax.doi.as_deref(), Some("10.48550/arxiv.1706.03762"));

    // OpenLibrary JSON fixture
    let ol_json = r#"{
        "ISBN:9780262035613": {
            "title": "Deep Learning",
            "authors": [{"name": "Ian Goodfellow"}, {"name": "Yoshua Bengio"}],
            "publishers": [{"name": "MIT Press"}],
            "publish_date": "November 18, 2016",
            "number_of_pages": 800,
            "url": "https://openlibrary.org/books/OL26444689M/Deep_Learning"
        }
    }"#;
    let ol = parse_openlibrary_json(ol_json, "9780262035613").expect("parse openlibrary");
    assert_eq!(ol.item_type, ItemType::Book);
    assert_eq!(ol.year, Some(2016));
    assert_eq!(ol.publisher.as_deref(), Some("MIT Press"));
    assert_eq!(ol.pages.as_deref(), Some("800"));

    // PubMed ESummary JSON fixture
    let pm_json = r#"{
        "result": {
            "uids": ["26017442"],
            "26017442": {
                "title": "Deep learning.",
                "authors": [{"name": "LeCun Y"}, {"name": "Bengio Y"}],
                "fulljournalname": "Nature",
                "pubdate": "2015 May 28",
                "volume": "521",
                "issue": "7553",
                "pages": "436-44",
                "issn": "0028-0836",
                "articleids": [{"idtype": "doi", "value": "10.1038/nature14539"}]
            }
        }
    }"#;
    let pm = parse_pubmed_json(pm_json, "26017442").expect("parse pubmed");
    assert_eq!(pm.title, "Deep learning");
    assert_eq!(pm.authors[0].family.as_deref(), Some("LeCun"));
    assert_eq!(pm.doi.as_deref(), Some("10.1038/nature14539"));
    assert_eq!(pm.pmid.as_deref(), Some("26017442"));
}

fn build_test_pdf(text: &str, title: &str, author: &str) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![72.into(), 720.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(text.as_bytes().to_vec(), StringFormat::Literal)],
            ),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => resources_id,
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    let info_id = doc.add_object(dictionary! {
        "Title" => Object::String(title.as_bytes().to_vec(), StringFormat::Literal),
        "Author" => Object::String(author.as_bytes().to_vec(), StringFormat::Literal),
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).expect("save synthetic pdf");
    bytes
}

#[test]
fn pdf_sha256_and_text_doi_extraction() {
    // Known SHA-256 of "hello"
    let expected = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    assert_eq!(sha256_bytes(b"hello"), expected);
    assert_eq!(sha256_reader(Cursor::new(b"hello")).unwrap(), expected);

    let pdf_bytes = build_test_pdf(
        "Sitasia Reference Test Paper DOI: 10.1145/3292500.3330701",
        "Reference Test Paper",
        "Alice Smith",
    );
    let expected_hash = sha256_bytes(&pdf_bytes);
    let extraction = extract_pdf_bytes(&pdf_bytes).expect("extract pdf");

    assert_eq!(extraction.sha256_hash, expected_hash);
    assert_eq!(extraction.page_count, 1);
    assert!(
        extraction.extracted_text.contains("Sitasia Reference Test Paper"),
        "unexpected extracted text: {}",
        extraction.extracted_text
    );
    assert_eq!(
        extraction.detected_doi.as_deref(),
        Some("10.1145/3292500.3330701")
    );
    assert_eq!(extraction.title_hint.as_deref(), Some("Reference Test Paper"));
    assert_eq!(extraction.author_hint.as_deref(), Some("Alice Smith"));
}

#[test]
fn duplicate_detection_and_merge() {
    let ws = Uuid::now_v7();

    let doi_a = ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: "Deep Learning".to_string(),
        authors: vec![Author::person("LeCun", Some("Yann".to_string()))],
        year: Some(2015),
        doi: Some("https://doi.org/10.1038/NATURE14539".to_string()),
        ..Default::default()
    }
    .into_item(ws, None);

    let doi_b = ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: "Deep Learning Overview".to_string(),
        authors: vec![Author::person("LeCun", Some("Y.".to_string()))],
        year: Some(2015),
        doi: Some("10.1038/nature14539".to_string()),
        abstract_text: Some("Comprehensive survey of deep learning.".to_string()),
        pages: Some("436-444".to_string()),
        ..Default::default()
    }
    .into_item(ws, None);

    let fuzzy_a = ItemDraft {
        item_type: ItemType::PaperConference,
        title: "Attention Is All You Need".to_string(),
        authors: vec![
            Author::person("Vaswani", Some("Ashish".to_string())),
            Author::person("Shazeer", Some("Noam".to_string())),
        ],
        year: Some(2017),
        ..Default::default()
    }
    .into_item(ws, None);

    let fuzzy_b = ItemDraft {
        item_type: ItemType::PaperConference,
        title: "Attention is All You Need!".to_string(),
        authors: vec![Author::person("Vaswani", Some("A.".to_string()))],
        year: Some(2017),
        doi: Some("10.48550/arxiv.1706.03762".to_string()),
        ..Default::default()
    }
    .into_item(ws, None);

    let distinct = ItemDraft {
        item_type: ItemType::Book,
        title: "The Rust Programming Language".to_string(),
        authors: vec![Author::person("Klabnik", Some("Steve".to_string()))],
        year: Some(2023),
        ..Default::default()
    }
    .into_item(ws, None);

    let items = vec![
        doi_a.clone(),
        doi_b.clone(),
        fuzzy_a.clone(),
        fuzzy_b.clone(),
        distinct,
    ];
    let dups = find_duplicates(&items, &DedupConfig::default());
    assert_eq!(dups.len(), 2, "expected 2 duplicate pairs, got: {dups:?}");

    let doi_pair = dups
        .iter()
        .find(|d| d.primary_id == doi_a.id && d.duplicate_id == doi_b.id)
        .expect("DOI pair detected");
    assert_eq!(doi_pair.confidence, 1.0);
    assert_eq!(doi_pair.reason, DuplicateReason::ExactDoi);

    let fuzzy_pair = dups
        .iter()
        .find(|d| d.primary_id == fuzzy_a.id && d.duplicate_id == fuzzy_b.id)
        .expect("fuzzy pair detected");
    assert!(matches!(
        fuzzy_pair.reason,
        DuplicateReason::FuzzyTitleMatch { .. }
    ));

    // Merge fills missing fields without overwriting primary
    let merged = merge_items(&doi_a, &doi_b);
    assert_eq!(merged.title, "Deep Learning");
    assert_eq!(merged.doi.as_deref(), Some("10.1038/nature14539"));
    assert_eq!(
        merged.abstract_text.as_deref(),
        Some("Comprehensive survey of deep learning.")
    );
    assert_eq!(merged.pages.as_deref(), Some("436-444"));
    assert_eq!(merged.version, doi_a.version + 1);

    // Helper sanity checks
    assert_eq!(
        normalize_doi("doi: 10.1000/XYZ123."),
        "10.1000/xyz123"
    );
    assert_eq!(
        generate_citation_key(
            &[Author::person("Vaswani", Some("Ashish".to_string()))],
            Some(2017),
            "The Attention Mechanism"
        ),
        "vaswani2017attention"
    );
}

#[test]
fn endnote_xml_parse_export_roundtrip() {
    let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<xml>
  <records>
    <record>
      <ref-type name="Journal Article">17</ref-type>
      <contributors>
        <authors>
          <author>LeCun, Yann</author>
          <author>Yoshua Bengio</author>
        </authors>
      </contributors>
      <titles>
        <title>Deep learning &amp; neural nets</title>
        <secondary-title>Nature</secondary-title>
      </titles>
      <dates>
        <year>2015</year>
      </dates>
      <volume>521</volume>
      <number>7553</number>
      <pages>436-444</pages>
      <electronic-resource-num>https://doi.org/10.1038/nature14539</electronic-resource-num>
      <abstract>Multi-layer representation learning.</abstract>
      <keywords>
        <keyword>deep learning</keyword>
        <keyword>neural networks</keyword>
      </keywords>
      <urls>
        <related-urls>
          <url>https://www.nature.com/articles/nature14539</url>
        </related-urls>
      </urls>
      <language>en</language>
    </record>
  </records>
</xml>"#;

    let parsed = parse_endnote_xml(sample).expect("parse endnote xml");
    assert_eq!(parsed.len(), 1);
    let item = &parsed[0];
    assert_eq!(item.item_type, ItemType::ArticleJournal);
    assert_eq!(item.title, "Deep learning & neural nets");
    assert_eq!(item.venue.as_deref(), Some("Nature"));
    assert_eq!(item.year, Some(2015));
    assert_eq!(item.volume.as_deref(), Some("521"));
    assert_eq!(item.issue.as_deref(), Some("7553"));
    assert_eq!(item.pages.as_deref(), Some("436-444"));
    assert_eq!(item.doi.as_deref(), Some("10.1038/nature14539"));
    assert_eq!(item.authors.len(), 2);
    assert_eq!(item.language.as_deref(), Some("en"));
    assert_eq!(item.extra_json["keywords"][0], "deep learning");

    // Round-trip through generic dispatch
    let exported = export_references(ReferenceFormat::EndNoteXml, &parsed).expect("export xml");
    assert!(exported.contains("<secondary-title>Nature</secondary-title>"));
    let reparsed = parse_references(ReferenceFormat::EndNoteXml, &exported).expect("reparse xml");
    assert_eq!(reparsed.len(), 1);
    assert_eq!(reparsed[0].title, item.title);
    assert_eq!(reparsed[0].doi, item.doi);
    assert_eq!(reparsed[0].year, item.year);

    // Reject DOCTYPE / ENTITY payloads
    assert!(parse_endnote_xml("<!DOCTYPE foo><xml></xml>").is_err());
    assert!(parse_endnote_xml("<!ENTITY xxe 'bad'><xml></xml>").is_err());

    // Direct helper export sanity
    let direct = export_endnote_xml(&reparsed);
    assert!(direct.starts_with("<?xml version=\"1.0\""));
}

#[test]
fn custom_citation_key_and_pdf_filename_templates() {
    let authors = vec![
        Author::person("Vaswani", Some("Ashish".to_string())),
        Author::person("Shazeer", Some("Noam".to_string())),
    ];
    let title = "Attention Is All You Need";
    let venue = Some("NeurIPS 2017");

    assert_eq!(
        generate_citation_key_with_template(
            DEFAULT_CITATION_KEY_TEMPLATE,
            &authors,
            Some(2017),
            title,
            venue
        ),
        generate_citation_key(&authors, Some(2017), title)
    );
    assert_eq!(
        generate_citation_key_with_template(
            "[auth]_[year]_[shorttitle:cap]",
            &authors,
            Some(2017),
            title,
            venue
        ),
        "Vaswani_2017_Attention"
    );
    assert_eq!(
        generate_citation_key_with_template(
            "[auth:upper]-[year]-[venue]",
            &authors,
            Some(2017),
            title,
            venue
        ),
        "VASWANI-2017-neurips"
    );
    assert_eq!(
        generate_citation_key_with_template("[auth2][year]", &authors, Some(2017), title, venue),
        "VaswaniShazeer2017"
    );
    assert_eq!(
        generate_citation_key_with_template(
            DEFAULT_CITATION_KEY_TEMPLATE,
            &[],
            None,
            "On the of a",
            None
        ),
        "anonnduntitled"
    );

    assert_eq!(
        format_pdf_filename(
            DEFAULT_PDF_FILENAME_TEMPLATE,
            &authors,
            Some(2017),
            title,
            venue
        ),
        "2017_Vaswani_Attention.pdf"
    );
    // Strip path traversal and prevent duplicate .pdf.pdf extension
    assert_eq!(
        format_pdf_filename(
            "../{year}/{author}:{shorttitle}.pdf",
            &authors,
            Some(2017),
            title,
            venue
        ),
        "2017_Vaswani_Attention.pdf"
    );
}

#[test]
fn open_access_pdf_parsers_and_ssrf_guard() {
    let arxiv = arxiv_pdf_candidate("arXiv:1706.03762").expect("arxiv candidate");
    assert_eq!(arxiv.url, "https://arxiv.org/pdf/1706.03762.pdf");
    assert_eq!(arxiv.source, "arxiv");

    let arxiv_url =
        arxiv_pdf_candidate("https://arxiv.org/abs/2303.08774v2").expect("arxiv abs url");
    assert_eq!(arxiv_url.url, "https://arxiv.org/pdf/2303.08774v2.pdf");

    let openalex_json = r#"{
        "best_oa_location": {
            "pdf_url": "https://arxiv.org/pdf/1706.03762.pdf",
            "version": "submittedVersion",
            "license": "cc-by"
        }
    }"#;
    let oa = parse_openalex_oa_json(openalex_json).expect("openalex candidate");
    assert_eq!(oa.source, "openalex");
    assert_eq!(oa.url, "https://arxiv.org/pdf/1706.03762.pdf");
    assert_eq!(oa.license.as_deref(), Some("cc-by"));

    let unpaywall_json = r#"{
        "best_oa_location": null,
        "oa_locations": [
            { "url_for_pdf": "https://europepmc.org/articles/PMC12345?pdf=render", "version": "publishedVersion", "license": "cc-by" }
        ]
    }"#;
    let upw = parse_unpaywall_json(unpaywall_json).expect("unpaywall candidate");
    assert_eq!(upw.source, "unpaywall");
    assert_eq!(upw.url, "https://europepmc.org/articles/PMC12345?pdf=render");

    // SSRF guard rejects loopback, link-local, private, and non-HTTP schemes
    assert!(validate_oa_pdf_url("http://127.0.0.1:8080/a.pdf").is_err());
    assert!(validate_oa_pdf_url("http://localhost/a.pdf").is_err());
    assert!(validate_oa_pdf_url("http://169.254.169.254/latest").is_err());
    assert!(validate_oa_pdf_url("http://10.0.0.1/x.pdf").is_err());
    assert!(validate_oa_pdf_url("http://192.168.1.5/x.pdf").is_err());
    assert!(validate_oa_pdf_url("http://[::1]/a.pdf").is_err());
    assert!(validate_oa_pdf_url("file:///etc/passwd").is_err());
    assert!(validate_oa_pdf_url("https://arxiv.org/pdf/1706.03762.pdf").is_ok());
}

#[test]
fn retraction_detection_crossref_and_openalex() {
    let crossref_relation = r#"{
        "message": {
            "title": ["Sample Retracted Study"],
            "DOI": "10.1000/retracted-1",
            "relation": {
                "is-retracted-by": [{ "id-type": "doi", "id": "10.1000/notice-1" }]
            }
        }
    }"#;
    let status = parse_crossref_retraction_json(crossref_relation).expect("parse crossref relation");
    assert!(status.retracted);
    assert_eq!(status.notice_doi.as_deref(), Some("10.1000/notice-1"));
    assert_eq!(status.source, "crossref");

    let draft = parse_crossref_json(crossref_relation).expect("crossref draft flags retraction");
    assert_eq!(draft.extra_json["retracted"], serde_json::json!(true));
    assert_eq!(
        draft.extra_json["retraction_notice_doi"],
        serde_json::json!("10.1000/notice-1")
    );

    let crossref_update = r#"{
        "message": {
            "title": ["Another Study"],
            "update-to": [
                {
                    "DOI": "10.1000/notice-2",
                    "type": "retraction",
                    "label": "Retraction note",
                    "updated": { "date-parts": [[2024, 5, 10]] }
                }
            ]
        }
    }"#;
    let upd_status = parse_crossref_retraction_json(crossref_update).expect("parse crossref update");
    assert!(upd_status.retracted);
    assert_eq!(upd_status.notice_doi.as_deref(), Some("10.1000/notice-2"));
    assert_eq!(upd_status.reason.as_deref(), Some("Retraction note"));
    assert_eq!(upd_status.updated_at.as_deref(), Some("2024-05-10"));

    let clean_crossref = r#"{ "message": { "title": ["Valid Paper"], "DOI": "10.1000/ok" } }"#;
    let mut extra = serde_json::json!({ "retracted": true, "retraction_notice_doi": "10.1000/old" });
    let clean_status = parse_crossref_retraction_json(clean_crossref).expect("parse clean crossref");
    assert!(!clean_status.retracted);
    apply_retraction_to_extra(&mut extra, &clean_status);
    assert_eq!(extra["retracted"], serde_json::json!(false));
    assert!(extra.get("retraction_notice_doi").is_none());

    let openalex_retracted = r#"{ "id": "https://openalex.org/W1", "is_retracted": true, "updated_date": "2025-01-01" }"#;
    let oa_status = parse_openalex_retraction_json(openalex_retracted).expect("parse openalex retracted");
    assert!(oa_status.retracted);
    assert_eq!(oa_status.source, "openalex");

    let openalex_clean = r#"{ "id": "https://openalex.org/W2", "is_retracted": false }"#;
    assert!(!parse_openalex_retraction_json(openalex_clean).expect("parse openalex clean").retracted);
}

#[test]
fn openalex_citation_graph_and_journal_metrics_parser() {
    let seed_json: serde_json::Value = serde_json::from_str(
        r#"{
            "id": "https://openalex.org/W2626778328",
            "doi": "https://doi.org/10.48550/arXiv.1706.03762",
            "display_name": "Attention Is All You Need",
            "publication_year": 2017,
            "cited_by_count": 120000,
            "authorships": [
                { "author": { "display_name": "Ashish Vaswani" } },
                { "author": { "display_name": "Noam Shazeer" } }
            ],
            "primary_location": { "source": { "display_name": "NeurIPS" } }
        }"#,
    )
    .expect("seed json");
    let seed = parse_openalex_work_summary(&seed_json, "seed").expect("parse seed");
    assert_eq!(seed.id, "W2626778328");
    assert_eq!(seed.doi.as_deref(), Some("10.48550/arxiv.1706.03762"));
    assert_eq!(seed.year, Some(2017));
    assert_eq!(seed.venue.as_deref(), Some("NeurIPS"));

    let list_json = r#"{
        "results": [
            {
                "id": "https://openalex.org/W100",
                "display_name": "BERT",
                "publication_year": 2018,
                "cited_by_count": 90000,
                "authorships": [{ "author": { "display_name": "Jacob Devlin" } }]
            },
            {
                "id": "https://openalex.org/W2626778328",
                "display_name": "Duplicate Seed"
            }
        ]
    }"#;
    let citing = parse_openalex_works_list(list_json, "cited_by").expect("parse citing list");
    assert_eq!(citing.len(), 2);

    let ref_json: serde_json::Value = serde_json::from_str(
        r#"{ "id": "https://openalex.org/W50", "display_name": "LSTM", "publication_year": 1997, "cited_by_count": 80000 }"#,
    )
    .expect("ref json");
    let ref_node = parse_openalex_work_summary(&ref_json, "reference").expect("parse ref");

    let rel_json: serde_json::Value = serde_json::from_str(
        r#"{ "id": "https://openalex.org/W200", "display_name": "GPT", "publication_year": 2018, "cited_by_count": 40000 }"#,
    )
    .expect("rel json");
    let rel_node = parse_openalex_work_summary(&rel_json, "related").expect("parse rel");

    let source_json = r#"{
        "display_name": "Nature",
        "issn_l": "0028-0836",
        "cited_by_count": 5000000,
        "works_count": 100000,
        "is_oa": false,
        "is_in_doaj": false,
        "country_code": "GB",
        "summary_stats": { "h_index": 1200, "2yr_mean_citedness": 14.5 }
    }"#;
    let metrics = parse_openalex_source_metrics(source_json).expect("parse source metrics");
    assert_eq!(metrics.estimated_quartile.as_deref(), Some("Q1"));
    assert_eq!(metrics.h_index, Some(1200));

    let graph = build_citation_graph(seed, vec![ref_node], citing, vec![rel_node], Some(metrics));
    // Seed deduplicated so total nodes = seed + ref + W100 + rel = 4
    assert_eq!(graph.nodes.len(), 4);
    assert!(graph
        .edges
        .iter()
        .any(|e| e.source == "W2626778328" && e.target == "W50" && e.kind == "cites"));
    assert!(graph
        .edges
        .iter()
        .any(|e| e.source == "W100" && e.target == "W2626778328" && e.kind == "cites"));
    assert!(graph
        .edges
        .iter()
        .any(|e| e.source == "W2626778328" && e.target == "W200" && e.kind == "related"));
}

#[test]
fn obsidian_markdown_export_frontmatter_and_highlights() {
    let draft = ItemDraft {
        item_type: ItemType::ArticleJournal,
        citation_key: Some("vaswani2017attention".to_string()),
        title: "Attention Is All You Need".to_string(),
        abstract_text: Some("We propose the Transformer architecture.".to_string()),
        authors: vec![Author::person("Vaswani", Some("Ashish".to_string()))],
        year: Some(2017),
        venue: Some("NeurIPS".to_string()),
        doi: Some("10.48550/arxiv.1706.03762".to_string()),
        extra_json: serde_json::json!({
            "retracted": false,
            "slr": { "decision": "include", "sinta_quartile": "Q1" }
        }),
        ..Default::default()
    };
    let wid = Uuid::now_v7();
    let item = draft.into_item(wid, None);
    let now = chrono::Utc::now();
    let note = Note {
        id: Uuid::now_v7(),
        workspace_id: wid,
        item_id: Some(item.id),
        title: "Key Idea".to_string(),
        content_md: "Compare with [[devlin2018bert]] for bidirectional encoders.".to_string(),
        version: 1,
        revision: None,
        created_by: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let ann = Annotation {
        id: Uuid::now_v7(),
        workspace_id: wid,
        attachment_id: Uuid::now_v7(),
        annotation_type: AnnotationType::Highlight,
        page_number: 3,
        color_hex: "#facc15".to_string(),
        position_json: serde_json::json!({}),
        selected_text: Some("Multi-head attention allows the model to attend.".to_string()),
        comment: Some("Core mechanism".to_string()),
        created_by: None,
        version: 1,
        revision: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };

    let md = render_obsidian_note_markdown(&item, &[note], &[ann]);
    assert!(md.starts_with("---\n"));
    assert!(md.contains("citation_key: \"vaswani2017attention\""));
    assert!(md.contains("slr_decision: \"include\""));
    assert!(md.contains("sinta_quartile: \"Q1\""));
    assert!(md.contains("[[devlin2018bert]]"));
    assert!(md.contains("### Page 3"));
    assert!(md.contains("> Multi-head attention allows the model to attend."));
    assert!(md.contains("- **Note**: Core mechanism"));
}

#[test]
fn ai_chunking_bm25_retrieval_and_grounded_prompt() {
    let pdf_text = "Introduction to classic recurrent networks and LSTMs.\x0c\
        The Transformer architecture relies entirely on scaled dot-product multi-head self-attention mechanisms.\x0c\
        Experiments on WMT 2014 English-to-German translation achieve 28.4 BLEU.";

    let chunks = chunk_pdf_pages(pdf_text, 400);
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].page_number, Some(1));
    assert_eq!(chunks[1].page_number, Some(2));
    assert_eq!(chunks[2].page_number, Some(3));

    let ranked = rank_relevant_chunks("multi-head self-attention scaled", &chunks, 2);
    assert!(!ranked.is_empty());
    assert_eq!(ranked[0].page_number, Some(2));
    assert!(ranked[0].score > 0.0);

    let prompt = build_grounded_prompt(
        "What mechanism replaces recurrence?",
        "Attention Is All You Need",
        &ranked,
    );
    assert!(prompt.contains("[p. 2]"));
    assert!(prompt.contains("Attention Is All You Need"));

    // Endpoint SSRF / scheme validation
    assert!(validate_ai_endpoint_url(AiProvider::Ollama, "http://127.0.0.1:11434").is_ok());
    assert!(validate_ai_endpoint_url(AiProvider::Ollama, "http://localhost:11434").is_ok());
    assert!(validate_ai_endpoint_url(AiProvider::Ollama, "http://169.254.169.254/latest").is_err());
    assert!(validate_ai_endpoint_url(AiProvider::Ollama, "file:///etc/passwd").is_err());
    assert!(validate_ai_endpoint_url(AiProvider::OpenaiCompatible, "http://example.com").is_err());
    assert!(validate_ai_endpoint_url(AiProvider::OpenaiCompatible, "https://api.openai.com").is_ok());
    assert!(validate_ai_endpoint_url(AiProvider::Gemini, "http://generativelanguage.googleapis.com").is_err());
    assert!(validate_ai_endpoint_url(AiProvider::Gemini, "https://generativelanguage.googleapis.com").is_ok());

    // Structured JSON fenced block + plain text fallback
    let json_raw = "```json\n{\"problem\":\"Seq2Seq bottleneck\",\"method\":\"Transformer\",\"dataset\":\"WMT14\",\"results\":\"28.4 BLEU\",\"limitations\":\"Quadratic attention\"}\n```";
    let parsed_json = parse_structured_summary_text(json_raw);
    assert_eq!(parsed_json.method, "Transformer");
    assert_eq!(parsed_json.results, "28.4 BLEU");
    assert!(parsed_json.markdown.contains("**Method**: Transformer"));

    let text_raw = "- **Problem**: Slow RNN training\n- **Method**: Self-attention\n- **Dataset**: WMT-14\n- **Results**: SOTA\n- **Limitations**: Memory usage";
    let parsed_text = parse_structured_summary_text(text_raw);
    assert_eq!(parsed_text.problem, "Slow RNN training");
    assert_eq!(parsed_text.dataset, "WMT-14");
    assert_eq!(parsed_text.limitations, "Memory usage");
}

#[test]
fn semantic_cosine_and_hybrid_ranking() {
    assert!((cosine_similarity(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
    assert!(cosine_similarity(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    assert_eq!(cosine_similarity(&[1.0], &[1.0, 2.0]), 0.0);
    assert_eq!(cosine_similarity(&[], &[]), 0.0);

    let c1 = SemanticCandidate {
        item_id: Uuid::now_v7(),
        title: "Deep Attention Mechanisms".to_string(),
        text: "Neural sequence modeling without recurrence.".to_string(),
    };
    let c2 = SemanticCandidate {
        item_id: Uuid::now_v7(),
        title: "Database Indexing Overview".to_string(),
        text: "B-trees and inverted search indexes on disk.".to_string(),
    };

    // Conceptual query with zero exact keyword match still ranks c1 first via cosine vector.
    let pairs = vec![(c1.clone(), vec![0.99, 0.01]), (c2.clone(), vec![0.05, 0.95])];
    let hybrid = rank_semantic_candidates_with_embeddings("transformer concept", &[1.0, 0.0], &pairs, 2);
    assert_eq!(hybrid.len(), 2);
    assert_eq!(hybrid[0].item_id, c1.item_id);
    assert_eq!(hybrid[0].mode, "hybrid");
    assert!(hybrid[0].score > hybrid[1].score);

    let fallback = rank_semantic_candidates_bm25("inverted search", &[c1, c2.clone()], 2);
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].item_id, c2.item_id);
    assert_eq!(fallback[0].mode, "bm25_fallback");
}

#[test]
fn indonesian_csl_presets_format_dkk_and_numeric() {
    let items = sample_journal_and_conf();

    let id_ad = format_citations(
        &items,
        &StyleSource::BuiltIn("indonesia-author-date".to_string()),
        CitationFormat::Plain,
    )
    .expect("format Indonesia author-date");
    assert!(
        id_ad.in_text[0].contains("LeCun") && id_ad.in_text[0].contains("dkk.") && id_ad.in_text[0].contains("2015"),
        "unexpected Indonesian author-date in-text: {}",
        id_ad.in_text[0]
    );
    assert!(
        id_ad.bibliography[0].contains("hal.") || id_ad.bibliography[1].contains("hal."),
        "expected Indonesian 'hal.' term in bibliography: {:?}",
        id_ad.bibliography
    );

    let id_num = format_citations(
        &items,
        &StyleSource::BuiltIn("indonesia-ieee".to_string()),
        CitationFormat::Plain,
    )
    .expect("format Indonesia numeric");
    assert_eq!(id_num.in_text[0], "[1]");
    assert_eq!(id_num.in_text[1], "[2]");
    assert!(id_num.bibliography[0].contains("[1]"));
}

#[test]
fn plugins_word_manifest_and_libreoffice_oxt_zip_archive() {
    use sitasia_core::plugins::{
        build_libreoffice_oxt_bytes, crc32_ieee, google_docs_bundle, render_word_manifest_xml,
        sanitize_plugin_origin, GOOGLE_DOCS_APPSSCRIPT_JSON, GOOGLE_DOCS_CODE_GS,
        GOOGLE_DOCS_SIDEBAR_HTML, LIBREOFFICE_ADDONS_XCU, LIBREOFFICE_DESCRIPTION_XML,
        LIBREOFFICE_MANIFEST_XML, LIBREOFFICE_WRITER_PY, WORD_ADDIN_CSS, WORD_ADDIN_HTML,
        WORD_ADDIN_JS,
    };

    assert_eq!(
        sanitize_plugin_origin("http://127.0.0.1:23119").unwrap(),
        "http://127.0.0.1:23119"
    );
    assert_eq!(
        sanitize_plugin_origin("https://sitasia.example.com/").unwrap(),
        "https://sitasia.example.com"
    );
    assert!(sanitize_plugin_origin("javascript:alert(1)").is_err());
    assert!(sanitize_plugin_origin("https://evil.example/<script>").is_err());

    let manifest = render_word_manifest_xml(
        "https://sitasia.example.com/word-addin/index.html?a=1&b=2",
        "0.2.0",
    );
    assert!(manifest.contains("<Version>0.2.0.0</Version>"));
    assert!(manifest.contains(
        r#"<IconUrl DefaultValue="https://sitasia.example.com/word-addin/icon-64.png" />"#
    ));
    assert!(manifest.contains(
        r#"<HighResolutionIconUrl DefaultValue="https://sitasia.example.com/word-addin/icon-128.png" />"#
    ));
    assert!(manifest.contains(
        r#"<SourceLocation DefaultValue="https://sitasia.example.com/word-addin/index.html?a=1&amp;b=2" />"#
    ));

    // Standard IEEE CRC-32 check vector ("123456789" -> 0xCBF43926).
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);

    let oxt = build_libreoffice_oxt_bytes();
    assert!(oxt.starts_with(b"PK\x03\x04"));
    assert!(oxt.len() > 100);
    let eocd_pos = oxt.len() - 22;
    assert_eq!(&oxt[eocd_pos..eocd_pos + 4], b"PK\x05\x06");
    let total_entries = u16::from_le_bytes([oxt[eocd_pos + 10], oxt[eocd_pos + 11]]);
    assert_eq!(total_entries, 5);
    let oxt_lossy = String::from_utf8_lossy(&oxt);
    for entry in [
        "META-INF/manifest.xml",
        "description.xml",
        "Addons.xcu",
        "icon.png",
        "python/sitasia_writer.py",
    ] {
        assert!(oxt_lossy.contains(entry), "missing entry {entry} in .oxt");
    }

    let bundle = google_docs_bundle();
    assert!(bundle.appsscript_json.contains("\"V8\""));
    assert!(bundle.code_gs.contains("function onOpen("));
    assert!(bundle.sidebar_html.contains("google.script.run"));

    // Guard against drift between embedded assets in sitasia-core and extensions/ when present.
    let ext_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions");
    if ext_root.exists() {
        let pairs: &[(&str, &str)] = &[
            ("word-addin/index.html", WORD_ADDIN_HTML),
            ("word-addin/taskpane.css", WORD_ADDIN_CSS),
            ("word-addin/taskpane.js", WORD_ADDIN_JS),
            (
                "libreoffice-writer/META-INF/manifest.xml",
                LIBREOFFICE_MANIFEST_XML,
            ),
            (
                "libreoffice-writer/description.xml",
                LIBREOFFICE_DESCRIPTION_XML,
            ),
            ("libreoffice-writer/Addons.xcu", LIBREOFFICE_ADDONS_XCU),
            (
                "libreoffice-writer/python/sitasia_writer.py",
                LIBREOFFICE_WRITER_PY,
            ),
            (
                "google-docs-addon/appsscript.json",
                GOOGLE_DOCS_APPSSCRIPT_JSON,
            ),
            ("google-docs-addon/Code.gs", GOOGLE_DOCS_CODE_GS),
            ("google-docs-addon/Sidebar.html", GOOGLE_DOCS_SIDEBAR_HTML),
        ];
        for (rel, embedded) in pairs {
            let disk = std::fs::read_to_string(ext_root.join(rel))
                .unwrap_or_else(|e| panic!("failed to read {rel}: {e}"));
            assert_eq!(
                *embedded, disk,
                "embedded plugin asset {rel} drifted from extensions/{rel}"
            );
        }
    }

    // Verify ZIP archive integrity (CRC-32, central directory, offsets) via Python zipfile if available.
    let tmp_path = std::env::temp_dir().join(format!("sitasia-oxt-test-{}.oxt", Uuid::now_v7()));
    std::fs::write(&tmp_path, &oxt).expect("write temp oxt");
    let py_result = std::process::Command::new("python3")
        .args([
            "-c",
            "import sys, zipfile; zf = zipfile.ZipFile(sys.argv[1]); assert zf.testzip() is None; names = sorted(zf.namelist()); assert names == ['Addons.xcu', 'META-INF/manifest.xml', 'description.xml', 'icon.png', 'python/sitasia_writer.py'], names",
        ])
        .arg(&tmp_path)
        .output();
    let _ = std::fs::remove_file(&tmp_path);
        if let Ok(output) = py_result {
        assert!(
            output.status.success(),
            "python3 zipfile validation failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn crossref_title_search_similarity_guard() {
    use sitasia_core::lookup::crossref::parse_crossref_search_json;

    let body = r#"{
        "message": {
            "items": [
                {
                    "type": "journal-article",
                    "title": ["Attention Is All You Need"],
                    "author": [{"given": "Ashish", "family": "Vaswani"}],
                    "issued": {"date-parts": [[2017]]},
                    "DOI": "10.48550/arXiv.1706.03762"
                }
            ]
        }
    }"#;

    let matched = parse_crossref_search_json(body, "Attention is all you need!")
        .expect("parse match")
        .expect("should match close title");
    assert_eq!(matched.title, "Attention Is All You Need");
    assert_eq!(matched.year, Some(2017));

    let rejected = parse_crossref_search_json(body, "Quantum Computing in Healthcare Systems")
        .expect("parse non-match");
    assert!(rejected.is_none());
}

#[test]
fn ai_custom_provider_validation_and_paths() {
    use sitasia_core::ai::{resolve_custom_endpoint, validate_ai_endpoint_url, AiProvider};

    assert!(validate_ai_endpoint_url(AiProvider::Custom, "https://openrouter.ai/api").is_ok());
    assert!(validate_ai_endpoint_url(AiProvider::Custom, "http://127.0.0.1:1234").is_ok());
    assert!(validate_ai_endpoint_url(AiProvider::Custom, "http://remote.example.com").is_err());
    assert!(validate_ai_endpoint_url(AiProvider::Custom, "http://169.254.169.254/latest").is_err());

    assert_eq!(
        resolve_custom_endpoint("https://api.deepseek.com", None, "chat/completions"),
        "https://api.deepseek.com/v1/chat/completions"
    );
    assert_eq!(
        resolve_custom_endpoint("https://openrouter.ai/api/v1", None, "chat/completions"),
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(
        resolve_custom_endpoint("https://my-gateway.example", Some("/custom/chat"), "chat/completions"),
        "https://my-gateway.example/custom/chat"
    );
    assert_eq!(
        resolve_custom_endpoint("https://my-gateway.example/v1/chat/completions", None, "chat/completions"),
        "https://my-gateway.example/v1/chat/completions"
    );
}

#[test]
fn bibtex_duplicate_keys_auto_disambiguate_and_dedup_detects_true_duplicates() {
    use sitasia_core::dedup::{find_duplicates, DedupConfig};
    use sitasia_core::parsers::parse_bibtex;

    let bib = r#"
@article{sulistya2024,
  title = {Optimasi Jaringan Komputer Kampus},
  author = {Sulistya, Yudha Islami},
  year = {2024},
  journal = {Jurnal Informatika},
  note = {contact: test@example.org}
}

@article{sulistya2024,
  title = {Analisis Keamanan Sistem Informasi Modern},
  author = {Sulistya, Yudha Islami},
  year = {2024},
  journal = {Jurnal Teknologi}
}

@article{sulistya2024,
  title = {Optimasi Jaringan Komputer Kampus},
  author = {Sulistya, Yudha Islami},
  year = {2024},
  journal = {Jurnal Informatika}
}
"#;

    let drafts = parse_bibtex(bib).expect("duplicate keys must not fail parsing");
    assert_eq!(drafts.len(), 3);
    assert_eq!(drafts[0].citation_key.as_deref(), Some("sulistya2024"));
    assert_eq!(drafts[1].citation_key.as_deref(), Some("sulistya2024a"));
    assert_eq!(drafts[2].citation_key.as_deref(), Some("sulistya2024b"));

    let ws = Uuid::now_v7();
    let items: Vec<sitasia_core::Item> = drafts.into_iter().map(|d| d.into_item(ws, None)).collect();
    let dups = find_duplicates(&items, &DedupConfig::default());
    assert!(
        !dups.is_empty(),
        "true duplicate paper imported with disambiguated key must be flagged by Duplicates detector"
    );
    assert!(dups
        .iter()
        .any(|c| (c.primary_id == items[0].id && c.duplicate_id == items[2].id)
            || (c.primary_id == items[2].id && c.duplicate_id == items[0].id)));
}

#[test]
fn paper_search_parsers_and_dedup_merge() {
    use sitasia_core::lookup::paper_search::{
        merge_and_deduplicate_paper_results, parse_arxiv_search_atom,
        parse_crossref_works_search_json, parse_openalex_search_json,
        parse_semantic_scholar_search_json,
    };

    let oa_json = r#"{
        "results": [{
            "id": "https://openalex.org/W1",
            "title": "Attention Is All You Need",
            "type": "article",
            "publication_year": 2017,
            "cited_by_count": 100000,
            "doi": "https://doi.org/10.48550/arXiv.1706.03762",
            "authorships": [{"author": {"display_name": "Ashish Vaswani"}}],
            "primary_location": {"source": {"display_name": "NeurIPS"}},
            "open_access": {"oa_url": "https://arxiv.org/pdf/1706.03762.pdf"},
            "abstract_inverted_index": {"Transformers": [0], "use": [1], "attention.": [2]}
        }]
    }"#;
    let oa = parse_openalex_search_json(oa_json).expect("parse openalex");
    assert_eq!(oa.len(), 1);
    assert_eq!(oa[0].abstract_text.as_deref(), Some("Transformers use attention."));

    let s2_json = r#"{
        "data": [{
            "paperId": "s2-1",
            "title": "Attention Is All You Need",
            "year": 2017,
            "venue": "NeurIPS",
            "citationCount": 125000,
            "abstract": "We propose a new simple network architecture, the Transformer, based solely on attention mechanisms.",
            "externalIds": {"DOI": "10.48550/arXiv.1706.03762", "ArXiv": "1706.03762"},
            "authors": [{"name": "Ashish Vaswani"}]
        }]
    }"#;
    let s2 = parse_semantic_scholar_search_json(s2_json).expect("parse s2");
    assert_eq!(s2.len(), 1);
    assert_eq!(s2[0].arxiv_id.as_deref(), Some("1706.03762"));

    let cr_json = r#"{
        "message": {
            "items": [{
                "type": "journal-article",
                "title": ["Deep Learning"],
                "author": [{"given": "Yann", "family": "LeCun"}],
                "issued": {"date-parts": [[2015]]},
                "DOI": "10.1038/nature14539",
                "is-referenced-by-count": 70000
            }]
        }
    }"#;
    let cr = parse_crossref_works_search_json(cr_json).expect("parse crossref");
    assert_eq!(cr.len(), 1);

    let ax_xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <entry>
            <id>http://arxiv.org/abs/1706.03762v7</id>
            <published>2017-06-12T17:57:34Z</published>
            <title>Attention Is All You Need</title>
            <summary>Short summary</summary>
            <author><name>Ashish Vaswani</name></author>
        </entry>
    </feed>"#;
    let ax = parse_arxiv_search_atom(ax_xml).expect("parse arxiv");
    assert_eq!(ax.len(), 1);
    assert_eq!(ax[0].year, Some(2017));

    let merged = merge_and_deduplicate_paper_results(vec![oa, s2, cr, ax], None, None, false, 10);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].title, "Attention Is All You Need");
    assert_eq!(merged[0].citation_count, Some(125000));
    assert!(merged[0].sources.contains(&"openalex".to_string()));
    assert!(merged[0].sources.contains(&"semantic_scholar".to_string()));
    assert!(merged[0].oa_pdf_url.is_some());
}

#[test]
fn author_profile_openalex_orcid_and_sinta_parsers() {
    use sitasia_core::lookup::author_profile::{
        parse_openalex_authors_json, parse_orcid_works_json, parse_sinta_author_html,
    };

    let oa = r#"{
        "results": [{
            "id": "https://openalex.org/A5001234567",
            "display_name": "Yudha Islami Sulistya",
            "orcid": "https://orcid.org/0000-0002-1234-5678",
            "works_count": 24,
            "cited_by_count": 180,
            "last_known_institutions": [{"display_name": "Universitas Indonesia"}],
            "summary_stats": {"h_index": 7, "i10_index": 5}
        }]
    }"#;
    let profiles = parse_openalex_authors_json(oa).expect("parse authors");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, "A5001234567");
    assert_eq!(profiles[0].orcid.as_deref(), Some("0000-0002-1234-5678"));
    assert_eq!(profiles[0].h_index, Some(7));

    let orcid = r#"{
        "group": [{
            "work-summary": [{
                "put-code": 42,
                "title": {"title": {"value": "Adaptive Routing for Campus Networks"}},
                "publication-date": {"year": {"value": "2024"}},
                "journal-title": {"value": "Jurnal Jaringan"},
                "external-ids": {"external-id": [{"external-id-type": "doi", "external-id-value": "10.1234/jj.2024.42"}]}
            }]
        }]
    }"#;
    let works = parse_orcid_works_json(orcid).expect("parse orcid works");
    assert_eq!(works.len(), 1);
    assert_eq!(works[0].doi.as_deref(), Some("10.1234/jj.2024.42"));
    assert_eq!(works[0].year, Some(2024));

    let sinta_html = r##"
        <h3><a href="#">Yudha Islami Sulistya</a></h3>
        <div class="meta-profile"><a href="#">Universitas Contoh</a></div>
        <div class="stat-num">412</div><div class="stat-text">SINTA Score Overall</div>
        <div class="stat-num">185</div><div class="stat-text">SINTA Score 3Yr</div>
    "##;
    let sinta = parse_sinta_author_html(sinta_html, "6123456");
    assert_eq!(sinta.name.as_deref(), Some("Yudha Islami Sulistya"));
    assert_eq!(sinta.affiliation.as_deref(), Some("Universitas Contoh"));
    assert_eq!(sinta.sinta_score_overall.as_deref(), Some("412"));
    assert_eq!(sinta.sinta_score_3yr.as_deref(), Some("185"));
}

#[test]
fn builtin_styles_catalog_and_multi_paper_document_clusters() {
    use sitasia_core::citation::{format_citation_clusters, CitationClusterEntry};

    let styles = list_builtin_styles();
    assert!(
        styles.len() >= 75,
        "expected >= 75 built-in CSL styles, got {}",
        styles.len()
    );
    let ids: Vec<&str> = styles.iter().map(|(id, _)| *id).collect();
    for expected in [
        "apa",
        "ieee",
        "vancouver",
        "chicago",
        "harvard",
        "mla",
        "indonesia-author-date",
        "indonesia-ieee",
        "association-for-computing-machinery",
        "springer-lecture-notes-in-computer-science",
        "nature",
        "elsevier-harvard",
        "american-medical-association",
    ] {
        assert!(ids.contains(&expected), "missing built-in style {expected}");
    }

    let papers = vec![
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            title: "First Study".to_string(),
            authors: vec![Author::person("Alpha", Some("A.".to_string()))],
            year: Some(2021),
            venue: Some("Journal One".to_string()),
            ..Default::default()
        },
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            title: "Second Study".to_string(),
            authors: vec![Author::person("Beta", Some("B.".to_string()))],
            year: Some(2022),
            venue: Some("Journal Two".to_string()),
            ..Default::default()
        },
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            title: "Third Study".to_string(),
            authors: vec![Author::person("Gamma", Some("C.".to_string()))],
            year: Some(2023),
            venue: Some("Journal Three".to_string()),
            ..Default::default()
        },
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            title: "Fourth Study".to_string(),
            authors: vec![Author::person("Delta", Some("D.".to_string()))],
            year: Some(2024),
            venue: Some("Journal Four".to_string()),
            ..Default::default()
        },
    ];

    let clusters = vec![
        vec![CitationClusterEntry {
            index: 0,
            ..Default::default()
        }],
        vec![
            CitationClusterEntry {
                index: 1,
                ..Default::default()
            },
            CitationClusterEntry {
                index: 2,
                ..Default::default()
            },
            CitationClusterEntry {
                index: 3,
                ..Default::default()
            },
        ],
        vec![
            CitationClusterEntry {
                index: 0,
                ..Default::default()
            },
            CitationClusterEntry {
                index: 2,
                ..Default::default()
            },
        ],
    ];

    let ieee = format_citation_clusters(
        &papers,
        &clusters,
        &StyleSource::BuiltIn("ieee".to_string()),
        CitationFormat::Plain,
        None,
    )
    .expect("ieee cluster format");
    assert_eq!(ieee.in_text.len(), 3);
    assert_eq!(ieee.in_text[0], "[1]");
    assert!(
        ieee.in_text[1].contains('2') && ieee.in_text[1].contains('4'),
        "expected multi-paper IEEE cluster [2]-[4], got {}",
        ieee.in_text[1]
    );
    assert!(
        !ieee.in_text[1].contains('1'),
        "cluster 1 must not reuse [1], got {}",
        ieee.in_text[1]
    );
    assert!(
        ieee.in_text[2].contains('1') && ieee.in_text[2].contains('3'),
        "expected reused IEEE numbers [1], [3], got {}",
        ieee.in_text[2]
    );
    assert_eq!(ieee.bibliography.len(), 4);

    let apa = format_citation_clusters(
        &papers,
        &clusters,
        &StyleSource::BuiltIn("apa".to_string()),
        CitationFormat::Plain,
        None,
    )
    .expect("apa cluster format");
    assert_eq!(apa.in_text.len(), 3);
    assert!(
        apa.in_text[1].contains("Beta")
            && apa.in_text[1].contains("Gamma")
            && apa.in_text[1].contains("Delta")
            && apa.in_text[1].contains("; "),
        "expected combined APA citation, got {}",
        apa.in_text[1]
    );

    let opts_res = format_citation_clusters(
        &papers,
        &[vec![CitationClusterEntry {
            index: 0,
            locator: Some("42".to_string()),
            prefix: Some("see".to_string()),
            suffix: Some("emphasis added".to_string()),
            suppress_author: true,
        }]],
        &StyleSource::BuiltIn("apa".to_string()),
        CitationFormat::Plain,
        Some("id-ID"),
    )
    .expect("apa locator/affix/suppress/locale");
    assert_eq!(opts_res.in_text.len(), 1);
    assert!(
        opts_res.in_text[0].contains("see ")
            && opts_res.in_text[0].contains("42")
            && opts_res.in_text[0].contains("emphasis added")
            && !opts_res.in_text[0].contains("Alpha"),
        "unexpected formatted citation with options: {}",
        opts_res.in_text[0]
    );
}

#[test]
fn pdf_garbage_title_filter_and_first_page_heuristics() {
    use sitasia_core::pdf::{
        extract_first_page_title_hint, extract_year_hint, is_garbage_pdf_title,
    };

    for bad in [
        "",
        "abc",
        "Untitled",
        "document",
        "Microsoft Word - paper.docx",
        "1-s2.0-S0957417423001234-main.pdf",
        "s41586-021-03819-2",
        "550e8400-e29b-41d4-a716-446655440000",
        "a1b2c3d4e5f6789012345",
        "https://example.com/paper.pdf",
    ] {
        assert!(is_garbage_pdf_title(bad), "expected garbage title for {bad:?}");
    }
    assert!(!is_garbage_pdf_title("Attention Is All You Need"));
    assert!(!is_garbage_pdf_title("Deep Learning for Scientific Citation Analysis"));

    let sample_page = "\
ELSEVIER\n\
Journal homepage: www.elsevier.com/locate/eswa\n\
Available online 12 March 2024\n\
ORIGINAL ARTICLE\n\
Adaptive Neural Ranking for Offline Reference Managers\n\
Yudha Islami Sulistya, Jane Doe\n\
© 2024 Elsevier Ltd. All rights reserved.\n";
    assert_eq!(
        extract_first_page_title_hint(sample_page).as_deref(),
        Some("Adaptive Neural Ranking for Offline Reference Managers")
    );
    assert_eq!(extract_year_hint(sample_page), Some(2024));
}

#[test]
fn pdf_extracts_xmp_metadata_and_link_annotation_doi() {
    use sitasia_core::pdf::extract_pdf_bytes;

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![50.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal("Plain body without DOI text")]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));

    let annot_id = doc.add_object(dictionary! {
        "Type" => "Annot",
        "Subtype" => "Link",
        "Rect" => vec![50.into(), 700.into(), 200.into(), 720.into()],
        "A" => dictionary! {
            "S" => "URI",
            "URI" => Object::string_literal("https://doi.org/10.1145/3534678.3539999"),
        },
    });
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "Annots" => vec![annot_id.into()],
    });
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => vec![page_id.into()],
        "Count" => 1,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let xmp_xml = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
    <rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:prism="http://prismstandard.org/namespaces/basic/2.0/">
      <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Self-Hosted Citation Engines at Scale</rdf:li></rdf:Alt></dc:title>
      <dc:creator><rdf:Seq><rdf:li>Yudha Sulistya</rdf:li><rdf:li>Budi Santoso</rdf:li></rdf:Seq></dc:creator>
      <prism:publicationName>Journal of Open Science Systems</prism:publicationName>
      <prism:coverDate>2025-06-15</prism:coverDate>
    </rdf:Description>
  </rdf:RDF>
</x:xmpmeta>"#;
    let xmp_id = doc.add_object(Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        xmp_xml.as_bytes().to_vec(),
    ));
    let info_id = doc.add_object(dictionary! {
        "Title" => Object::String(b"1-s2.0-S0000000025000012-main.pdf".to_vec(), StringFormat::Literal),
    });
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
        "Metadata" => xmp_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);

    let mut pdf_bytes = Vec::new();
    doc.save_to(&mut pdf_bytes).unwrap();

    let extracted = extract_pdf_bytes(&pdf_bytes).expect("extract pdf");
    assert_eq!(
        extracted.detected_doi.as_deref(),
        Some("10.1145/3534678.3539999")
    );
    assert_eq!(
        extracted.title_hint.as_deref(),
        Some("Self-Hosted Citation Engines at Scale")
    );
    assert_eq!(
        extracted.author_hint.as_deref(),
        Some("Yudha Sulistya; Budi Santoso")
    );
    assert_eq!(
        extracted.venue_hint.as_deref(),
        Some("Journal of Open Science Systems")
    );
    assert_eq!(extracted.year_hint, Some(2025));
}

#[test]
fn paper_search_pagination_urls_parsers_and_s2_warning() {
    use sitasia_core::lookup::paper_search::{
        build_arxiv_search_url, build_crossref_search_url, build_openalex_search_url,
        build_semantic_scholar_search_url, format_s2_rate_limit_warning,
        parse_arxiv_search_page, parse_crossref_works_search_page, parse_openalex_search_page,
        parse_semantic_scholar_search_page,
    };

    // URL builders for page 1 and page 3
    let oa_p1 = build_openalex_search_url("Machine learning", Some(2020), Some(2025), 1, 10);
    assert!(oa_p1.contains("per-page=10&page=1"));
    assert!(oa_p1.contains("publication_year%3A%3E%3D2020"));
    let oa_p3 = build_openalex_search_url("Machine learning", None, None, 3, 15);
    assert!(oa_p3.contains("per-page=15&page=3"));

    // S2 caps limit at 10 without key and 15 with key, and offsets properly
    let s2_nokey = build_semantic_scholar_search_url("Machine learning", Some(2020), Some(2024), 3, 25, false);
    assert!(s2_nokey.contains("offset=20&limit=10"));
    assert!(s2_nokey.contains("&year=2020-2024"));
    let s2_key = build_semantic_scholar_search_url("Machine learning", Some(2020), None, 2, 25, true);
    assert!(s2_key.contains("offset=15&limit=15"));
    assert!(s2_key.contains("&year=2020-"));

    let cr_p3 = build_crossref_search_url("Machine learning", 3, 10);
    assert!(cr_p3.contains("rows=10&offset=20"));
    let ax_p3 = build_arxiv_search_url("Machine learning", 3, 10);
    assert!(ax_p3.contains("start=20&max_results=10"));

    // Page-aware parsers read total & has_more accurately
    let oa_page = parse_openalex_search_page(
        r#"{"meta":{"count":42},"results":[{"id":"W1","title":"Paper A","publication_year":2024}]}"#,
        1,
        10,
    )
    .expect("openalex page");
    assert_eq!(oa_page.total, Some(42));
    assert!(oa_page.has_more);
    assert_eq!(oa_page.items.len(), 1);

    let s2_page = parse_semantic_scholar_search_page(
        r#"{"total":100,"offset":10,"next":20,"data":[{"paperId":"p1","title":"Paper B","year":2023}]}"#,
        10,
    )
    .expect("s2 page");
    assert_eq!(s2_page.total, Some(100));
    assert!(s2_page.has_more);
    assert_eq!(s2_page.items.len(), 1);

    let cr_page = parse_crossref_works_search_page(
        r#"{"message":{"total-results":5,"items":[{"type":"journal-article","title":["Paper C"],"issued":{"date-parts":[[2022]]}}]}}"#,
        10,
        10,
    )
    .expect("crossref page");
    assert_eq!(cr_page.total, Some(5));
    assert!(!cr_page.has_more);

    let ax_page = parse_arxiv_search_page(
        r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
            <opensearch:totalResults>25</opensearch:totalResults>
            <entry>
                <id>http://arxiv.org/abs/2401.00001v1</id>
                <published>2024-01-01T00:00:00Z</published>
                <title>Paper D</title>
                <summary>Summary</summary>
                <author><name>Jane Doe</name></author>
            </entry>
        </feed>"#,
        0,
        10,
    )
    .expect("arxiv page");
    assert_eq!(ax_page.total, Some(25));
    assert!(ax_page.has_more);
    assert_eq!(ax_page.items.len(), 1);

    // Rate limit warning omits raw URLs and guides user based on API key presence
    let warn_no_key = format_s2_rate_limit_warning(20, false);
    assert!(!warn_no_key.contains("https://"));
    assert!(warn_no_key.contains("API key"));
    assert!(warn_no_key.contains("20s"));

    let warn_with_key = format_s2_rate_limit_warning(15, true);
    assert!(!warn_with_key.contains("https://"));
    assert!(warn_with_key.contains("15s"));
    assert!(!warn_with_key.contains("add a Semantic Scholar API key"));
}

#[test]
fn bibtex_mendeley_empty_and_missing_keys_import_cleanly() {
    let raw = r#"
@article{,
  title = {First Paper Without Key},
  author = {Smith, John},
  journal = {Journal One},
  year = {2023}
}
@inproceedings{  ,
  title = {Second Paper With Spaced Empty Key},
  author = {Doe, Jane},
  booktitle = {Conf Two},
  year = {2024}
}
@article{
  ,
  title = {Third Paper With Multiline Empty Key},
  author = {Smith, John},
  journal = {Journal Three},
  year = {2023}
}
@misc{
  title = {Fourth Paper Missing Key And Comma},
  author = {Tan, Wei},
  year = {2025}
}
"#;
    let parsed = parse_bibtex(raw).expect("Mendeley empty/missing keys must parse cleanly");
    assert_eq!(parsed.len(), 4);
    let keys: std::collections::HashSet<String> = parsed
        .iter()
        .map(|d| d.citation_key.clone().expect("generated citation key"))
        .collect();
    assert_eq!(keys.len(), 4, "all generated citation keys must be unique");
    for key in &keys {
        assert!(!key.is_empty());
        assert!(!key.starts_with("__sitasia_empty_key_"));
    }
}

#[test]
fn parse_bibtex_recovers_from_unclosed_brace_and_eof() {
    let raw = r#"
@article{first2023,
  title = {Healthy First Paper},
  author = {Alice Smith},
  journal = {Journal A},
  year = {2023}
}
@article{broken2024,
  title = {Mendeley Paper With Unclosed Brace},
  author = {Bob Jones and Carol Lee},
  abstract = {Formula {x = \frac{1}{2} without closing brace in abstract},
  journal = {Journal B},
  year = {2024},
  doi = {10.1000/broken2024}
}
@inproceedings{truncated2025,
  title = {Paper Truncated At EOF},
  author = {Dan Tan},
  booktitle = {Conf C},
  year = {2025}
"#;
    let parsed = parse_bibtex(raw).expect("must recover from unclosed brace and EOF truncation");
    assert_eq!(parsed.len(), 3, "all 3 entries should be recovered");
    assert_eq!(parsed[0].title, "Healthy First Paper");
    assert_eq!(parsed[1].doi.as_deref(), Some("10.1000/broken2024"));
    assert_eq!(parsed[2].title, "Paper Truncated At EOF");
}

#[test]
fn parse_bibtex_handles_large_mendeley_batch_with_corrupted_entries() {
    let mut raw = String::new();
    for i in 0..250 {
        if i == 42 {
            raw.push_str(&format!(
                "@article{{key{i},\n  title = {{Paper {i} With Stray {{ Brace}},\n  author = {{Author, Test}},\n  year = {{2024}},\n  abstract = {{Unclosed {{brace here}}\n}}\n"
            ));
        } else if i == 150 {
            raw.push_str(&format!(
                "@article{{,\n  title = {{Empty Key Paper {i}}},\n  author = {{Author, Test}},\n  year = {{2023}}\n}}\n"
            ));
        } else if i == 249 {
            raw.push_str(&format!(
                "@inproceedings{{dup_key,\n  title = {{Final Truncated Paper {i}}},\n  author = {{Author, Test}},\n  booktitle = {{Conf X}},\n  year = {{2025}}\n"
            ));
        } else {
            let key = if i % 25 == 0 {
                "dup_key".to_string()
            } else {
                format!("key{i}")
            };
            raw.push_str(&format!(
                "@article{{{key},\n  title = {{Valid Paper {i}}},\n  author = {{Doe, Jane}},\n  journal = {{Journal Test}},\n  year = {{{}}}\n}}\n",
                2000 + (i % 25)
            ));
        }
    }
    let parsed = parse_bibtex(&raw).expect("250-entry corrupted Mendeley batch must parse");
    assert_eq!(parsed.len(), 250, "expected all 250 entries to be recovered");
    let keys: std::collections::HashSet<String> = parsed
        .iter()
        .map(|d| d.citation_key.clone().expect("citation key"))
        .collect();
    assert_eq!(keys.len(), 250, "all 250 citation keys must be unique");
}

#[test]
fn extract_ojs_pdf_url_handles_meta_tags_and_download_links() {
    use sitasia_core::lookup::open_access::extract_ojs_pdf_url_from_html;

    let meta_html = r#"<html><head>
        <meta name="citation_pdf_url" content="https://jurnal.fikom.umi.ac.id/index.php/ILKOM/article/download/1541/pdf" />
    </head><body></body></html>"#;
    assert_eq!(
        extract_ojs_pdf_url_from_html(
            meta_html,
            "https://jurnal.fikom.umi.ac.id/index.php/ILKOM/article/view/1541"
        )
        .as_deref(),
        Some("https://jurnal.fikom.umi.ac.id/index.php/ILKOM/article/download/1541/pdf")
    );

    let rev_meta_html = r#"<html><head>
        <meta content='/index.php/JTI/article/download/99/45?inline=0&amp;v=1' name='citation_pdf_url'>
    </head></html>"#;
    assert_eq!(
        extract_ojs_pdf_url_from_html(
            rev_meta_html,
            "https://ojs.kampus.ac.id/index.php/JTI/article/view/99"
        )
        .as_deref(),
        Some("https://ojs.kampus.ac.id/index.php/JTI/article/download/99/45?inline=0&v=1")
    );

    let anchor_html = r#"<html><body>
        <a class="obj_galley_link pdf" href="/index.php/ILKOM/article/download/1541/888">PDF</a>
    </body></html>"#;
    assert_eq!(
        extract_ojs_pdf_url_from_html(
            anchor_html,
            "https://jurnal.fikom.umi.ac.id/index.php/ILKOM/article/view/1541"
        )
        .as_deref(),
        Some("https://jurnal.fikom.umi.ac.id/index.php/ILKOM/article/download/1541/888")
    );

    assert_eq!(
        extract_ojs_pdf_url_from_html(
            "<html><body><p>No PDF here</p></body></html>",
            "https://example.com"
        ),
        None
    );
}

#[test]
fn citation_graph_builds_inter_node_edges_and_clusters() {
    use sitasia_core::lookup::citation_graph::build_enriched_citation_graph;
    use std::collections::HashMap;

    let make_work = |id: &str, title: &str, author: &str, topic: &str, rel: &str| {
        let val = serde_json::json!({
            "id": format!("https://openalex.org/{id}"),
            "display_name": title,
            "publication_year": 2022,
            "cited_by_count": 100,
            "authorships": [{ "author": { "display_name": author } }],
            "primary_topic": { "display_name": topic }
        });
        parse_openalex_work_summary(&val, rel).expect("parse work")
    };

    let seed = make_work("W1", "Seed Paper", "Alice Smith", "Transformers", "seed");
    let r1 = make_work("W2", "Ref One", "Bob Jones", "Transformers", "reference");
    let c1 = make_work("W3", "Citing One", "Bob Jones", "Vision", "cited_by");
    let c2 = make_work("W4", "Citing Two", "Carol Lee", "Vision", "cited_by");

    let mut ref_map = HashMap::new();
    // Both W3 and W4 share references W90 and W91 -> co_cited edge!
    // W3 directly cites W2 -> inter-node cites edge!
    ref_map.insert("W3".to_string(), vec!["W2".to_string(), "W90".to_string(), "W91".to_string()]);
    ref_map.insert("W4".to_string(), vec!["W90".to_string(), "W91".to_string()]);

    let graph = build_enriched_citation_graph(seed, vec![r1], vec![c1, c2], vec![], None, &ref_map);
    assert_eq!(graph.nodes.len(), 4);
    assert_eq!(graph.clusters.len(), 2);
    assert!(graph.edges.iter().any(|e| e.source == "W3" && e.target == "W2" && e.kind == "cites"));
    assert!(graph.edges.iter().any(|e| e.kind == "co_cited"));
    assert!(graph.edges.iter().any(|e| e.kind == "shared_author"));
    assert!(graph.edges.iter().any(|e| e.kind == "shared_topic"));
    assert!(graph.nodes.iter().all(|n| n.degree >= 2));
}

#[test]
fn dedup_blocking_handles_2000_items_fast_and_groups_transitive_clusters() {
    use sitasia_core::dedup::group_duplicate_clusters;

    let wid = Uuid::now_v7();
    let mut items = Vec::with_capacity(2000);
    for i in 0..1997 {
        let draft = ItemDraft {
            item_type: ItemType::ArticleJournal,
            title: format!("Unique Quantum System Study Number {i} Alpha{i}"),
            authors: vec![Author::person(&format!("Author{i}"), Some("A".to_string()))],
            year: Some(2000 + (i % 25)),
            doi: Some(format!("10.9999/unique-{i}")),
            ..Default::default()
        };
        items.push(draft.into_item(wid, None));
    }
    // Transitive duplicate cluster A (DOI), B (DOI + title), C (same fuzzy title + author, no DOI)
    let a = ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: "Deep Learning Transformers for Clinical Triage".to_string(),
        authors: vec![Author::person("Smith", Some("Alice".to_string()))],
        year: Some(2024),
        doi: Some("10.1234/triage2024".to_string()),
        ..Default::default()
    }
    .into_item(wid, None);
    let b = ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: "Deep Learning Transformers for Clinical Triage".to_string(),
        authors: vec![Author::person("Smith", Some("Alice".to_string()))],
        year: Some(2024),
        doi: Some("10.1234/triage2024".to_string()),
        abstract_text: Some("Rich abstract retained as primary.".to_string()),
        ..Default::default()
    }
    .into_item(wid, None);
    let c = ItemDraft {
        item_type: ItemType::ArticleJournal,
        title: "Deep Learning Transformers for Clinical Triag".to_string(),
        authors: vec![Author::person("Smith", Some("Alice".to_string()))],
        year: Some(2024),
        ..Default::default()
    }
    .into_item(wid, None);
    let expected_primary = b.id;
    items.push(a);
    items.push(b);
    items.push(c);

    let start = std::time::Instant::now();
    let cands = find_duplicates(&items, &DedupConfig::default());
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "2000-item blocked dedup took too long: {elapsed:?}"
    );

    let clusters = group_duplicate_clusters(&items, &cands);
    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0].0, expected_primary, "richest item B must be primary");
    assert_eq!(clusters[0].1.len(), 2, "both A and C must merge into B");
}

#[test]
fn latex_citation_styles_and_tex_export() {
    use sitasia_core::parsers::{escape_latex, export_latex, export_references, ReferenceFormat};
    use sitasia_core::{format_citation_clusters, CitationClusterEntry};

    let items = vec![
        ItemDraft {
            item_type: ItemType::ArticleJournal,
            citation_key: Some("vaswani2017".to_string()),
            title: "Attention & Self_Attention: 100% Neural".to_string(),
            authors: vec![Author::person("Vaswani", Some("Ashish".to_string()))],
            year: Some(2017),
            venue: Some("NeurIPS".to_string()),
            doi: Some("10.48550/arXiv.1706.03762".to_string()),
            ..Default::default()
        },
        ItemDraft {
            item_type: ItemType::PaperConference,
            citation_key: Some("devlin2019".to_string()),
            title: "BERT: Pre-training for $NLP$ #1".to_string(),
            authors: vec![Author::person("Devlin", Some("Jacob".to_string()))],
            year: Some(2019),
            venue: Some("NAACL".to_string()),
            ..Default::default()
        },
    ];

    assert_eq!(escape_latex("A & B_1 % $ #"), "A \\& B\\_1 \\% \\$ \\#");

    let tex = export_references(ReferenceFormat::Latex, &items).expect("export latex");
    assert!(tex.contains("\\begin{thebibliography}{99}"));
    assert!(tex.contains("\\bibitem{vaswani2017}"));
    assert!(tex.contains("Attention \\& Self\\_Attention: 100\\% Neural"));
    assert!(tex.contains("\\$NLP\\$ \\#1"));
    assert!(tex.contains("\\end{thebibliography}"));

    let styles = list_builtin_styles();
    assert!(styles.iter().any(|(id, _)| *id == "latex-bibtex"));
    assert!(styles.iter().any(|(id, _)| *id == "latex-bibitem"));

    let bib_res = format_citation_clusters(
        &items,
        &[vec![
            CitationClusterEntry {
                index: 0,
                ..Default::default()
            },
            CitationClusterEntry {
                index: 1,
                ..Default::default()
            },
        ]],
        &StyleSource::BuiltIn("latex-bibtex".to_string()),
        CitationFormat::Plain,
        None,
    )
    .expect("latex-bibtex");
    assert_eq!(bib_res.in_text, vec!["\\cite{vaswani2017,devlin2019}"]);
    assert_eq!(bib_res.bibliography.len(), 2);
    assert!(bib_res.bibliography[0].contains("@article{vaswani2017"));

    let item_res = format_citation_clusters(
        &items,
        &[vec![CitationClusterEntry {
            index: 0,
            locator: Some("4".to_string()),
            ..Default::default()
        }]],
        &StyleSource::BuiltIn("latex-bibitem".to_string()),
        CitationFormat::Plain,
        None,
    )
    .expect("latex-bibitem");
    assert_eq!(item_res.in_text, vec!["\\cite[p.~4]{vaswani2017}"]);
    assert!(item_res.bibliography[0].contains("\\bibitem{vaswani2017}"));
    assert!(!export_latex(&[]).is_empty());
}

#[test]
fn workspace_serializes_type_field_and_accepts_legacy_alias() {
    use sitasia_core::models::{Workspace, WorkspaceType};

    let ws = Workspace {
        id: Uuid::now_v7(),
        name: "AI Lab".to_string(),
        slug: "ai-lab".to_string(),
        workspace_type: WorkspaceType::Group,
        owner_id: Uuid::now_v7(),
        created_at: chrono::Utc::now(),
    };
    let val = serde_json::to_value(&ws).expect("serialize workspace");
    assert_eq!(val["type"], "group");
    assert!(val.get("workspace_type").is_none());

    let parsed_new: Workspace = serde_json::from_value(val.clone()).expect("parse type field");
    assert_eq!(parsed_new.workspace_type, WorkspaceType::Group);

    let mut legacy = val;
    if let Some(obj) = legacy.as_object_mut() {
        obj.remove("type");
        obj.insert("workspace_type".to_string(), serde_json::json!("personal"));
    }
    let parsed_legacy: Workspace =
        serde_json::from_value(legacy).expect("parse legacy workspace_type alias");
    assert_eq!(parsed_legacy.workspace_type, WorkspaceType::Personal);
}
