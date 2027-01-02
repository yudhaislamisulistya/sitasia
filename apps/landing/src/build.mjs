// Builds the landing page in English and Indonesian. No dependencies: node src/build.mjs
import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'

const SITE = 'https://yis.web.id'
const BASE = '/sitasia'
const VERSION = '0.5.2'
const REPO = 'https://github.com/yudhaislamisulistya/sitasia'
const FILES = `${REPO}/releases/download/v${VERSION}`

const root = new URL('..', import.meta.url)
const out = new URL(`dist${BASE}/`, root)
rmSync(new URL('dist/', root), { recursive: true, force: true })
mkdirSync(new URL('assets/', out), { recursive: true })

// File names carry a hash of the content, so browsers can keep them for a year.
const names = {}
const asset = (name) => {
  if (!names[name]) throw new Error(`Missing asset: ${name}`)
  return `${BASE}/assets/${names[name]}`
}
const publish = (name, body) => {
  const hash = createHash('sha256').update(body).digest('hex').slice(0, 10)
  names[name] = name.replace(/(\.\w+)$/, `.${hash}$1`)
  writeFileSync(new URL(`assets/${names[name]}`, out), body)
}
for (const name of readdirSync(new URL('static/', root))) publish(name, readFileSync(new URL(`static/${name}`, root)))
publish('style.css', readFileSync(new URL('src/style.css', root), 'utf8').replace(/url\(([\w.-]+)\)/g, (_, n) => `url(${asset(n)})`))
publish('story.js', readFileSync(new URL('src/story.js', root)))
publish('job.js', readFileSync(new URL('src/job.js', root), 'utf8').replace('./story.js', () => asset('story.js')))
publish('page.js', readFileSync(new URL('src/page.js', root), 'utf8').replace('./story.js', () => asset('story.js')).replace('./job.js', () => asset('job.js')))

const sprite = readFileSync(new URL('src/icons.svg', root), 'utf8')
const icon = (name) => `<svg class="icon" aria-hidden="true"><use href="#i-${name}"/></svg>`

// Written by Sitasia itself (POST /citations/format) for one paper.
const citations = JSON.parse(readFileSync(new URL('src/citations.json', root), 'utf8'))

