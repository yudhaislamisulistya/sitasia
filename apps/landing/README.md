# Landing page

The page at <https://yis.web.id/sitasia> (English) and <https://yis.web.id/sitasia/id> (Indonesian).

```bash
node src/build.mjs            # writes dist/, no dependencies
docker compose up -d --build  # builds and replaces the live container
```

- The text of both languages is in `src/build.mjs`. For a new release, change `VERSION` there.
- `src/citations.json` holds real output from Sitasia's citation engine for one paper.
- `src/story.js` is the scroll story (papers, citation network, library window). Its citation links come from OpenAlex. `src/page.js` starts it, and only when the visitor has not asked for reduced motion; without it the section is a normal one.
- `src/job.js` is the second scroll story (one paper from its DOI to the reference list, then the platforms). It works the same way.
- The comparison with Zotero, Mendeley and EndNote is the `compare` list in `src/build.mjs`. Check it against the linked pages from time to time and change the date under the table. The sync row mentions a v0.5.2 problem: remove that once it is fixed.
- `src/icons.svg`: Apple and Linux logos from Simple Icons (CC0), server from Lucide (ISC).
- Colours are the app's own tokens from `apps/web/src/app.css`.
- After changing the first screen, take new `static/share-*.jpg` pictures (1200 x 630).
- The container joins the network of the `yis.web.id` tunnel and has no port of its own. The route is the `^/sitasia(/|$)` rule in that site's `yis-tunnel.yml`.
