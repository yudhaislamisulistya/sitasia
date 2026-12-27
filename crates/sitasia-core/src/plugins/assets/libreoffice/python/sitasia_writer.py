"""Sitasia citation plugin for LibreOffice Writer.

Communicates with the Sitasia Desktop Local Bridge (http://127.0.0.1:23119)
using only the Python 3 standard library.
"""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Dict, List, Optional

DEFAULT_BRIDGE_URL = "http://127.0.0.1:23119"
DEFAULT_STYLE = "apa"
PROP_CITED_IDS = "SitasiaCitedIds"
PROP_STYLE = "SitasiaStyle"


def _http_json(
    base_url: str,
    path: str,
    method: str = "GET",
    payload: Optional[Dict[str, Any]] = None,
    timeout: float = 10.0,
) -> Any:
    url = base_url.rstrip("/") + path
    headers = {"Accept": "application/json"}
    data = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw else {}


def bridge_ping(base_url: str = DEFAULT_BRIDGE_URL) -> Dict[str, Any]:
    return _http_json(base_url, "/ping")


def bridge_list_styles(base_url: str = DEFAULT_BRIDGE_URL) -> List[Dict[str, Any]]:
    data = _http_json(base_url, "/cite/styles")
    return data if isinstance(data, list) else []


def bridge_search(
    query: str,
    limit: int = 25,
    base_url: str = DEFAULT_BRIDGE_URL,
) -> List[Dict[str, Any]]:
    params = urllib.parse.urlencode({"q": query.strip(), "limit": str(limit)})
    data = _http_json(base_url, f"/cite/search?{params}")
    if isinstance(data, dict) and isinstance(data.get("hits"), list):
        return [hit.get("item", hit) for hit in data["hits"]]
    if isinstance(data, list):
        return data
    return []


def bridge_format(
    item_ids: List[str],
    style: str = DEFAULT_STYLE,
    mode: str = "in-text",
    base_url: str = DEFAULT_BRIDGE_URL,
) -> Dict[str, Any]:
    return _http_json(
        base_url,
        "/cite/format",
        method="POST",
        payload={
            "item_ids": item_ids,
            "style": style,
            "mode": mode,
            "format": "plain",
        },
    )


def format_reference_label(item: Dict[str, Any]) -> str:
    """Format a compact single-line label for display in the UNO picker dialog."""
    authors = item.get("authors") or []
    if not authors:
        author_text = "Unknown"
    else:
        first = authors[0]
        last = first.get("family") or first.get("literal") or first.get("given") or "Unknown"
        if len(authors) == 1:
            author_text = last
        elif len(authors) == 2:
            second = authors[1]
            last2 = second.get("family") or second.get("literal") or second.get("given") or "Unknown"
            author_text = f"{last} & {last2}"
        else:
            author_text = f"{last} et al."

    year = item.get("year")
    year_text = f" ({year})" if year else ""
    title = (item.get("title") or "Untitled").strip()
    return f"{author_text}{year_text} — {title}"