function page(lang) {
  const t = (en, id) => (lang === 'id' ? id : en)
  const url = SITE + BASE + t('', '/id')
  const guide = `${REPO}/blob/main/${t('README.md', 'README.id.md')}`
  const title = t('Sitasia: reference and citation manager', 'Sitasia: pengelola referensi dan sitasi')
  const about = t(
    'Free, open-source reference manager that works offline. Keep papers and PDFs on your own computer and cite in Word, LibreOffice and Google Docs.',
    'Pengelola referensi gratis dan sumber terbuka yang bekerja tanpa internet. Simpan paper dan PDF di komputer sendiri, lalu sitasi di Word, LibreOffice, dan Google Docs.'
  )
  const shot = (name, alt, w, h) => `<figure class="shot" data-r><img src="${asset(name)}" alt="${alt}" width="${w}" height="${h}" loading="lazy" decoding="async"></figure>`
  // One span per word, so the headline can arrive word by word.
  const words = (text) => text.split(' ').map((w, i) => `<span style="--i:${i}">${w}</span>`).join(' ')

  const systems = [
    ['windows', 'Windows', t('Windows 10 and 11, 64-bit', 'Windows 10 dan 11, 64-bit'), [[t('Installer (.exe)', 'Installer (.exe)'), `Sitasia_${VERSION}_x64-setup.exe`], ['.msi', `Sitasia_${VERSION}_x64_en-US.msi`]], 'windows-10--11-x64'],
    ['mac', 'macOS', t('macOS 11 or newer', 'macOS 11 atau lebih baru'), [['Apple Silicon (.dmg)', `Sitasia_${VERSION}_aarch64.dmg`], ['Intel (.dmg)', `Sitasia_${VERSION}_x64.dmg`]], 'macos-apple-silicon--intel'],
    ['linux', 'Linux', t('64-bit Intel or AMD', 'Intel atau AMD 64-bit'), [['Debian, Ubuntu (.deb)', `Sitasia_${VERSION}_amd64.deb`], ['AppImage', `Sitasia_${VERSION}_amd64.AppImage`]], 'linux-x86_64'],
  ]
  const dockerGuide = `${guide}#${t('self-hosted-server-docker-compose', 'server-self-hosted-docker-compose')}`
  // The platforms that slide past at the end of the second story.
  const platforms = [
    ['windows', 'Windows', t('An installer for Windows 10 and 11. Word finds your library through the Sitasia add-in.', 'Installer untuk Windows 10 dan 11. Word membaca pustaka Anda lewat add-in Sitasia.'), '#download', t('Download', 'Unduh')],
    ['mac', 'macOS', t('One build for Apple Silicon, one for Intel. Drag it to Applications and it is installed.', 'Satu versi untuk Apple Silicon, satu untuk Intel. Seret ke Applications dan selesai.'), '#download', t('Download', 'Unduh')],
    ['linux', 'Linux', t('A .deb for Debian and Ubuntu, and an AppImage for the other distributions.', 'Paket .deb untuk Debian dan Ubuntu, serta AppImage untuk distribusi lainnya.'), '#download', t('Download', 'Unduh')],
    ['server', 'Server', t('A web app for a lab or campus, started with Docker Compose. Everyone gets an account.', 'Aplikasi web untuk lab atau kampus, dijalankan dengan Docker Compose. Setiap orang punya akun.'), dockerGuide, t('Set up with Docker', 'Pasang dengan Docker')],
  ]
  // The apps people know already. Checked on 2 January 2027 against the pages linked under the table.
  const os = (...list) => list.map(([id, name]) => `<span class="os">${icon(id)}${name}</span>`).join('')
  const win = ['windows', 'Windows'], mac = ['mac', 'macOS'], lin = ['linux', 'Linux']
  const rivals = ['Zotero', 'Mendeley', 'EndNote']
  const compare = [
    [t('Price', 'Harga'), t('Free', 'Gratis'), t('Free. 300 MB of cloud storage, then from US$20 a year', 'Gratis. Penyimpanan cloud 300 MB, lalu mulai US$20 per tahun'), t('Free, with 2 GB of cloud storage', 'Gratis, dengan penyimpanan cloud 2 GB'), t('US$275, paid once', 'Sekitar Rp5,6 juta, sekali bayar')],
    [t('Source code', 'Kode sumber'), t('Open, MIT licence', 'Terbuka, lisensi MIT'), t('Open', 'Terbuka'), t('Closed', 'Tertutup'), t('Closed', 'Tertutup')],
    [t('Desktop app', 'Aplikasi desktop'), os(win, mac, lin), os(win, mac, lin), os(win, mac, lin), os(win, mac)],
    [t('Phone app', 'Aplikasi HP'), t('Not yet', 'Belum ada'), t('iOS and Android', 'iOS dan Android'), t('None since 2021', 'Tidak ada sejak 2021'), 'iOS'],
    [t('Where the library lives', 'Tempat pustaka disimpan'), t('On your computer', 'Di komputer Anda'), t('On your computer', 'Di komputer Anda'), t('In the cloud, with offline copies', 'Di cloud, dengan salinan offline'), t('On your computer', 'Di komputer Anda')],
    [t('Sync between devices', 'Sinkronisasi perangkat'), t('Through your own server. Can still fail in v0.5.2', 'Lewat server sendiri. Di v0.5.2 masih bisa gagal'), t('Through zotero.org', 'Lewat zotero.org'), t('Automatic, through the cloud', 'Otomatis lewat cloud'), t('Through EndNote Web', 'Lewat EndNote Web')],
    [t('Your own server', 'Server milik sendiri'), t('Yes, with accounts and group libraries', 'Ya, dengan akun dan pustaka grup'), t('For PDF files only, over WebDAV', 'Hanya untuk berkas PDF, lewat WebDAV'), t('No', 'Tidak'), t('Shared network folder, read-only', 'Folder jaringan bersama, hanya baca')],
    [t('Cite in', 'Sitasi di'), t('Word, LibreOffice, and Google Docs with a server', 'Word, LibreOffice, dan Google Docs dengan server'), 'Word, LibreOffice, Google Docs', 'Word', t('Word, Google Docs, and LibreOffice on Windows', 'Word, Google Docs, dan LibreOffice di Windows')],
    [t('Systematic review', 'Tinjauan sistematis'), t('Screening table and PRISMA diagram built in', 'Tabel seleksi dan diagram PRISMA bawaan'), t('By hand, with collections', 'Manual, dengan koleksi'), t('By hand, with collections', 'Manual, dengan koleksi'), t('By hand, with groups', 'Manual, dengan grup')],
  ]
  const sources = [
    ['Zotero', [['https://www.zotero.org/storage', t('storage', 'penyimpanan')], ['https://www.zotero.org/support/system_requirements', t('systems', 'sistem')], ['https://www.zotero.org/support/mobile', t('phones', 'HP')], ['https://www.zotero.org/support/sync', t('sync', 'sinkronisasi')]]],
    ['Mendeley', [['https://www.elsevier.support/mendeley/answer/what-do-i-get-with-a-free-mendeley-account', t('free account', 'akun gratis')], ['https://www.elsevier.support/mendeley/answer/what-browsers-and-operating-systems-are-supported-for-mendeley-products', t('systems', 'sistem')], ['https://www.elsevier.support/mendeley/answer/does-mendeley-cite-work-with-google-docs', 'Mendeley Cite']]],
    ['EndNote', [['https://endnote.com/buy/', t('price', 'harga')], ['https://endnote.com/product-details/compatibility/', t('systems', 'sistem')], ['https://docs.endnote.com/docs/endnote/2025/v1/windows/en/content/24installingendnote/program_requirements_win.htm', t('word processors', 'pengolah kata')]]],
    [t('Reviews', 'Tinjauan'), [['https://library-guides.ucl.ac.uk/reference-management-software/systematic-reviews', 'UCL Library']]],
  ]
  const features = [
    ['reader.webp', 1400, 887, t('PDF reader with highlights in three colors and a list of marks', 'Pembaca PDF dengan sorotan tiga warna dan daftar penanda'),
      t('Read and mark up', 'Baca dan tandai'),
      t('Open PDFs in tabs, highlight in five colors and pin notes. The notebook beside the page takes Markdown and equations, and links back to the page you were reading.',
        'Buka PDF dalam tab, sorot dengan lima warna, dan tempel catatan. Buku catatan di sampingnya menerima Markdown dan persamaan, serta bisa menaut ke halaman yang sedang dibaca.')],
    ['graph.webp', 1400, 984, t('Citation network around one paper, colored by topic', 'Jaringan sitasi di sekitar satu paper, diwarnai menurut topik'),
      t('See who cites whom', 'Lihat siapa mengutip siapa'),
      t('Open the network around any paper to find what it builds on and what came after. Search OpenAlex, Semantic Scholar, Crossref and arXiv together, and add what you find.',
        'Buka jaringan di sekitar sebuah paper untuk melihat dasarnya dan karya sesudahnya. Cari di OpenAlex, Semantic Scholar, Crossref, dan arXiv sekaligus, lalu tambahkan hasilnya.')],
    ['review.webp', 1400, 807, t('Review matrix with a screening decision and quality score for each paper', 'Matriks tinjauan dengan keputusan seleksi dan skor kualitas tiap paper'),
      t('Run a systematic review', 'Kerjakan tinjauan sistematis'),
      t('Screen papers, score their quality and record methods and gaps in one table. The PRISMA 2020 diagram is drawn from your decisions.',
        'Seleksi paper, nilai kualitasnya, dan catat metode serta celah riset dalam satu tabel. Diagram PRISMA 2020 dibuat dari keputusan Anda.')],
  ]
  const more = [
    [t('Bring your library', 'Bawa pustaka lama'), t('Import BibTeX, RIS, CSL-JSON and EndNote XML, including large Mendeley and Zotero exports.', 'Impor BibTeX, RIS, CSL-JSON, dan EndNote XML, termasuk ekspor besar dari Mendeley dan Zotero.')],
    [t('Add by identifier', 'Tambah lewat nomor'), t('Paste a DOI, arXiv ID, ISBN or PMID and the details are filled in.', 'Tempel DOI, arXiv ID, ISBN, atau PMID, dan rinciannya terisi.')],
    [t('Clean up duplicates', 'Rapikan duplikat'), t('Merge them in one click, and get a warning when a paper has been retracted.', 'Gabungkan sekali klik, dan dapatkan peringatan jika sebuah paper ditarik.')],
    [t('AI, if you want it', 'AI, kalau perlu'), t('Ask questions about a paper with Ollama on your own computer, or with your own API key. It is off until you set it up.', 'Ajukan pertanyaan tentang paper dengan Ollama di komputer sendiri atau API key sendiri. Mati sampai Anda mengaturnya.')],
  ]
  const plugins = [
    ['Microsoft Word', t('Windows, macOS and web', 'Windows, macOS, dan web'), 'microsoft-word'],
    ['LibreOffice Writer', t('Installs from the desktop app', 'Dipasang dari aplikasi desktop'), 'libreoffice-writer'],
    ['Google Docs', t('Needs your own Sitasia server', 'Butuh server Sitasia sendiri'), 'google-docs'],
    ['Chrome, Edge, Firefox', t('Saves the paper you are viewing', 'Menyimpan paper yang sedang dibuka'), 'browser-connector-chrome-edge-firefox'],
  ]

  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${about}">
<link rel="canonical" href="${url}">
<link rel="alternate" hreflang="en" href="${SITE}${BASE}">
<link rel="alternate" hreflang="id" href="${SITE}${BASE}/id">
<link rel="alternate" hreflang="x-default" href="${SITE}${BASE}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Sitasia">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${about}">
<meta property="og:url" content="${url}">
<meta property="og:locale" content="${t('en_US', 'id_ID')}">
<meta property="og:image" content="${SITE}${asset(`share-${lang}.jpg`)}">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0e5a5f">
<link rel="icon" href="${asset('favicon.svg')}" type="image/svg+xml">
<link rel="apple-touch-icon" href="${asset('apple-touch-icon.png')}">
<link rel="preload" href="${asset('newsreader.woff2')}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${asset('style.css')}">
<link rel="modulepreload" href="${asset('story.js')}">
<script type="module" src="${asset('page.js')}"></script>
</head>
<body>
${sprite}
<a class="skip" href="#main">${t('Skip to content', 'Langsung ke isi')}</a>
<div class="hero band">
  <header>
    <a class="logo" href="${BASE}${t('', '/id')}"><img src="${asset('symbol.svg')}" alt="" width="36" height="36">Sitasia</a>
    <nav aria-label="${t('Main', 'Utama')}">
      <a class="wide" href="#features">${t('Features', 'Fitur')}</a>
      <a class="wide" href="#write">${t('Plugins', 'Plugin')}</a>
      <a class="wide" href="#compare">${t('Compare', 'Perbandingan')}</a>
      <a class="wide" href="${REPO}">GitHub</a>
      <a href="${BASE}${t('/id', '')}" lang="${t('id', 'en')}" hreflang="${t('id', 'en')}">${t('Bahasa Indonesia', 'English')}</a>
    </nav>
  </header>
  <div class="open" id="main">
    <div class="lead">
      <h1>${words(t('Keep your papers. Cite them in any style.', 'Simpan paper Anda. Sitasi dengan gaya apa pun.'))}</h1>
      <p>${t('Sitasia is a free, open-source reference manager. Your library stays on your own computer and works without the internet.', 'Sitasia adalah pengelola referensi gratis dan sumber terbuka. Pustaka tersimpan di komputer Anda sendiri dan tetap bekerja tanpa internet.')}</p>
      <p class="go"><a class="button" id="get" href="#download" data-for="${t('Download for', 'Unduh untuk')}">${t('Download Sitasia', 'Unduh Sitasia')}</a><a class="plain" href="${guide}">${t('Read the guide', 'Baca panduan')}</a></p>
      <ul class="runs" aria-label="${t('Runs on', 'Berjalan di')}">${platforms.map(([id, name]) => `<li>${icon(id)}${name}</li>`).join('')}</ul>
    </div>
    <fieldset class="sheet">
      <legend>${t('Pick a citation style', 'Pilih gaya sitasi')}</legend>
      ${citations.map((c, i) => `<input type="radio" name="style" id="s${i}"${i === (lang === 'id' ? 1 : 0) ? ' checked' : ''}><label for="s${i}">${c.label}</label>`).join('\n      ')}
      <div class="paper">
        ${citations.map((c) => `<div${c.id.startsWith('latex') ? ' class="code"' : ''}>
          <p class="text">${t('Sharing code and data lets other people check your results', 'Membagikan kode dan data membuat orang lain bisa memeriksa hasil Anda')}${c.cite.includes('super') ? '' : ' '}<mark>${c.cite}</mark>.</p>
          <p class="refs">${t('References', 'Daftar pustaka')}</p>
          <p class="entry">${c.entry.replace(/<\/?a\b[^>]*>/g, '').replace(/\n/g, '<br>')}</p>
        </div>`).join('\n        ')}
      </div>
    </fieldset>
  </div>
</div>

<section class="story">
  <div class="stage">
    <canvas aria-hidden="true"></canvas>
    <div class="cap scatter"><h2>${t('Papers end up everywhere', 'Paper tercecer di mana-mana')}</h2>
    <p>${t('In folders, browser tabs, old drafts and group chats.', 'Di folder, tab peramban, draf lama, dan grup obrolan.')}</p></div>
    <div class="cap linked"><h2>${t('Sitasia shows how they connect', 'Sitasia menunjukkan hubungannya')}</h2>
    <p>${t('Each line is a real citation: 13 of them between these 18 papers, from OpenAlex.', 'Setiap garis adalah sitasi nyata: ada 13 di antara 18 paper ini, menurut OpenAlex.')}</p></div>
    <div class="cap finale">
      <div class="split"><h2>${t('Everything you have read, in one place', 'Semua yang pernah dibaca, di satu tempat')}</h2>
      <p>${t('Sort papers into nested collections, colored tags and saved filters that update themselves. Search titles, authors, notes and the text inside PDFs.', 'Atur paper dalam koleksi bertingkat, tag berwarna, dan filter tersimpan yang memperbarui diri. Cari judul, penulis, catatan, dan teks di dalam PDF.')}</p></div>
      <div class="window">
        <picture>
          <source media="(max-width: 759px)" srcset="${asset(`list-${lang}.webp`)}" width="1000" height="1059">
          <img src="${asset(`library-${lang}.webp`)}" srcset="${asset(`library-${lang}-small.webp`)} 1100w, ${asset(`library-${lang}.webp`)} 2200w" sizes="(min-width: 1320px) 1240px, 92vw" alt="${t('The Sitasia library: collections on the left, papers in the middle, details on the right', 'Pustaka Sitasia: koleksi di kiri, daftar paper di tengah, rincian di kanan')}" width="2200" height="1375" decoding="async">
        </picture>${'<i></i>'.repeat(8)}
      </div>
    </div>
  </div>
</section>

<section class="band" id="features">
  <h2 data-r>${t('From first search to <mark>final draft</mark>', 'Dari pencarian pertama sampai <mark>naskah akhir</mark>')}</h2>
  ${features.map(([img, w, h, alt, name, text]) => `<div class="feature"><div data-r><h3>${name}</h3><p>${text}</p></div>${shot(img, alt, w, h)}</div>`).join('\n  ')}
  <dl>${more.map(([a, b], i) => `<div data-r style="--i:${i}"><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl>
</section>

<section class="band write" id="write">
  <div class="writing">
    <div>
      <h2 data-r>${t('Cite without <mark>leaving your document</mark>', 'Sitasi tanpa <mark>meninggalkan dokumen</mark>')}</h2>
      <p>${t('Search your library from the document, insert the citation, and let Sitasia build the reference list.', 'Cari pustaka langsung dari dokumen, sisipkan sitasinya, dan biarkan Sitasia menyusun daftar pustakanya.')}</p>
      <ul>${plugins.map(([a, b, c], i) => `<li data-r style="--i:${i}"><a href="${guide}#${c}"><b>${a}</b><span>${b}</span></a></li>`).join('')}</ul>
    </div>
    ${shot('writer.webp', t('A citation and reference list inserted in LibreOffice Writer', 'Sitasi dan daftar pustaka yang disisipkan di LibreOffice Writer'), 1360, 480)}
  </div>
</section>

<section class="job" id="job">
  <div class="set">
    <div class="say one"><h2>${t('Start with one number', 'Mulai dari satu nomor')}</h2><p>${t('Paste the DOI of a paper you want to keep.', 'Tempel DOI paper yang ingin Anda simpan.')}</p></div>
    <div class="say two"><h3>${t('The details fill themselves in', 'Rinciannya terisi sendiri')}</h3><p>${t('Title, authors, journal and year come from Crossref.', 'Judul, penulis, jurnal, dan tahun diambil dari Crossref.')}</p></div>
    <div class="say three"><h3>${t('Mark what you will need', 'Tandai yang akan dipakai')}</h3><p>${t('Highlights and notes stay with the paper.', 'Sorotan dan catatan tersimpan bersama papernya.')}</p></div>
    <div class="say four"><h3>${t('Cite it, and the list writes itself', 'Sitasi, dan daftarnya tersusun')}</h3><p>${t('Insert the citation. Sitasia adds the reference.', 'Sisipkan sitasinya. Sitasia menambahkan referensinya.')}</p></div>
    <p class="giant" aria-hidden="true">${t('On your own machine', 'Di komputer sendiri')}</p>
    <div class="desk" aria-hidden="true">
      <div class="doc"><p class="tab">${t('Chapter 2', 'Bab 2')}</p><p class="head">${t('Managing research data', 'Mengelola data penelitian')}</p>
        <p class="body">${t('Good data management helps other researchers discover and reuse published work', 'Pengelolaan data yang baik membantu peneliti lain menemukan dan memakai ulang karya yang sudah terbit')} <span class="slot"><mark>(Wilkinson et al., 2016)</mark>.</span></p>
        <div class="list"><p class="head">${t('References', 'Daftar pustaka')}</p><p class="entry">Wilkinson, M. D., Dumontier, M., Aalbersberg, I. J., Appleton, G., Axton, M., Baak, A., Blomberg, N., Boiten, J.-W., da Silva Santos, L. B., Bourne, P. E., Bouwman, J., Brookes, A. J., Clark, T., Crosas, M., Dillo, I., Dumon, O., Edmunds, S., Evelo, C. T., Finkers, R., … Mons, B. (2016). The FAIR Guiding Principles for scientific data management and stewardship. <i>Scientific Data</i>, <i>3</i>(1). https://doi.org/10.1038/sdata.2016.18</p></div></div>
      <div class="page"><p class="tab">Scientific Data</p><p class="head">The FAIR Guiding Principles for scientific data management and stewardship</p><p class="by">Wilkinson et al., 2016</p>
        <p class="body"><mark>There is an urgent need to improve the infrastructure supporting the reuse of scholarly data.</mark> A diverse set of stakeholders—representing academia, industry, funding agencies, and scholarly publishers—have come together to design and jointly endorse a concise and measureable set of principles that we refer to as the FAIR Data Principles. <mark>The intent is that these may act as a guideline for those wishing to enhance the reusability of their data holdings.</mark></p>
        <p class="pin">${t('Use this in chapter 2', 'Pakai di bab 2')}</p></div>
      <div class="card"><div class="field"><span class="doi">10.1038/sdata.2016.18</span><b>${t('Add', 'Tambah')}</b></div>
        <div class="rest"><dl>${[[t('Title', 'Judul'), 'The FAIR Guiding Principles for scientific data management and stewardship'], [t('Authors', 'Penulis'), t('Wilkinson, Dumontier, Aalbersberg and 50 others', 'Wilkinson, Dumontier, Aalbersberg, dan 50 lainnya')], [t('Journal', 'Jurnal'), 'Scientific Data, 3(1)'], [t('Year', 'Tahun'), '2016']].map(([a, b]) => `<div><dt>${a}</dt><dd><span>${b}</span></dd></div>`).join('')}</dl></div></div>
      <span class="chip">(Wilkinson et al., 2016)</span>
    </div>
    <div class="ground"><div class="strip">
      <div class="intro"><p class="big">${t('Three desktop apps.<br>One server,<br><em>if you need it.</em>', 'Tiga aplikasi desktop.<br>Satu server,<br><em>kalau perlu.</em>')}</p>
      <p>${t('On your own, the desktop app is all you need. A lab or campus can add a server to share libraries.', 'Untuk sendiri, aplikasi desktop sudah cukup. Lab atau kampus bisa menambah server untuk berbagi pustaka.')}</p></div>
      ${platforms.map(([id, name, text, href, label]) => `<div class="plat">${icon(id)}<h3>${name}</h3><p>${text}</p><a href="${href}">${label}<span class="sr"> ${name}</span></a></div>`).join('\n      ')}
    </div></div>
  </div>
</section>

<section class="band compare" id="compare">
  <div class="split"><h2 data-r>${t('Next to the apps you <mark>already know</mark>', 'Di samping aplikasi yang <mark>sudah ada</mark>')}</h2>
  <p data-r>${t('Zotero, Mendeley and EndNote are good at different things. Here is where Sitasia differs, and where it is still behind.', 'Zotero, Mendeley, dan EndNote punya kelebihan masing-masing. Ini yang berbeda di Sitasia, dan yang masih tertinggal.')}</p></div>
  <fieldset class="versus"><legend>${t('Compare Sitasia with', 'Bandingkan Sitasia dengan')}</legend>
    ${rivals.map((name, i) => `<input type="radio" name="rival" id="v${i}"${i ? '' : ' checked'}><label for="v${i}">${name}</label>`).join('')}
    <table>
      <caption class="sr">${t('Sitasia compared with Zotero, Mendeley and EndNote', 'Perbandingan Sitasia dengan Zotero, Mendeley, dan EndNote')}</caption>
      <thead><tr><td></td><th scope="col"><img src="${asset('symbol.svg')}" alt="" width="28" height="28">Sitasia</th>${rivals.map((name) => `<th scope="col">${name}</th>`).join('')}</tr></thead>
      <tbody>${compare.map(([name, ...cells]) => `<tr data-r><th scope="row">${name}</th>${cells.map((c) => `<td>${c}</td>`).join('')}</tr>`).join('\n      ')}</tbody>
    </table>
  </fieldset>
  <p class="small">${t('Checked on 2 January 2027. Sources:', 'Diperiksa 2 Januari 2027. Sumber:')} ${sources.map(([name, links]) => `${name} (${links.map(([href, label]) => `<a href="${href}">${label}</a>`).join(', ')})`).join('; ')}. ${t('Product names belong to their owners.', 'Nama produk adalah milik pemiliknya masing-masing.')}</p>
</section>

<section class="band download" id="download">
  <div class="split" data-r><h2>${t('Download Sitasia', 'Unduh Sitasia')}</h2><p>${t(`Version ${VERSION}. Free, under the MIT licence.`, `Versi ${VERSION}. Gratis, berlisensi MIT.`)}</p></div>
  <ul class="systems">${systems.map(([id, name, need, files, anchor], n) => `
    <li data-os="${id}" data-r style="--i:${n}"><h3>${icon(id)}<span>${name}</span></h3><p>${need}</p>${files.map(([label, file], i) => `<a class="${i ? 'second' : 'button'}" href="${FILES}/${file}">${label}</a>`).join('')}<a class="how" href="${guide}#${anchor}">${t(`How to install on ${name}`, `Cara memasang di ${name}`)}</a></li>`).join('')}
  </ul>
  <p class="note">${t('Windows and macOS show a warning the first time, because the installers are not signed with a paid certificate. The install guides show how to continue.', 'Windows dan macOS menampilkan peringatan saat pertama dibuka, karena installer belum ditandatangani dengan sertifikat berbayar. Panduan pemasangan menunjukkan cara melanjutkannya.')}</p>
  <div class="server"><div><h3>${icon('server')}${t('For a lab or campus', 'Untuk lab atau kampus')}</h3><p>${t('Run Sitasia as a web app on your own server, with accounts and shared group libraries.', 'Jalankan Sitasia sebagai aplikasi web di server sendiri, lengkap dengan akun dan pustaka grup.')}</p></div><a class="second" href="${dockerGuide}">${t('Set up with Docker', 'Pasang dengan Docker')}</a></div>
</section>

<footer class="band">
  <p class="logo"><img src="${asset('symbol.svg')}" alt="" width="36" height="36">Sitasia</p>
  <p>${t('Made by', 'Dibuat oleh')} <a href="${SITE}">Yudha Islami Sulistya</a>. ${t('The code is open on', 'Kodenya terbuka di')} <a href="${REPO}">GitHub</a>. ${t('Found a problem?', 'Menemukan masalah?')} <a href="${REPO}/issues">${t('Report it', 'Laporkan')}</a>.</p>
  <p class="small">${t('Screenshots show demo data. They include', 'Tangkapan layar memakai data contoh, termasuk artikel')} <a href="https://doi.org/10.1038/sdata.2016.18">Wilkinson ${t('et al.', 'dkk.')} (2016)</a>, CC BY 4.0. ${t('The citation example uses', 'Contoh sitasi memakai')} <a href="https://doi.org/10.1371/journal.pcbi.1003285">Sandve ${t('et al.', 'dkk.')} (2013)</a>.</p>
</footer>
</body>
</html>
`
}

writeFileSync(new URL('en.html', out), page('en'))
writeFileSync(new URL('id.html', out), page('id'))
