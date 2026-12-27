/**
 * Sitasia Cite — Google Docs Add-on (Google Apps Script).
 * Connects directly to your self-hosted Sitasia Server (/api/v1) using an API key (sit_*).
 */

var PROP_SERVER_URL = 'SITASIA_SERVER_URL';
var PROP_API_KEY = 'SITASIA_API_KEY';
var PROP_WORKSPACE_ID = 'SITASIA_WORKSPACE_ID';
var PROP_STYLE = 'SITASIA_STYLE';
var PROP_LOCALE = 'SITASIA_LOCALE';
var PROP_BIB_HEADING = 'SITASIA_BIB_HEADING';
var PROP_CITED_IDS = 'SITASIA_CITED_IDS';
var PROP_CLUSTERS = 'SITASIA_CITATION_CLUSTERS';

function onOpen() {
  DocumentApp.getUi()
    .createMenu('Sitasia')
    .addItem('Open Sitasia Cite', 'showSitasiaSidebar')
    .addItem('Insert Bibliography', 'insertBibliographyFromMenu')
    .addToUi();
}

function showSitasiaSidebar() {
  var html = HtmlService.createHtmlOutputFromFile('Sidebar')
    .setTitle('Sitasia Cite')
    .setWidth(330);
  DocumentApp.getUi().showSidebar(html);
}

function getConfig() {
  var props = PropertiesService.getUserProperties();
  return {
    serverUrl: props.getProperty(PROP_SERVER_URL) || '',
    apiKey: props.getProperty(PROP_API_KEY) || '',
    workspaceId: props.getProperty(PROP_WORKSPACE_ID) || '',
    style: props.getProperty(PROP_STYLE) || 'apa',
    locale: props.getProperty(PROP_LOCALE) || '',
    bibHeading: props.getProperty(PROP_BIB_HEADING) || 'References'
  };
}

function saveConfig(serverUrl, apiKey, workspaceId, style, locale, bibHeading) {
  var cleanUrl = String(serverUrl || '').trim().replace(/\/+$/, '');
  if (!/^https?:\/\//i.test(cleanUrl)) {
    throw new Error('Server URL must start with https:// or http://');
  }
  var props = PropertiesService.getUserProperties();
  props.setProperty(PROP_SERVER_URL, cleanUrl);
  props.setProperty(PROP_API_KEY, String(apiKey || '').trim());
  props.setProperty(PROP_WORKSPACE_ID, String(workspaceId || '').trim());
  props.setProperty(PROP_STYLE, String(style || 'apa').trim());
  props.setProperty(PROP_LOCALE, String(locale || '').trim());
  props.setProperty(PROP_BIB_HEADING, String(bibHeading || 'References').trim() || 'References');
  return getConfig();
}

function saveCitationSettings(style, locale, bibHeading) {
  var props = PropertiesService.getUserProperties();
  props.setProperty(PROP_STYLE, String(style || 'apa').trim());
  props.setProperty(PROP_LOCALE, String(locale || '').trim());
  props.setProperty(PROP_BIB_HEADING, String(bibHeading || 'References').trim() || 'References');
  return getConfig();
}

function sitasiaFetch_(path, method, body) {
  var cfg = getConfig();
  if (!cfg.serverUrl) {
    throw new Error('Configure your Sitasia Server URL in Server Settings first.');
  }
  if (!cfg.apiKey) {
    throw new Error('Configure your Sitasia API key (sit_*) in Server Settings first.');
  }

  var options = {
    method: method || 'get',
    muteHttpExceptions: true,
    headers: {
      Accept: 'application/json',
      Authorization: 'Bearer ' + cfg.apiKey
    }
  };
  if (body !== undefined && body !== null) {
    options.contentType = 'application/json';
    options.payload = JSON.stringify(body);
  }

  var url = cfg.serverUrl + '/api/v1' + path;
  var resp = UrlFetchApp.fetch(url, options);
  var code = resp.getResponseCode();
  var text = resp.getContentText() || '';
  if (code < 200 || code >= 300) {
    throw new Error('Sitasia Server HTTP ' + code + ': ' + text.slice(0, 200));
  }
  return text ? JSON.parse(text) : {};
}

function listWorkspaces() {
  return sitasiaFetch_('/workspaces', 'get');
}

function listCollections(workspaceId) {
  if (!workspaceId) return [];
  return sitasiaFetch_('/workspaces/' + encodeURIComponent(workspaceId) + '/collections', 'get');
}

function listStyles(workspaceId) {
  var q = workspaceId ? '?workspace_id=' + encodeURIComponent(workspaceId) : '';
  return sitasiaFetch_('/citations/styles' + q, 'get');
}

