# Landing page

The page at <https://yis.web.id/sitasia> (English) and <https://yis.web.id/sitasia/id> (Indonesian).

```bash
node src/build.mjs            # writes dist/, no dependencies
docker compose up -d --build  # builds and replaces the live container
```

- The text of both languages is in `src/build.mjs`. For a new release, change `VERSION` there.
- `src/citations.json` holds real output from Sitasia's citation engine for the FAIR paper (Wilkinson et al., 2016).
- That paper runs through the whole page and carries an orange ribbon: behind the sheet on the first screen, in both stories, in the library row, in the reader and behind the first download card. `carry()` in `src/story.js` moves it from the first screen into the story.
- `static/theme-<lang>-<theme>-<light|dark>.webp` are real screens of the app's six themes. The page loads one and fetches the others when a visitor picks them. Names and accents are the `themes` list in `src/build.mjs`.
- `static/demo-<lang>.mp4`, `.webm` and `.webp` (cover) are the demo video, recorded from v0.5.2 with demo data and with loading times cut. `src/demo.json` holds the start of each chapter in seconds and `LENGTH` in `src/build.mjs` the length shown on the link. The video loads only when a visitor opens it.
- `src/story.js` is the scroll story (papers, citation network, library window). Its citation links come from OpenAlex. `src/page.js` starts it, and only when the visitor has not asked for reduced motion; without it the section is a normal one.
- `src/job.js` is the second scroll story (one paper from its DOI to the reference list, then the platforms). It works the same way. `PACE` in both files sets how much story one screen of scroll plays.
- `src/demos.js` runs the parts to try: reader, citation network, screening, style finder, themes, demo video and the move from another app. It also moves the words of a citation when the style changes, and plays the system icons. Without it the page shows screenshots and fixed examples.
- `src/styles.json` is real output of all 87 built-in styles for one paper, `src/local.json` of three styles for an article from an Indonesian journal. Format them again when the citation engine changes. The second IEEE style got a longer name here, because the app lists two styles called IEEE.
- `src/graph.json` is the network around the FAIR paper as the app returned it on 2 January 2027 (data from OpenAlex), with fixed positions.
- `static/reader-*`, `graph-*` and `review-*` are the real screens behind "See the real screen".
- The writing section (`#write`) is the main feature. `static/word-<lang>.*` shows the real Word add-in panel of v0.5.2 beside a sample document, because Word itself does not run on Linux; the caption says so. Replace it with a recording from Word when there is one. `word-<lang>-tall.*` is the version for phones. `writer-<lang>.*` is LibreOffice 24.2 with the real extension. `src/films.json` holds the length and the start of each step, `src/film.js` plays them.
- `static/panel-*` and `setup-plugins` are the real panel and settings, connected to Sitasia Desktop v0.5.2.
- `src/articles.mjs` holds the guides: `/cite-in-word`, `/mendeley-alternative` and, in Indonesian, `/id/sitasi-di-word`, `/id/alternatif-mendeley` and `/id/cara-sitasi-dkk`. The Mendeley table comes from the same `compare` list as the landing page. The citation examples were written by the citation engine.
- The build also writes `/sitasia/sitemap.xml` and the structured data (app, videos, questions, articles) from the same texts as the page.
- Clicks on downloads are counted without a cookie or an address: the page sends the name of the file, nginx writes the day and that name to the `clicks` volume. `./clicks.sh 2027-01` shows the numbers. A new file needs its name in `nginx.conf` too.
- The Indonesian section says which screens are still in English. Change that once they are translated.
- Questions (`faq`), news (`fresh`) and the first-launch steps (`launch`) are lists in `src/build.mjs`. The answers were checked against the code of v0.5.2, so read them again for each release: sync, Google Fonts and unsigned installers are mentioned there. The maker's words come from `yis.web.id/proyek/sitasia`.
- The comparison with Zotero, Mendeley and EndNote is the `compare` list in `src/build.mjs`. Check it against the linked pages from time to time and change the date under the table. The sync row mentions a v0.5.2 problem: remove that once it is fixed.
- `src/icons.svg`: Apple and Linux logos from Simple Icons (CC0), server from Lucide (ISC).
- Colours are the app's own tokens from `apps/web/src/app.css`.
- After changing the first screen, take new `static/share-*.jpg` pictures (1200 x 630).
- The container joins the network of the `yis.web.id` tunnel and has no port of its own. The route is the `^/sitasia(/|$)` rule in that site's `yis-tunnel.yml`.