try:
    import uno  # type: ignore[import-not-found]
    import unohelper  # type: ignore[import-not-found]
    from com.sun.star.beans import PropertyAttribute  # type: ignore[import-not-found]
    from com.sun.star.task import XJobExecutor  # type: ignore[import-not-found]

    class SitasiaWriterJob(unohelper.Base, XJobExecutor):
        """UNO job handler invoked from the Writer Sitasia menu."""

        def __init__(self, ctx: Any) -> None:
            self.ctx = ctx

        def _desktop(self) -> Any:
            smgr = self.ctx.ServiceManager
            return smgr.createInstanceWithContext("com.sun.star.frame.Desktop", self.ctx)

        def _active_doc(self) -> Any:
            return self._desktop().getCurrentComponent()

        def _message(self, title: str, text: str) -> None:
            smgr = self.ctx.ServiceManager
            toolkit = smgr.createInstanceWithContext("com.sun.star.awt.Toolkit", self.ctx)
            parent = self._active_doc().CurrentController.Frame.ContainerWindow
            box = toolkit.createMessageBox(parent, 1, 1, title, text)
            box.execute()

        def _get_doc_prop(self, doc: Any, name: str, default: str) -> str:
            udp = doc.DocumentProperties.UserDefinedProperties
            if udp.getPropertySetInfo().hasPropertyByName(name):
                val = udp.getPropertyValue(name)
                return str(val) if val is not None else default
            return default

        def _set_doc_prop(self, doc: Any, name: str, value: str) -> None:
            udp = doc.DocumentProperties.UserDefinedProperties
            if udp.getPropertySetInfo().hasPropertyByName(name):
                udp.setPropertyValue(name, value)
            else:
                udp.addProperty(name, PropertyAttribute.MAYBEVOID, value)

        def _load_cited_ids(self, doc: Any) -> List[str]:
            raw = self._get_doc_prop(doc, PROP_CITED_IDS, "[]")
            try:
                parsed = json.loads(raw)
                return [str(x) for x in parsed] if isinstance(parsed, list) else []
            except json.JSONDecodeError:
                return []

        def _save_cited_ids(self, doc: Any, ids: List[str]) -> None:
            self._set_doc_prop(doc, PROP_CITED_IDS, json.dumps(ids))

        def _create_dialog(self, title: str, width: int, height: int) -> Any:
            smgr = self.ctx.ServiceManager
            model = smgr.createInstanceWithContext(
                "com.sun.star.awt.UnoControlDialogModel", self.ctx
            )
            model.Title = title
            model.Width = width
            model.Height = height
            dialog = smgr.createInstanceWithContext(
                "com.sun.star.awt.UnoControlDialog", self.ctx
            )
            dialog.setModel(model)
            return dialog

        def _add_control(
            self,
            dialog_model: Any,
            service: str,
            name: str,
            x: int,
            y: int,
            w: int,
            h: int,
            **props: Any,
        ) -> Any:
            ctrl = dialog_model.createInstance(service)
            ctrl.PositionX = x
            ctrl.PositionY = y
            ctrl.Width = w
            ctrl.Height = h
            for k, v in props.items():
                setattr(ctrl, k, v)
            dialog_model.insertByName(name, ctrl)
            return ctrl

        def _prompt_pick_list(self, title: str, prompt: str, labels: List[str]) -> Optional[int]:
            dialog = self._create_dialog(title, 280, 180)
            model = dialog.getModel()
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlFixedTextModel",
                "lbl",
                10,
                8,
                260,
                14,
                Label=prompt,
            )
            lst = self._add_control(
                model,
                "com.sun.star.awt.UnoControlListBoxModel",
                "lst",
                10,
                24,
                260,
                118,
                Dropdown=False,
                StringItemList=tuple(labels),
            )
            if labels:
                lst.SelectedItems = (0,)
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlButtonModel",
                "ok",
                156,
                150,
                54,
                18,
                Label="OK",
                PushButtonType=1,
            )
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlButtonModel",
                "cancel",
                216,
                150,
                54,
                18,
                Label="Cancel",
                PushButtonType=2,
            )
            dialog.setVisible(True)
            result = dialog.execute()
            selected = lst.SelectedItems
            dialog.dispose()
            if result == 1 and selected:
                return int(selected[0])
            return None

        def _prompt_text(self, title: str, prompt: str, default: str = "") -> Optional[str]:
            dialog = self._create_dialog(title, 240, 86)
            model = dialog.getModel()
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlFixedTextModel",
                "lbl",
                10,
                10,
                220,
                14,
                Label=prompt,
            )
            txt = self._add_control(
                model,
                "com.sun.star.awt.UnoControlEditModel",
                "txt",
                10,
                28,
                220,
                16,
                Text=default,
            )
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlButtonModel",
                "ok",
                116,
                54,
                54,
                18,
                Label="Search",
                PushButtonType=1,
            )
            self._add_control(
                model,
                "com.sun.star.awt.UnoControlButtonModel",
                "cancel",
                176,
                54,
                54,
                18,
                Label="Cancel",
                PushButtonType=2,
            )
            dialog.setVisible(True)
            result = dialog.execute()
            value = txt.Text
            dialog.dispose()
            return value if result == 1 else None

        def _insert_citation(self, doc: Any) -> None:
            query = self._prompt_text("Sitasia — Insert Citation", "Search title, author, or DOI:")
            if query is None:
                return
            items = bridge_search(query)
            if not items:
                self._message("Sitasia", "No matching references found in Sitasia Desktop.")
                return
            labels = [format_reference_label(item) for item in items]
            idx = self._prompt_pick_list("Sitasia — Select Reference", "Choose a reference to cite:", labels)
            if idx is None:
                return

            chosen = items[idx]
            item_id = str(chosen["id"])
            style = self._get_doc_prop(doc, PROP_STYLE, DEFAULT_STYLE)
            formatted = bridge_format([item_id], style=style, mode="in-text")
            in_text = (formatted.get("in_text") or [""])[0]
            if not in_text:
                self._message("Sitasia", "Bridge returned an empty citation.")
                return

            view_cursor = doc.CurrentController.getViewCursor()
            doc.Text.insertString(view_cursor, in_text, False)

            cited = self._load_cited_ids(doc)
            if item_id not in cited:
                cited.append(item_id)
                self._save_cited_ids(doc, cited)

        def _insert_bibliography(self, doc: Any) -> None:
            cited = self._load_cited_ids(doc)
            if not cited:
                self._message("Sitasia", "No Sitasia citations have been inserted in this document yet.")
                return
            style = self._get_doc_prop(doc, PROP_STYLE, DEFAULT_STYLE)
            formatted = bridge_format(cited, style=style, mode="bibliography")
            entries = formatted.get("bibliography") or []
            if not entries:
                self._message("Sitasia", "No bibliography entries returned.")
                return

            end_cursor = doc.Text.getEnd()
            block = "\nReferences\n\n" + "\n\n".join(str(e) for e in entries) + "\n"
            doc.Text.insertString(end_cursor, block, False)

        def _set_style(self, doc: Any) -> None:
            styles = bridge_list_styles()
            if not styles:
                self._message("Sitasia", "Could not fetch citation styles from Sitasia Desktop.")
                return
            labels = [f"{s.get('name', s.get('id'))} ({s.get('id')})" for s in styles]
            idx = self._prompt_pick_list("Sitasia — Citation Style", "Select CSL style for this document:", labels)
            if idx is None:
                return
            style_id = str(styles[idx]["id"])
            self._set_doc_prop(doc, PROP_STYLE, style_id)
            self._message("Sitasia", f"Citation style set to {styles[idx].get('name', style_id)}.")

        def trigger(self, args: str) -> None:
            doc = self._active_doc()
            if doc is None:
                return
            try:
                if args == "insert_citation":
                    self._insert_citation(doc)
                elif args == "insert_bibliography":
                    self._insert_bibliography(doc)
                elif args == "set_style":
                    self._set_style(doc)
            except (urllib.error.URLError, TimeoutError) as exc:
                self._message(
                    "Sitasia Bridge Error",
                    f"Unable to reach Sitasia Desktop at {DEFAULT_BRIDGE_URL}.\n\nDetails: {exc}",
                )
            except Exception as exc:  # noqa: BLE001
                self._message("Sitasia Error", str(exc))

    g_ImplementationHelper = unohelper.ImplementationHelper()
    g_ImplementationHelper.addImplementation(
        SitasiaWriterJob,
        "org.sitasia.writer.Job",
        ("com.sun.star.task.Job",),
    )
except ImportError:
    # Allows pure helper functions to be imported and tested outside LibreOffice.
    pass