function searchLibrary(query, workspaceId, collectionId) {
  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  if (!wid) {
    var workspaces = listWorkspaces();
    if (!workspaces.length) return [];
    wid = workspaces[0].id;
  }
  var q = encodeURIComponent(String(query || '').trim());
  var colParam = collectionId ? '&collection_id=' + encodeURIComponent(collectionId) : '';
  if (!q) {
    var items = sitasiaFetch_(
      '/workspaces/' + encodeURIComponent(wid) + '/items?is_trashed=false&limit=50' + colParam,
      'get'
    );
    return items.map(function (item) {
      return { item: item };
    });
  }
  var res = sitasiaFetch_(
    '/workspaces/' + encodeURIComponent(wid) + '/search?q=' + q + '&limit=50' + colParam,
    'get'
  );
  return Array.isArray(res.hits) ? res.hits : [];
}

function getClusters_() {
  var docProps = PropertiesService.getDocumentProperties();
  var raw = docProps.getProperty(PROP_CLUSTERS);
  if (raw) {
    try {
      var parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) return parsed;
    } catch (err) {
      // fall through to legacy IDs
    }
  }
  var legacy = getCitedIds();
  return legacy.map(function (id) {
    return [{ item_id: id }];
  });
}

function saveClusters_(clusters) {
  var docProps = PropertiesService.getDocumentProperties();
  docProps.setProperty(PROP_CLUSTERS, JSON.stringify(clusters));
  var unique = [];
  clusters.forEach(function (cluster) {
    (cluster || []).forEach(function (entry) {
      var id = typeof entry === 'string' ? entry : entry.item_id;
      if (id && unique.indexOf(id) === -1) unique.push(id);
    });
  });
  docProps.setProperty(PROP_CITED_IDS, JSON.stringify(unique));
  return unique;
}

function getCitedIds() {
  var raw = PropertiesService.getDocumentProperties().getProperty(PROP_CITED_IDS) || '[]';
  try {
    var arr = JSON.parse(raw);
    return Array.isArray(arr) ? arr : [];
  } catch (err) {
    return [];
  }
}

function clearCitedIds() {
  PropertiesService.getDocumentProperties().setProperty(PROP_CITED_IDS, '[]');
  PropertiesService.getDocumentProperties().setProperty(PROP_CLUSTERS, '[]');
  return [];
}

function insertCitationAtCursor(itemIdsOrId, style, workspaceId, locale) {
  var itemIds = Array.isArray(itemIdsOrId) ? itemIdsOrId : [itemIdsOrId];
  itemIds = itemIds.filter(function (id) { return Boolean(id); });
  if (!itemIds.length) {
    throw new Error('Select at least one paper to cite.');
  }

  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  var activeStyle = style || cfg.style || 'apa';
  var activeLocale = locale !== undefined ? locale : cfg.locale;

  var clusters = getClusters_();
  clusters.push(
    itemIds.map(function (id) {
      return { item_id: id };
    })
  );

  var res = sitasiaFetch_('/citations/format', 'post', {
    workspace_id: wid || undefined,
    clusters: clusters,
    style: activeStyle,
    locale: activeLocale || undefined,
    mode: 'in-text',
    format: 'plain'
  });
  var inTextList = Array.isArray(res.in_text) ? res.in_text : [];
  var inText = inTextList[inTextList.length - 1] || '';
  if (!inText) {
    throw new Error('Server returned an empty citation.');
  }

  var doc = DocumentApp.getActiveDocument();
  var cursor = doc.getCursor();
  if (cursor) {
    cursor.insertText(inText);
  } else {
    doc.getBody().appendParagraph(inText);
  }

  var cited = saveClusters_(clusters);
  return { inserted: inText, citedIds: cited, clusterCount: clusters.length };
}

function insertBibliography(style, workspaceId, locale, bibHeading) {
  var clusters = getClusters_();
  if (!clusters.length) {
    throw new Error('No Sitasia citations have been inserted in this document yet.');
  }
  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  var activeStyle = style || cfg.style || 'apa';
  var activeLocale = locale !== undefined ? locale : cfg.locale;
  var heading = String(bibHeading || cfg.bibHeading || 'References').trim() || 'References';

  var res = sitasiaFetch_('/citations/format', 'post', {
    workspace_id: wid || undefined,
    clusters: clusters,
    style: activeStyle,
    locale: activeLocale || undefined,
    mode: 'bibliography',
    format: 'plain'
  });
  var entries = Array.isArray(res.bibliography) ? res.bibliography : [];
  if (!entries.length) {
    throw new Error('No bibliography entries returned.');
  }

  var body = DocumentApp.getActiveDocument().getBody();
  body.appendParagraph(heading).setHeading(DocumentApp.ParagraphHeading.HEADING2);
  entries.forEach(function (entry) {
    body.appendParagraph(String(entry));
  });
  return entries.length;
}

function insertBibliographyFromMenu() {
  var count = insertBibliography();
  DocumentApp.getUi().alert('Inserted bibliography (' + count + ' references).');
}
