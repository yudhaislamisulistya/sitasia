/**
 * Sitasia Cite — Google Docs Add-on (Google Apps Script).
 * Connects directly to your self-hosted Sitasia Server (/api/v1) using an API key (sit_*).
 */

var PROP_SERVER_URL = 'SITASIA_SERVER_URL';
var PROP_API_KEY = 'SITASIA_API_KEY';
var PROP_WORKSPACE_ID = 'SITASIA_WORKSPACE_ID';
var PROP_STYLE = 'SITASIA_STYLE';
var PROP_CITED_IDS = 'SITASIA_CITED_IDS';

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
    .setWidth(320);
  DocumentApp.getUi().showSidebar(html);
}

function getConfig() {
  var props = PropertiesService.getUserProperties();
  return {
    serverUrl: props.getProperty(PROP_SERVER_URL) || '',
    apiKey: props.getProperty(PROP_API_KEY) || '',
    workspaceId: props.getProperty(PROP_WORKSPACE_ID) || '',
    style: props.getProperty(PROP_STYLE) || 'apa'
  };
}

function saveConfig(serverUrl, apiKey, workspaceId, style) {
  var cleanUrl = String(serverUrl || '').trim().replace(/\/+$/, '');
  if (!/^https?:\/\//i.test(cleanUrl)) {
    throw new Error('Server URL must start with https:// or http://');
  }
  var props = PropertiesService.getUserProperties();
  props.setProperty(PROP_SERVER_URL, cleanUrl);
  props.setProperty(PROP_API_KEY, String(apiKey || '').trim());
  props.setProperty(PROP_WORKSPACE_ID, String(workspaceId || '').trim());
  props.setProperty(PROP_STYLE, String(style || 'apa').trim());
  return getConfig();
}

function sitasiaFetch_(path, method, body) {
  var cfg = getConfig();
  if (!cfg.serverUrl) {
    throw new Error('Configure your Sitasia Server URL in Settings first.');
  }
  if (!cfg.apiKey) {
    throw new Error('Configure your Sitasia API key (sit_*) in Settings first.');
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

function listStyles(workspaceId) {
  var q = workspaceId ? '?workspace_id=' + encodeURIComponent(workspaceId) : '';
  return sitasiaFetch_('/citations/styles' + q, 'get');
}

function searchLibrary(query, workspaceId) {
  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  if (!wid) {
    var workspaces = listWorkspaces();
    if (!workspaces.length) return [];
    wid = workspaces[0].id;
  }
  var q = encodeURIComponent(String(query || '').trim());
  if (!q) {
    var items = sitasiaFetch_('/workspaces/' + encodeURIComponent(wid) + '/items?is_trashed=false&limit=25', 'get');
    return items.map(function (item) { return { item: item }; });
  }
  var res = sitasiaFetch_('/workspaces/' + encodeURIComponent(wid) + '/search?q=' + q + '&limit=25', 'get');
  return Array.isArray(res.hits) ? res.hits : [];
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
  return [];
}

function insertCitationAtCursor(itemId, style, workspaceId) {
  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  var activeStyle = style || cfg.style || 'apa';
  var res = sitasiaFetch_('/citations/format', 'post', {
    workspace_id: wid || undefined,
    item_ids: [itemId],
    style: activeStyle,
    mode: 'in-text',
    format: 'plain'
  });
  var inText = (res.in_text && res.in_text[0]) || (res.bibliography && res.bibliography[0]) || '';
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

  var cited = getCitedIds();
  if (cited.indexOf(itemId) === -1) {
    cited.push(itemId);
    PropertiesService.getDocumentProperties().setProperty(PROP_CITED_IDS, JSON.stringify(cited));
  }
  return { inserted: inText, citedIds: cited };
}

function insertBibliography(style, workspaceId) {
  var cited = getCitedIds();
  if (!cited.length) {
    throw new Error('No Sitasia citations have been inserted in this document yet.');
  }
  var cfg = getConfig();
  var wid = workspaceId || cfg.workspaceId;
  var activeStyle = style || cfg.style || 'apa';
  var res = sitasiaFetch_('/citations/format', 'post', {
    workspace_id: wid || undefined,
    item_ids: cited,
    style: activeStyle,
    mode: 'bibliography',
    format: 'plain'
  });
  var entries = Array.isArray(res.bibliography) ? res.bibliography : [];
  if (!entries.length) {
    throw new Error('No bibliography entries returned.');
  }

  var body = DocumentApp.getActiveDocument().getBody();
  body.appendParagraph('References').setHeading(DocumentApp.ParagraphHeading.HEADING2);
  entries.forEach(function (entry) {
    body.appendParagraph(String(entry));
  });
  return entries.length;
}

function insertBibliographyFromMenu() {
  var count = insertBibliography();
  DocumentApp.getUi().alert('Inserted bibliography (' + count + ' references).');
}
