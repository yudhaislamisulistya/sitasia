// Builds the landing page in English and Indonesian. No dependencies: node src/build.mjs
import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { articles, addresses } from './articles.mjs'

const SITE = 'https://yis.web.id'
const BASE = '/sitasia'
const VERSION = '0.5.2'
const LENGTH = { en: 44, id: 44 } // seconds of demo video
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
for (const name of ['graph.json', 'styles.json']) publish(name, readFileSync(new URL(`src/${name}`, root)))
// In this order, because each script imports the ones before it by their hashed names.
for (const name of ['story.js', 'job.js', 'demos.js', 'film.js', 'page.js', 'article.js']) {
  publish(name, readFileSync(new URL(`src/${name}`, root), 'utf8').replace(/'\.\/(\w+\.js)'/g, (_, n) => `'${asset(n)}'`))
}

const sprite = readFileSync(new URL('src/icons.svg', root), 'utf8')
const icon = (name) => `<svg class="icon" aria-hidden="true"><use href="#i-${name}"/></svg>`
// The same icons in parts, for the places where they react to a pointer or a tap.
const parts = {
  windows: '<path d="M1 1h10.5v10.5H1z"/><path d="M12.5 1H23v10.5H12.5z"/><path d="M1 12.5h10.5V23H1z"/><path d="M12.5 12.5H23V23H12.5z"/>',
  mac: '<path d="M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09z"/><path d="M15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"/>',
  linux: '<use href="#i-linux"/>',
  server: '<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="8" x="2" y="2" rx="2"/><rect width="20" height="8" x="2" y="14" rx="2"/><path d="M6 6h.01"/><path d="M6 18h.01"/></g>',
}
const live = (name) => `<svg class="icon live os-${name}" viewBox="0 0 24 24" aria-hidden="true">${parts[name]}</svg>`

// Written by Sitasia itself (POST /citations/format) for one paper.
const data = (name) => JSON.parse(readFileSync(new URL(`src/${name}`, root), 'utf8'))
const citations = data('citations.json')
const styles = data('styles.json') // every built-in style: id, name, citation, reference
const local = data('local.json') // one article from an Indonesian journal in three styles

// Everything in <head>. `here` maps each language of the page to its address.
const text = (html) => html.replace(/<dt>/g, ' ').replace(/<\/dt>/g, ': ').replace(/<[^>]+>/g, '').replace(/&amp;/g, '&').replace(/\s+/g, ' ').trim()
const facts = (...things) => `<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', '@graph': things }).replace(/</g, '\\u003c')}</script>`
const maker = { '@type': 'Person', '@id': `${SITE}/#person`, name: 'Yudha Islami Sulistya', url: SITE }
const asked = (list) => ({ '@type': 'FAQPage', mainEntity: list.map(([q, a]) => ({ '@type': 'Question', name: q, acceptedAnswer: { '@type': 'Answer', text: text(a) } })) })
const clip = (lang, id, name, description, seconds) => ({ '@type': 'VideoObject', name, description, inLanguage: lang, duration: `PT${Math.round(seconds)}S`, uploadDate: '2027-01-02T20:00:00+07:00', thumbnailUrl: SITE + asset(`${id}-${lang}.webp`), contentUrl: SITE + asset(`${id}-${lang}.mp4`) })
const head = ({ lang, title, about, here, script, type = 'website', ld, preload = '' }) => `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${about}">
<link rel="canonical" href="${SITE}${here[lang]}">
${here.en && here.id ? `<link rel="alternate" hreflang="en" href="${SITE}${here.en}">
<link rel="alternate" hreflang="id" href="${SITE}${here.id}">
<link rel="alternate" hreflang="x-default" href="${SITE}${here.en}">
` : ''}<meta property="og:type" content="${type}">
<meta property="og:site_name" content="Sitasia">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${about}">
<meta property="og:url" content="${SITE}${here[lang]}">
<meta property="og:locale" content="${lang === 'id' ? 'id_ID' : 'en_US'}">
<meta property="og:image" content="${SITE}${asset(`share-${lang}.jpg`)}">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0e5a5f">
<link rel="icon" href="${asset('favicon.svg')}" type="image/svg+xml">
<link rel="apple-touch-icon" href="${asset('apple-touch-icon.png')}">
<link rel="preload" href="${asset('newsreader.woff2')}" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="${asset('inter.woff2')}" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${asset('style.css')}">
${preload}<script type="module" src="${asset(script)}"></script>
${facts(...ld)}
</head>
`

function page(lang) {
  const t = (en, id) => (lang === 'id' ? id : en)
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
    ['windows', 'Windows', t('Windows 10 and 11, 64-bit', 'Windows 10 dan 11, 64-bit'), [[t('Installer (.exe)', 'Installer (.exe)'), `Sitasia_${VERSION}_x64-setup.exe`, 'windows-exe'], ['.msi', `Sitasia_${VERSION}_x64_en-US.msi`, 'windows-msi']], 'windows-10--11-x64'],
    ['mac', 'macOS', t('macOS 11 or newer', 'macOS 11 atau lebih baru'), [['Apple Silicon (.dmg)', `Sitasia_${VERSION}_aarch64.dmg`, 'mac-arm'], ['Intel (.dmg)', `Sitasia_${VERSION}_x64.dmg`, 'mac-intel']], 'macos-apple-silicon--intel'],
    ['linux', 'Linux', t('64-bit Intel or AMD', 'Intel atau AMD 64-bit'), [['Debian, Ubuntu (.deb)', `Sitasia_${VERSION}_amd64.deb`, 'linux-deb'], ['AppImage', `Sitasia_${VERSION}_amd64.AppImage`, 'linux-appimage']], 'linux-x86_64'],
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
    [`reader-${lang}.webp`, 1400, 887, t('PDF reader with highlights in three colors and a list of marks', 'Pembaca PDF dengan sorotan tiga warna dan daftar penanda'),
      t('Read and mark up', 'Baca dan tandai'),
      t('Open PDFs in tabs, highlight in five colors and pin notes. The notebook beside the page takes Markdown and equations, and links back to the page you were reading.',
        'Buka PDF dalam tab, sorot dengan lima warna, dan tempel catatan. Buku catatan di sampingnya menerima Markdown dan persamaan, serta bisa menaut ke halaman yang sedang dibaca.')],
    [`graph-${lang}.webp`, 1400, 984, t('Citation network around one paper, colored by topic', 'Jaringan sitasi di sekitar satu paper, diwarnai menurut topik'),
      t('See who cites whom', 'Lihat siapa mengutip siapa'),
      t('Open the network around any paper to find what it builds on and what came after. Search OpenAlex, Semantic Scholar, Crossref and arXiv together, and add what you find.',
        'Buka jaringan di sekitar sebuah paper untuk melihat dasarnya dan karya sesudahnya. Cari di OpenAlex, Semantic Scholar, Crossref, dan arXiv sekaligus, lalu tambahkan hasilnya.')],
    [`review-${lang}.webp`, 1400, 807, t('Review matrix with a screening decision and quality score for each paper', 'Matriks tinjauan dengan keputusan seleksi dan skor kualitas tiap paper'),
      t('Run a systematic review', 'Kerjakan tinjauan sistematis'),
      t('Screen papers, score their quality and record methods and gaps in one table. The PRISMA 2020 diagram is drawn from your decisions.',
        'Seleksi paper, nilai kualitasnya, dan catat metode serta celah riset dalam satu tabel. Diagram PRISMA 2020 dibuat dari keputusan Anda.')],
  ]
  const more = [
    [t('Clean up duplicates', 'Rapikan duplikat'), t('Merge them in one click, and get a warning when a paper has been retracted.', 'Gabungkan sekali klik, dan dapatkan peringatan jika sebuah paper ditarik.')],
    [t('AI, if you want it', 'AI, kalau perlu'), t('Ask questions about a paper with Ollama on your own computer, or with your own API key. It is off until you set it up.', 'Ajukan pertanyaan tentang paper dengan Ollama di komputer sendiri atau API key sendiri. Mati sampai Anda mengaturnya.')],
    [t('Everything from the keyboard', 'Semua dari papan ketik'), t('Press Ctrl + K, or Cmd + K on a Mac, to find a paper or run any command.', 'Tekan Ctrl + K, atau Cmd + K di Mac, untuk mencari paper atau menjalankan perintah apa pun.')],
    [t('PDFs import themselves', 'PDF masuk sendiri'), t('Choose a folder in the desktop app. Every new PDF in it is added to your library.', 'Pilih satu folder di aplikasi desktop. Setiap PDF baru di dalamnya masuk ke pustaka.')],
  ]
  // The films of the writing section. films.json holds their length and the start of each step.
  const reel = data('films.json')[lang]
  const src = (name) => [[asset(`${name}.mp4`), 'video/mp4'], [asset(`${name}.webm`), 'video/webm']]
  const film = (name, label, acts, note) => {
    const tall = name === 'word' && { src: src(`word-${lang}-tall`), at: reel.tall.at }
    const file = asset(`${name}-${lang}.mp4`)
    return `<div class="film${tall ? ' both' : ''}">
      <ol class="acts">${acts.map(([a, b], i) => `<li><a href="${file}#t=${reel[name].at[i]}" data-at="${i}"><b>${a}</b><span>${b}</span></a></li>`).join('')}</ol>
      <figure><div class="screen"><picture>${tall ? `<source media="(max-width: 759px)" srcset="${asset(`word-${lang}-tall.webp`)}" width="720" height="810">` : ''}<img src="${asset(`${name}-${lang}.webp`)}" alt="${label}" width="1280" height="800" loading="lazy" decoding="async"></picture>
        <video muted loop playsinline preload="none" hidden aria-label="${label}" data-files='${JSON.stringify({ wide: { src: src(`${name}-${lang}`), at: reel[name].at }, tall: tall || undefined })}'></video></div>
        <figcaption><span>${note}</span><button type="button" class="toggle" hidden data-play="${t('Play', 'Putar')}" data-pause="${t('Pause', 'Jeda')}"><svg viewBox="0 0 24 24" aria-hidden="true"><path class="p1" d="M6 3.5v17L20.5 12z"/><path class="p2" d="M5 4h5v16H5zM14 4h5v16h-5z"/></svg><span></span></button><button type="button" class="full" hidden><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 9V3h6M15 3h6v6M21 15v6h-6M9 21H3v-6" fill="none" stroke="currentColor" stroke-width="2.4"/></svg><span>${t('Full screen', 'Layar penuh')}</span></button></figcaption></figure>
    </div>`
  }
  const wordFilm = film('word', t('The Sitasia panel beside a document: searching, inserting a citation, building the reference list and changing the style', 'Panel Sitasia di samping dokumen: mencari, menyisipkan sitasi, menyusun daftar pustaka, dan mengganti gaya'), [
    [t('Search without leaving the page', 'Cari tanpa pindah jendela'), t('Type a title, author or DOI in the panel.', 'Ketik judul, penulis, atau DOI di panel.')],
    [t('Tick it and insert', 'Centang, lalu sisipkan'), t('One paper, or several in one citation.', 'Satu paper, atau beberapa dalam satu sitasi.')],
    [t('Reference list in one click', 'Daftar pustaka sekali klik'), t('It holds the papers you cited.', 'Isinya paper yang Anda kutip.')],
    [t('New style, whole document', 'Ganti gaya, semua ikut'), t('From APA to IEEE: every citation is rewritten.', 'Dari APA ke gaya dkk.: semua sitasi ditulis ulang.')],
  ], t(`The real add-in panel of Sitasia ${VERSION}, filmed beside a sample document instead of inside Word. Loading times are cut.`, `Panel add-in asli Sitasia ${VERSION}, direkam di samping contoh dokumen, bukan di dalam jendela Word. Waktu memuat dipotong.`))
  const writerFilm = film('writer', t('LibreOffice Writer with the Sitasia menu: inserting a citation and a reference list', 'LibreOffice Writer dengan menu Sitasia: menyisipkan sitasi dan daftar pustaka'), [
    [t('Search from the Sitasia menu', 'Atur gaya, lalu cari'), t('Choose Insert Citation and pick the paper.', 'Semuanya ada di menu Sitasia.')],
    [t('The citation lands at your cursor', 'Sitasi masuk di kursor'), t('It is plain text, so choose the style first.', 'Bentuknya teks biasa, jadi pilih gayanya dulu.')],
    [t('The same menu adds the list', 'Daftar pustaka dari menu yang sama'), t('Put the cursor at the end and choose Insert Bibliography.', 'Taruh kursor di akhir, pilih Insert Bibliography.')],
  ], t(`Recorded in LibreOffice 24.2 with Sitasia ${VERSION}. Loading times are cut.`, `Direkam di LibreOffice 24.2 dengan Sitasia ${VERSION}. Waktu memuat dipotong.`))
  // Menus in the order to click them.
  const keys = (...path) => `<span class="keys">${path.map((x) => `<b>${x}</b>`).join('<i> › </i>')}</span>`
  const manifest = `<a class="second" href="${FILES}/sitasia-word-manifest.xml" data-count="word-manifest">${t('Download the Word manifest', 'Unduh manifest Word')}</a>`
  const setup = [
    ['windows', 'Windows', [
      t(`In Sitasia, open ${keys('Settings', 'Plugins')} and click <b>Download manifest.xml</b>. Save it in a folder you have shared (right-click, ${keys('Properties', 'Sharing')}).`, `Di Sitasia, buka ${keys('Settings', 'Plugins')} dan klik <b>Download manifest.xml</b>. Simpan di folder yang sudah dibagikan (klik kanan, ${keys('Properties', 'Sharing')}).`),
      t(`In Word, open ${keys('File', 'Options', 'Trust Center', 'Trust Center Settings', 'Trusted Add-in Catalogs')}. Add the network path of that folder, tick <b>Show in Menu</b> and restart Word.`, `Di Word, buka ${keys('File', 'Options', 'Trust Center', 'Trust Center Settings', 'Trusted Add-in Catalogs')}. Tambahkan alamat jaringan folder itu, centang <b>Show in Menu</b>, lalu buka ulang Word.`),
      t(`Open ${keys('Home', 'Add-ins')}, look under <b>Shared Folder</b> and choose <b>Sitasia Cite</b>.`, `Buka ${keys('Home', 'Add-ins')}, cari di bagian <b>Shared Folder</b>, lalu pilih <b>Sitasia Cite</b>.`)]],
    ['mac', 'macOS', [
      t(`In Sitasia, open ${keys('Settings', 'Plugins')} and click <b>1-Click Install Word Add-in</b>.`, `Di Sitasia, buka ${keys('Settings', 'Plugins')} dan klik <b>1-Click Install Word Add-in</b>.`),
      t('Quit Word and open it again.', 'Tutup Word, lalu buka lagi.'),
      t(`Open ${keys('Home', 'Add-ins')} and choose <b>Sitasia Cite</b>. In older versions it is under ${keys('Insert', 'Add-ins', 'My Add-ins')}.`, `Buka ${keys('Home', 'Add-ins')}, lalu pilih <b>Sitasia Cite</b>. Di versi lama letaknya di ${keys('Insert', 'Add-ins', 'My Add-ins')}.`)]],
    ['web', t('Word on the web', 'Word di web'), [
      t('This one needs your own Sitasia server with an https address. Download the manifest from its Plugins settings.', 'Cara ini butuh server Sitasia milik sendiri dengan alamat https. Unduh manifest dari pengaturan Plugins di server itu.'),
      t(`In Word, open ${keys('Home', 'Add-ins', 'More Settings', 'Upload My Add-in')} and choose the file.`, `Di Word, buka ${keys('Home', 'Add-ins', 'More Settings', 'Upload My Add-in')}, lalu pilih berkasnya.`),
      t('In the panel, click <b>Connection</b>, choose <b>Sitasia Self-Hosted Server</b> and enter its address and your API key.', 'Di panel, klik <b>Connection</b>, pilih <b>Sitasia Self-Hosted Server</b>, lalu isi alamat server dan API key Anda.')]],
  ]
  const panels = [
    ['panel-many.webp', t('Two papers selected for one citation, with a page number', 'Dua paper dipilih untuk satu sitasi, dengan nomor halaman'), t('Several papers, one citation', 'Beberapa paper, satu sitasi'), t('Add a page number where you need one.', 'Tambahkan nomor halaman kalau perlu.')],
    ['panel-cited.webp', t('The list of papers cited in the document', 'Daftar paper yang dikutip di dokumen'), t('See what you have cited', 'Lihat yang sudah dikutip'), t('The panel keeps the list for this document.', 'Panel menyimpan daftarnya untuk dokumen ini.')],
    ['panel-styles.webp', t('The list of citation styles in the panel', 'Daftar gaya sitasi di panel'), t(`All ${styles.length} styles`, `Semua ${styles.length} gaya`), t('Your own CSL files appear here as well.', 'Berkas CSL milik Anda juga muncul di sini.')],
  ]

  const paths = [
    [t('Students', 'Mahasiswa'), [t('Paste a DOI and the details of the paper fill in', 'Tempel DOI, rincian papernya terisi sendiri'), t('Highlight PDFs and keep notes per page', 'Sorot PDF dan simpan catatan per halaman'), t('Cite in Word or LibreOffice, with <i>et al.</i> or <i>dkk.</i>', 'Sitasi di Word atau LibreOffice, dengan <i>dkk.</i> atau <i>et al.</i>')], '#indonesia', t('See the Indonesian style', 'Lihat gaya dkk.')],
    [t('Lecturers and researchers', 'Dosen dan peneliti'), [t('Search four scholarly databases at once', 'Cari di empat basis data ilmiah sekaligus'), t('Screen papers and get a PRISMA diagram', 'Seleksi paper dan dapatkan diagram PRISMA'), t('Keep a .bib file up to date for LaTeX', 'Berkas .bib untuk LaTeX selalu diperbarui')], '#review', t('Try screening papers', 'Coba seleksi paper')],
    [t('Labs and campuses', 'Lab dan kampus'), [t('Run your own server with Docker', 'Jalankan server sendiri dengan Docker'), t('Everyone gets an account and shared group libraries', 'Setiap orang punya akun dan pustaka grup bersama'), t('Cite in Google Docs', 'Sitasi di Google Docs')], dockerGuide, t('Read the server guide', 'Baca panduan server')],
  ]
  const rules = [
    [t('dkk., dan, hal.', 'dkk., dan, hal.'), t('Citations use Indonesian terms in place of <i>et al.</i>, <i>and</i> and <i>p.</i>', 'Sitasi memakai istilah Indonesia, bukan <i>et al.</i>, <i>and</i>, atau <i>p.</i>')],
    [t('Numbered citations', 'Sitasi bernomor'), t('A second style follows IEEE numbering with the same Indonesian terms, for journals that ask for it.', 'Gaya kedua memakai nomor seperti IEEE dengan istilah Indonesia, untuk jurnal yang memintanya.')],
    [t('PDFs from campus journals', 'PDF dari jurnal kampus'), t('Sitasia looks for open PDFs on OJS sites at .ac.id too, even when their certificate is incomplete.', 'Sitasia juga mencari PDF terbuka di situs OJS kampus (.ac.id), termasuk yang sertifikatnya tidak lengkap.')],
    [t('Menus in Indonesian', 'Menu berbahasa Indonesia'), t('The library and main menus are translated. The PDF reader, network and review table are still in English.', 'Pustaka dan menu utama sudah diterjemahkan. Pembaca PDF, jaringan sitasi, dan tabel tinjauan masih berbahasa Inggris.')],
  ]
  // The words that differ between the two conventions get the highlighter.
  const terms = (html) => html.replace(/et al\.|dkk\.|&(?:amp;)? |dan (?=N\.)|hal\. /g, (w) => `<mark>${w.trim().replace(/^&$/, '&amp;')}</mark>${/ $/.test(w) ? ' ' : ''}`)
  const moves = {
    Mendeley: [
      [t('Export from Mendeley', 'Ekspor dari Mendeley'), t('Choose All References, then export them as BibTeX (.bib).', 'Pilih All References, lalu ekspor sebagai BibTeX (.bib).')],
      [t('Import into Sitasia', 'Impor ke Sitasia'), t('Open Import / Export, choose BibTeX, load the file and click Import.', 'Buka Impor / Ekspor, pilih BibTeX, muat berkasnya, lalu klik Import.')],
      [t('Bring the PDFs', 'Bawa PDF-nya'), t('Point Watch Folder at your old PDF folder. A file you already have is stored once.', 'Arahkan Watch Folder ke folder PDF lama. Berkas yang sama hanya disimpan sekali.')],
    ],
    Zotero: [
      [t('Export from Zotero', 'Ekspor dari Zotero'), t('Right-click your library, choose Export Library and pick BibTeX or CSL JSON.', 'Klik kanan pustaka, pilih Export Library, lalu pilih BibTeX atau CSL JSON.')],
      [t('Import into Sitasia', 'Impor ke Sitasia'), t('Open Import / Export, choose the same format, load the file and click Import.', 'Buka Impor / Ekspor, pilih format yang sama, muat berkasnya, lalu klik Import.')],
      [t('Bring the PDFs', 'Bawa PDF-nya'), t('They are in the Zotero/storage folder. Drop them on Sitasia, or use Watch Folder.', 'Letaknya di folder Zotero/storage. Seret ke Sitasia, atau pakai Watch Folder.')],
    ],
  }
  // The app's six themes, with the accent of each in light and dark. From apps/web/src/app.css.
  const themes = [['sitasia', 'Sitasia', '#0e5a5f', '#239ba3'], ['ocean', 'Ocean', '#1d4ed8', '#60a5fa'], ['forest', 'Forest', '#166534', '#34d399'], ['plum', 'Plum', '#6d28d9', '#a78bfa'], ['terracotta', 'Terracotta', '#c2410c', '#f06b46'], ['graphite', 'Graphite', '#334155', '#94a3b8']]
  // Each answer was checked against the code of v0.5.2. Check them again for a new release.
  const code = (...lines) => lines.map((line) => `<code>${line}</code>`).join(' ')
  const faq = [
    [t('Is it really free?', 'Benar-benar gratis?'), t('Yes. There is no subscription and no paid version, and the MIT licence lets you use and change the code. Only the optional AI can cost money, if you connect it to a paid provider.', 'Ya. Tidak ada langganan atau versi berbayar, dan lisensi MIT membolehkan Anda memakai serta mengubah kodenya. Yang bisa berbiaya hanya asisten AI, itu pun kalau Anda menghubungkannya ke penyedia berbayar.')],
    [t('Where is my data kept?', 'Data saya disimpan di mana?'), `${t('In one folder on your computer: the library in an SQLite file, the PDFs next to it. To back up, close Sitasia and copy the folder.', 'Di satu folder di komputer Anda: pustaka dalam berkas SQLite, PDF di sebelahnya. Untuk membuat cadangan, tutup Sitasia lalu salin foldernya.')}</p><dl class="where"><dt>Windows</dt><dd>${code('%APPDATA%\\org.sitasia.desktop')}</dd><dt>macOS</dt><dd>${code('~/Library/Application Support/org.sitasia.desktop')}</dd><dt>Linux</dt><dd>${code('~/.local/share/org.sitasia.desktop')}</dd></dl><p>`],
    [t('Does it work without internet?', 'Bisa dipakai tanpa internet?'), t('Yes, for your library, PDFs, notes, search and citations. You need a connection to look up a DOI, search for new papers, load a citation network or use an online AI.', 'Bisa, untuk pustaka, PDF, catatan, pencarian, dan sitasi. Internet diperlukan untuk mengambil rincian dari DOI, mencari paper baru, memuat jaringan sitasi, dan memakai AI daring.')],
    [t('What does Sitasia send out?', 'Apa saja yang dikirim keluar?'), t('There is no usage tracking in the code. Lookups send a DOI, title or search term to services such as Crossref and OpenAlex. The app loads its fonts from Google Fonts. If you turn on an online AI, the text you ask about goes to that provider.', 'Tidak ada pelacak pemakaian di kodenya. Pencarian mengirim DOI, judul, atau kata kunci ke layanan seperti Crossref dan OpenAlex. Aplikasi memuat hurufnya dari Google Fonts. Kalau Anda menyalakan AI daring, teks yang ditanyakan dikirim ke penyedia itu.')],
    [t('Why do Windows and macOS warn me?', 'Kenapa Windows dan macOS memberi peringatan?'), t(`The installers are not signed with a paid certificate yet, so both systems call the maker unknown. GitHub builds them from the open code and shows a SHA-256 for each file on the <a href="${REPO}/releases/tag/v${VERSION}">release page</a>. <a href="#first">See which buttons to click</a>.`, `Installernya belum ditandatangani dengan sertifikat berbayar, jadi kedua sistem menganggap pembuatnya tidak dikenal. Berkasnya dibuat oleh GitHub dari kode yang terbuka, dan SHA-256 tiap berkas ada di <a href="${REPO}/releases/tag/v${VERSION}">halaman rilis</a>. <a href="#first">Lihat tombol yang harus diklik</a>.`)],
    [t('Can I leave again later?', 'Kalau nanti ingin pindah lagi?'), t('Yes. Export your references as BibTeX, RIS, CSL-JSON or EndNote XML, and other reference managers can read them. Highlights and notes made in Sitasia may not come along.', 'Bisa. Ekspor referensi sebagai BibTeX, RIS, CSL-JSON, atau EndNote XML, lalu buka di pengelola referensi lain. Sorotan dan catatan yang dibuat di Sitasia belum tentu ikut.')],
    [t('Can I use it on two computers?', 'Bisa dipakai di dua komputer?'), t('Each computer works on its own. Syncing goes through your own server, and in v0.5.2 it can still fail on a new installation.', 'Tiap komputer bisa dipakai sendiri-sendiri. Sinkronisasi berjalan lewat server milik Anda, dan di v0.5.2 masih bisa gagal pada pemasangan baru.')],
  ]
  const fresh = [
    ['0.5.2', t('Group libraries can be deleted', 'Pustaka grup bisa dihapus')],
    ['0.5.2', t('Smart collections open faster', 'Koleksi pintar terbuka lebih cepat')],
    ['0.5.2', t('The panel on the right can be hidden', 'Panel di sisi kanan bisa disembunyikan')],
    ['0.5.1', t('Large imports are faster and show the time left', 'Impor besar lebih cepat dan menampilkan sisa waktu')],
    ['0.5.1', t('All duplicates can be merged in one click', 'Semua duplikat bisa digabung sekali klik')],
  ]
  // The first launch on each system. The windows are drawn here, not screenshots.
  const press = (text) => `<span class="press">${text}<svg class="hand" viewBox="0 0 24 24"><path d="M5 2l14 11-6.5.8L9 20z"/></svg></span>`
  const smart = (rest) => `<div class="mock win" aria-hidden="true"><b>${t('Windows protected your PC', 'Windows melindungi PC Anda')}</b><p>${t('Microsoft Defender SmartScreen prevented an unrecognized app from starting.', 'Microsoft Defender SmartScreen mencegah aplikasi yang tidak dikenal dijalankan.')}</p>${rest}</div>`
  const command = (text) => `<div class="cmd"><code>${text}</code><button type="button" hidden data-done="${t('Copied', 'Tersalin')}">${t('Copy', 'Salin')}</button></div>`
  const launch = [
    ['windows', 'Windows', `<ol><li><p>${t('Click <b>More info</b>.', 'Klik <b>Info selengkapnya</b> (More info).')}</p>${smart(`<p>${press(`<u>${t('More info', 'Info selengkapnya')}</u>`)}</p><div><span>${t("Don't run", 'Jangan jalankan')}</span></div>`)}</li>
        <li><p>${t('Click <b>Run anyway</b>.', 'Klik <b>Tetap jalankan</b> (Run anyway).')}</p>${smart(`<p>Sitasia_${VERSION}_x64-setup.exe</p><div>${press(t('Run anyway', 'Tetap jalankan'))}<span>${t("Don't run", 'Jangan jalankan')}</span></div>`)}</li></ol>
        <p>${t('Then follow the installer. If no warning appears, there is nothing to do here.', 'Setelah itu ikuti installernya. Kalau peringatan ini tidak muncul, langkah ini tidak diperlukan.')}</p>`],
    ['mac', 'macOS', `<ol><li><p>${t('Open Sitasia once and click <b>Done</b>, not Move to Trash.', 'Buka Sitasia sekali, lalu klik <b>Selesai</b> (Done), bukan Pindahkan ke Tong Sampah.')}</p><div class="mock mac" aria-hidden="true"><img src="${asset('symbol.svg')}" alt="" width="44" height="44"><b>${t('“Sitasia” Not Opened', '“Sitasia” Tidak Dibuka')}</b><p>${t('Apple could not verify “Sitasia” is free of malware.', 'Apple tidak dapat memverifikasi bahwa “Sitasia” bebas dari malware.')}</p><div>${press(t('Done', 'Selesai'))}<span>${t('Move to Trash', 'Pindahkan ke Tong Sampah')}</span></div></div></li>
        <li><p>${t('In System Settings, under Privacy &amp; Security, click <b>Open Anyway</b>.', 'Di Pengaturan Sistem, bagian Privasi &amp; Keamanan, klik <b>Tetap Buka</b> (Open Anyway).')}</p><div class="mock mac set" aria-hidden="true"><b>${t('Security', 'Keamanan')}</b><div><p>${t('“Sitasia” was blocked to protect your Mac.', '“Sitasia” diblokir untuk melindungi Mac Anda.')}</p>${press(t('Open Anyway', 'Tetap Buka'))}</div></div></li></ol>
        <p>${t('If macOS says the app is damaged, or it closes at once, run this in Terminal and open Sitasia again:', 'Kalau macOS menyebut aplikasinya rusak (damaged), atau aplikasi langsung tertutup, jalankan ini di Terminal lalu buka Sitasia lagi:')}</p>${command('xattr -cr /Applications/Sitasia.app')}`],
    ['linux', 'Linux', `<p>${t('Linux shows no warning. Open a terminal in your download folder. On Debian and Ubuntu:', 'Linux tidak menampilkan peringatan. Buka terminal di folder unduhan. Di Debian dan Ubuntu:')}</p>${command(`sudo apt install ./Sitasia_${VERSION}_amd64.deb`)}
        <p>${t('On other distributions, with the AppImage:', 'Di distribusi lain, dengan AppImage:')}</p>${command(`chmod +x Sitasia_${VERSION}_amd64.AppImage &amp;&amp; ./Sitasia_${VERSION}_amd64.AppImage`)}`],
  ]
  const said = {
    add: t('Paste a DOI and the details fill in', 'Tempel DOI, rinciannya terisi'),
    read: t('Find a paper and mark what matters', 'Cari paper, lalu tandai yang penting'),
    graph: t('See who cites whom', 'Lihat siapa mengutip siapa'),
    review: t('Get the PRISMA diagram', 'Dapatkan diagram PRISMA'),
    cite: t('Copy the references in IEEE style', 'Salin daftar pustaka dengan gaya dkk.'),
  }
  const chapters = data('demo.json')[lang].map(([id, at]) => [at, said[id]])
  // What takes the place of each screenshot when scripts run. See src/demos.js.
  const foot = (hint, extra = '') => `<p class="hint"><span>${hint}</span>${extra}<button type="button" class="real">${t('See the real screen', 'Lihat layar aslinya')}</button></p>`
  const inks = [['#facc15', t('Yellow', 'Kuning')], ['#4ade80', t('Green', 'Hijau')], ['#38bdf8', t('Blue', 'Biru')], ['#fb7185', t('Red', 'Merah')], ['#c084fc', t('Purple', 'Ungu')]]
  const lines = ['There is an urgent need to improve the infrastructure supporting the reuse of scholarly data.', 'The intent is that these may act as a guideline for those wishing to enhance the reusability of their data holdings.', 'Distinct from peer initiatives that focus on the human scholar, the FAIR Principles put specific emphasis on enhancing the ability of machines to automatically find and use the data, in addition to supporting its reuse by individuals.', 'This Comment is the first formal publication of the FAIR Principles, and includes the rationale behind them, and some exemplar implementations in the community.']
  const pool = [['Highly accurate protein structure prediction with AlphaFold', 'Jumper 2021'], ['High-performance medicine: the convergence of human and artificial intelligence', 'Topol 2019'], ['U-Net: Convolutional Networks for Biomedical Image Segmentation', 'Ronneberger 2015'], ['XGBoost: A Scalable Tree Boosting System', 'Chen 2016'], ['Random Forests', 'Breiman 2001']]
  const tries = [
    `<div class="try read" hidden data-r><div class="inks" role="radiogroup" aria-label="${t('Highlighter color', 'Warna stabilo')}">${inks.map(([c, name], i) => `<label style="--ink:${c}"><input type="radio" name="ink" value="${c}"${i ? '' : ' checked'}><span class="sr">${name}</span></label>`).join('')}</div>
      <div class="leaf"><p class="tab">Scientific Data, 2016</p><p class="head">The FAIR Guiding Principles for scientific data management and stewardship</p><p class="body" lang="en">${lines.map((l) => `<span role="button" tabindex="0" aria-pressed="false">${l}</span>`).join(' ')}</p></div>
      <div class="side"><p><b>${t('Highlights', 'Sorotan')}</b> <output>0</output></p><p class="empty">${t('Nothing marked yet.', 'Belum ada yang ditandai.')}</p><ol lang="en"></ol></div>
      ${foot(t('Pick a color and click a sentence.', 'Pilih warna, lalu klik sebuah kalimat.'))}</div>`,
    `<div class="try network" hidden data-r data-src="${asset('graph.json')}" data-seed="${t('The paper in the middle', 'Paper di tengah')}" data-base="${t('Cited by the paper in the middle', 'Dikutip oleh paper di tengah')}" data-later="${t('Cites the paper in the middle', 'Mengutip paper di tengah')}" data-times="${t('Cited # times', 'Dikutip # kali')}">
      <div class="tabs" role="radiogroup" aria-label="${t('Papers to show', 'Paper yang ditampilkan')}">${[t('All', 'Semua'), t('What it builds on', 'Dasarnya'), t('What came after', 'Karya sesudahnya')].map((x, i) => `<label><input type="radio" name="net" value="${i}"${i ? '' : ' checked'}><span>${x}</span></label>`).join('')}</div>
      <svg aria-hidden="true"></svg>
      <div class="info"><div aria-live="polite"><p class="kind"></p><p class="name" lang="en"></p><p><span class="by"></span>. <span class="times"></span>.</p></div><div class="step"><button type="button" data-step="-1" aria-label="${t('Previous paper', 'Paper sebelumnya')}">←</button><button type="button" data-step="1" aria-label="${t('Next paper', 'Paper berikutnya')}">→</button></div></div>
      ${foot(t('Touch a dot to see the paper.', 'Sentuh sebuah titik untuk melihat papernya.'))}</div>`,
    `<div class="try review" hidden data-r><p class="ask"><b>${t('Question', 'Pertanyaan')}</b> ${t('How is AI used in health research?', 'Bagaimana AI dipakai dalam riset kesehatan?')}</p>
      <ul>${pool.map(([a, b]) => `<li data-v=""><p><b lang="en">${a}</b><span>${b}</span></p><div role="group" aria-label="${a}">${[['in', t('Include', 'Terima')], ['maybe', t('Maybe', 'Mungkin')], ['out', t('Exclude', 'Tolak')]].map(([v, x]) => `<button type="button" value="${v}" aria-pressed="false">${x}</button>`).join('')}</div></li>`).join('')}</ul>
      <div class="flow"><p>${t('Found', 'Ditemukan')} <b>${pool.length}</b></p><p>${t('Screened', 'Diseleksi')} <b data-n="done">0</b> <small>${t('left', 'sisa')} <span data-n="left">${pool.length}</span></small></p><div><p class="in">${t('Included', 'Diterima')} <b data-n="in">0</b></p><p class="maybe">${t('Maybe', 'Mungkin')} <b data-n="maybe">0</b></p><p class="out">${t('Excluded', 'Ditolak')} <b data-n="out">0</b></p></div></div>
      ${foot(t('Decide, and the PRISMA counts follow.', 'Putuskan, dan angka PRISMA-nya ikut berubah.'), `<button type="button" class="again">${t('Start over', 'Ulangi')}</button>`)}</div>`,
  ]

  const html = `${head({ lang, title, about, here: { en: BASE, id: `${BASE}/id` }, script: 'page.js', preload: `<link rel="modulepreload" href="${asset('story.js')}">\n`, ld: [
    { '@type': 'SoftwareApplication', '@id': `${SITE}${BASE}#app`, name: 'Sitasia', url: `${SITE}${BASE}${t('', '/id')}`, description: about, applicationCategory: 'EducationalApplication', applicationSubCategory: 'Reference manager', operatingSystem: 'Windows 10, Windows 11, macOS 11+, Linux', softwareVersion: VERSION, dateModified: '2026-12-27', inLanguage: ['en', 'id'], isAccessibleForFree: true, license: 'https://opensource.org/license/mit', downloadUrl: `${REPO}/releases/tag/v${VERSION}`, screenshot: SITE + asset(`library-${lang}.webp`), image: `${SITE}${asset(`share-${lang}.jpg`)}`, offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }, author: maker, sameAs: [REPO], featureList: [t('Cite in Microsoft Word, LibreOffice and Google Docs', 'Sitasi di Microsoft Word, LibreOffice, dan Google Docs'), t(`${styles.length} citation styles`, `${styles.length} gaya sitasi`), t('PDF reader with highlights and notes', 'Pembaca PDF dengan sorotan dan catatan'), t('Citation network', 'Jaringan sitasi'), t('Screening table and PRISMA 2020 diagram', 'Tabel seleksi dan diagram PRISMA 2020')] },
    clip(lang, 'word', t('Cite in Word with Sitasia', 'Sitasi di Word dengan Sitasia'), t('Search your library beside the document, insert citations, build the reference list and change the style.', 'Cari pustaka di samping dokumen, sisipkan sitasi, susun daftar pustaka, dan ganti gayanya.'), reel.word.len),
    clip(lang, 'demo', t('Sitasia in 44 seconds', 'Sitasia dalam 44 detik'), t('From a DOI to a reference list in the Sitasia app.', 'Dari DOI sampai daftar pustaka di aplikasi Sitasia.'), LENGTH[lang]),
    asked(faq),
  ] })}<body>
${sprite}
<a class="skip" href="#main">${t('Skip to content', 'Langsung ke isi')}</a>
<div class="bar"><div>
  <a class="logo" href="#top"><img src="${asset('symbol.svg')}" alt="" width="30" height="30">Sitasia</a>
  <nav aria-label="${t('Sections', 'Bagian halaman')}"><a href="#write">${t('Cite in Word', 'Sitasi di Word')}</a><a href="#features">${t('Features', 'Fitur')}</a><a href="#styles">${t('Styles', 'Gaya sitasi')}</a><a href="#move">${t('Switch', 'Pindah')}</a><a href="#compare">${t('Compare', 'Perbandingan')}</a><a href="#faq">${t('Questions', 'Tanya jawab')}</a></nav>
  <a class="button" href="#download">${t('Download', 'Unduh')}</a></div></div>
<div class="hero band" id="top">
  <header>
    <a class="logo" href="${BASE}${t('', '/id')}"><img src="${asset('symbol.svg')}" alt="" width="36" height="36">Sitasia</a>
    <nav aria-label="${t('Main', 'Utama')}">
      <a class="wide" href="#write">${t('Cite in Word', 'Sitasi di Word')}</a>
      <a class="wide" href="#features">${t('Features', 'Fitur')}</a>
      <a class="wide" href="#styles">${t('Styles', 'Gaya sitasi')}</a>
      <a class="wide" href="#move">${t('Switch', 'Pindah')}</a>
      <a class="wide" href="#compare">${t('Compare', 'Perbandingan')}</a>
      <a class="wide" href="${REPO}">GitHub</a>
      <a href="${BASE}${t('/id', '')}" lang="${t('id', 'en')}" hreflang="${t('id', 'en')}">${t('Bahasa Indonesia', 'English')}</a>
    </nav>
  </header>
  <div class="open" id="main">
    <div class="lead">
      <h1>${words(t('Keep your papers. Cite them in any style.', 'Simpan paper Anda. Sitasi dengan gaya apa pun.'))}</h1>
      <p>${t('Sitasia is a free, open-source reference manager that cites right inside Word. Your library stays on your own computer and works without the internet.', 'Sitasia adalah pengelola referensi gratis dan sumber terbuka yang bisa menyitasi langsung di Word. Pustaka tersimpan di komputer Anda dan tetap bekerja tanpa internet.')}</p>
      <p class="go"><a class="button" id="get" href="#download" data-for="${t('Download for', 'Unduh untuk')}">${t('Download Sitasia', 'Unduh Sitasia')}</a><a class="plain" id="watch" href="${asset(`demo-${lang}.mp4`)}"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3.5v17L20.5 12z"/></svg>${t('Watch the demo', 'Tonton demo')}<span class="long">${LENGTH[lang]} ${t('seconds', 'detik')}</span></a></p>
      <ul class="runs" aria-label="${t('Runs on', 'Berjalan di')}">${platforms.map(([id, name]) => `<li>${live(id)}${name}</li>`).join('')}</ul>
    </div>
    <fieldset class="sheet">
      <legend>${t('Pick a citation style', 'Pilih gaya sitasi')}</legend>
      ${citations.map((c, i) => `<input type="radio" name="style" id="s${i}"${i === (lang === 'id' ? 1 : 0) ? ' checked' : ''}><label for="s${i}">${c.label}</label>`).join('\n      ')}
      <div class="paper">
        ${citations.map((c) => `<div${c.id.startsWith('latex') ? ' class="code"' : ''}>
          <p class="text">${t('Research data that is managed well is easier to find and use again', 'Data penelitian yang dikelola dengan baik lebih mudah ditemukan dan dipakai ulang')}${c.cite.includes('super') ? '' : ' '}<mark>${c.cite}</mark>.</p>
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
    <a class="pass" href="#write">${t('Skip the story', 'Lewati cerita')}</a>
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

<section class="band write" id="write">
  <div class="split"><h2 data-r>${t('Cite right inside <mark>Microsoft Word</mark>', 'Sitasi langsung di <mark>Microsoft Word</mark>')}</h2>
  <p data-r>${t('The Sitasia panel opens next to your document. Find the paper, insert the citation, and keep writing.', 'Panel Sitasia terbuka di samping dokumen. Cari papernya, sisipkan sitasinya, lalu lanjut menulis.')}</p></div>
  <fieldset class="apps"><legend class="sr">${t('Your word processor', 'Pengolah kata Anda')}</legend>
    <input type="radio" name="app" id="a-word" checked><label for="a-word">Word</label><input type="radio" name="app" id="a-writer"><label for="a-writer">LibreOffice</label><input type="radio" name="app" id="a-docs"><label for="a-docs">Google Docs</label>
    <div class="app word">
      ${wordFilm}
      <ul class="panels">${panels.map(([img, alt, a, b], i) => `<li data-r style="--i:${i}">${shot(img, alt, 900, 611)}<h3>${a}</h3><p>${b}</p></li>`).join('')}</ul>
      <div class="setup">
        <div><h3 class="big">${t('Connect Word in three steps', 'Hubungkan Word dalam tiga langkah')}</h3>
          <fieldset><legend class="sr">${t('Where you use Word', 'Tempat Anda memakai Word')}</legend>
          ${setup.map(([id, name], i) => `<input type="radio" name="word" id="w-${id}"${i ? '' : ' checked'}><label for="w-${id}">${id === 'web' ? '' : icon(id)}${name}</label>`).join('')}
          ${setup.map(([id, , steps]) => `<ol class="on-${id}">${steps.map((x) => `<li>${x}</li>`).join('')}</ol>`).join('\n          ')}</fieldset>
          <p class="links">${manifest}<a href="${BASE}/${t('cite-in-word', 'id/sitasi-di-word')}">${t('The full Word guide', 'Panduan lengkap untuk Word')}</a></p></div>
        <div class="proof"><figure data-r><img src="${asset('setup-plugins.webp')}" alt="${t('The Plugins settings in Sitasia with the button to install the Word add-in', 'Pengaturan Plugins di Sitasia dengan tombol pemasangan add-in Word')}" width="1336" height="680" loading="lazy" decoding="async"><figcaption>${t('The install button in Sitasia', 'Tombol pasang di Sitasia')}</figcaption></figure>
          <figure data-r style="--i:1"><img src="${asset('panel-start.webp')}" alt="${t('The panel with a green dot and the words Desktop v0.5.2', 'Panel dengan titik hijau dan tulisan Desktop v0.5.2')}" width="900" height="549" loading="lazy" decoding="async"><figcaption>${t('A green dot means you are connected', 'Titik hijau berarti sudah tersambung')}</figcaption></figure></div>
      </div>
    </div>
    <div class="app writer">
      ${writerFilm}
      <p class="links">${t(`To install it, open ${keys('Settings', 'Plugins')} in Sitasia and click <b>1-Click Install to LibreOffice</b>. Sitasia must be open while you cite.`, `Cara pasang: buka ${keys('Settings', 'Plugins')} di Sitasia, lalu klik <b>1-Click Install to LibreOffice</b>. Sitasia harus terbuka saat Anda menyitasi.`)} <a href="${guide}#libreoffice-writer">${t('LibreOffice guide', 'Panduan LibreOffice')}</a></p>
    </div>
    <div class="app docs">
      <div><h3 class="big">${t('Google Docs works through your own server', 'Google Docs berjalan lewat server sendiri')}</h3>
        <p>${t('Google Docs runs in the cloud and cannot reach an app on your computer. With a Sitasia server on an https address, the same panel opens beside your document.', 'Google Docs berjalan di cloud dan tidak bisa menjangkau aplikasi di komputer Anda. Dengan server Sitasia beralamat https, panel yang sama terbuka di samping dokumen.')}</p>
        <p class="links"><a class="second" href="${guide}#google-docs">${t('Set it up', 'Cara memasang')}</a><a href="${dockerGuide}">${t('About the server', 'Tentang servernya')}</a></p></div>
      <figure><img src="${asset('panel-docs.webp')}" alt="${t('The Sitasia panel for Google Docs with a paper selected', 'Panel Sitasia untuk Google Docs dengan satu paper terpilih')}" width="900" height="1530" loading="lazy" decoding="async"><figcaption>${t('The Google Docs panel, opened in a browser', 'Panel Google Docs, dibuka di peramban')}</figcaption></figure>
    </div>
  </fieldset>
  <p class="links also">${t('Reading in Chrome, Edge or Firefox? The browser connector saves the paper you are viewing.', 'Sedang membaca di Chrome, Edge, atau Firefox? Konektor peramban menyimpan paper yang sedang dibuka.')} <a href="${guide}#browser-connector-chrome-edge-firefox">${t('Get the connector', 'Pasang konektornya')}</a></p>
</section>

<section class="band who" id="who">
  <h2 data-r>${t('For a thesis, a career or a <mark>whole lab</mark>', 'Untuk skripsi, riset, atau <mark>satu lab</mark>')}</h2>
  <div class="paths">${paths.map(([name, items, href, label], i) => `<div data-r style="--i:${i}"><h3>${name}</h3><ul>${items.map((x) => `<li>${x}</li>`).join('')}</ul><a href="${href}">${label}</a></div>`).join('')}</div>
</section>

<section class="band" id="features">
  <h2 data-r>${t('From first search to <mark>final draft</mark>', 'Dari pencarian pertama sampai <mark>naskah akhir</mark>')}</h2>
  ${features.map(([img, w, h, alt, name, text], i) => `<div class="feature" id="${['read', 'network', 'review'][i]}"><div data-r><h3>${name}</h3><p>${text}</p></div><div>${tries[i]}${shot(img, alt, w, h)}</div></div>`).join('\n  ')}
  <div class="feature" id="themes"><div data-r><h3>${t('Make it look like yours', 'Atur tampilannya')}</h3><p>${t('Six color themes, each in light and dark. Pick one and see the app change.', 'Enam tema warna, masing-masing terang dan gelap. Pilih satu dan lihat aplikasinya berubah.')}</p>
    <div class="skins" hidden data-files='${JSON.stringify(Object.fromEntries(themes.flatMap(([id]) => ['light', 'dark'].map((m) => [`${id}-${m}`, asset(`theme-${lang}-${id}-${m}.webp`)]))))}'>
      <div role="radiogroup" aria-label="${t('Color theme', 'Tema warna')}">${themes.map(([id, name, a, b]) => `<label style="--a:${a};--b:${b}"><input type="radio" name="skin" value="${id}"${id === 'sitasia' ? ' checked' : ''}><span>${name}</span></label>`).join('')}</div>
      <div class="tabs" role="radiogroup" aria-label="${t('Brightness', 'Kecerahan')}"><label><input type="radio" name="mode" value="light"><span>${t('Light', 'Terang')}</span></label><label><input type="radio" name="mode" value="dark" checked><span>${t('Dark', 'Gelap')}</span></label></div>
    </div></div>
    <div>${shot(`theme-${lang}-sitasia-dark.webp`, t('The Sitasia library in a color theme', 'Pustaka Sitasia dalam salah satu tema warna'), 1400, 875)}</div></div>
  <dl>${more.map(([a, b], i) => `<div data-r style="--i:${i}"><dt>${a}</dt><dd>${b}</dd></div>`).join('')}</dl>
</section>

<section class="band local" id="indonesia">
  <div class="rules">
    <div>
      <h2 data-r>${t('Ready for papers <mark>written in Indonesia</mark>', 'Siap untuk aturan penulisan <mark>di Indonesia</mark>')}</h2>
      <ul>${rules.map(([a, b], i) => `<li data-r style="--i:${i}"><b>${a}</b><p>${b}</p></li>`).join('')}</ul>${lang === 'id' ? `
      <p class="links"><a href="${BASE}/id/cara-sitasi-dkk">Cara menulis sitasi dengan dkk.</a></p>` : ''}
    </div>
    <fieldset class="duo" data-r><legend>${t('One article in three styles', 'Satu artikel dalam tiga gaya')}</legend>
      <input type="radio" name="duo" id="d0"><label for="d0">APA</label><input type="radio" name="duo" id="d1" checked><label for="d1">Indonesia (dkk.)</label><input type="radio" name="duo" id="d2"><label for="d2">${t('Indonesia, numbered', 'Indonesia, bernomor')}</label>
      <div class="paper">${local.map((c) => `<div><p class="text">${t('Language models can now summarise Indonesian text', 'Model bahasa kini bisa meringkas teks berbahasa Indonesia')} ${terms(c.cite)}.</p><p class="refs">${t('References', 'Daftar pustaka')}</p><p class="entry">${terms(c.entry)}</p></div>`).join('')}</div>
    </fieldset>
  </div>
</section>

<section class="band" id="styles">
  <div class="split"><h2 data-r>${t(`${styles.length} citation styles. <mark>Find yours.</mark>`, `${styles.length} gaya sitasi. <mark>Cari punya Anda.</mark>`)}</h2>
  <p data-r>${t('From APA and IEEE to Nature and The Lancet. If your journal has its own CSL file, upload it in the app.', 'Dari APA dan IEEE sampai Nature dan The Lancet. Jika jurnal Anda punya berkas CSL sendiri, unggah saja di aplikasi.')}</p></div>
  <div class="pair">
    <div class="finder" hidden data-src="${asset('styles.json')}" data-first="${t('apa', 'indonesia-author-date')}" data-hits="${t('# styles found', '# gaya ditemukan')}" data-none="${t('No style with that name. You can upload a CSL file in the app.', 'Tidak ada gaya dengan nama itu. Anda bisa mengunggah berkas CSL di aplikasi.')}" data-only="${t('This style has no reference list.', 'Gaya ini tidak memakai daftar pustaka.')}">
      <label for="q">${t('Search by name or journal', 'Cari nama gaya atau jurnal')}</label>
      <input type="search" id="q" placeholder="${t('For example: Vancouver', 'Misalnya: Vancouver')}" autocomplete="off" spellcheck="false">
      <p class="hits" role="status">${t(`${styles.length} styles`, `${styles.length} gaya`)}</p>
      <ul></ul>
    </div>
    <div class="sample" aria-live="polite">${[styles.find((s) => s[0] === t('apa', 'indonesia-author-date'))].map(([, name, cite, entry]) => `<p class="tab which">${name}</p>
      <p class="text">${t('Sharing code and data lets other people check your results', 'Membagikan kode dan data membuat orang lain bisa memeriksa hasil Anda')}<span class="gap"> </span><mark>${cite}</mark>.</p>
      <p class="refs">${t('References', 'Daftar pustaka')}</p><p class="entry">${entry}</p>`).join('')}</div>
  </div>
</section>

<section class="job" id="job">
  <div class="set">
    <a class="pass" href="#move">${t('Skip the story', 'Lewati cerita')}</a>
    <div class="say one"><h2>${t('Start with one number', 'Mulai dari satu nomor')}</h2><p>${t('Paste a DOI, arXiv ID, ISBN or PMID.', 'Tempel DOI, arXiv ID, ISBN, atau PMID.')}</p></div>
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
      ${platforms.map(([id, name, text, href, label]) => `<div class="plat">${live(id)}<h3>${name}</h3><p>${text}</p><a href="${href}">${label}<span class="sr"> ${name}</span></a></div>`).join('\n      ')}
    </div></div>
  </div>
</section>

<section class="band" id="move">
  <h2 data-r>${t('Switch from <mark>Mendeley or Zotero</mark>', 'Pindah dari <mark>Mendeley atau Zotero</mark>')}</h2>
  <div class="pair moving">
    <fieldset class="old"><legend>${t('I use', 'Saya memakai')}</legend>
      ${Object.keys(moves).map((name, i) => `<input type="radio" name="old" id="o${i}"${i ? '' : ' checked'}><label for="o${i}">${name}</label>`).join('')}
      ${Object.values(moves).map((steps) => `<ol>${steps.map(([a, b]) => `<li><b>${a}</b><p>${b}</p></li>`).join('')}</ol>`).join('\n      ')}
      <p class="small">${t('Notes written inside the old app may not be part of the export. Keep the old library until you have checked the new one.', 'Catatan di aplikasi lama belum tentu ikut terekspor. Simpan pustaka lama sampai Anda selesai memeriksa yang baru.')} <a href="${BASE}/${t('mendeley-alternative', 'id/alternatif-mendeley')}">${t('Moving from Mendeley, in detail', 'Selengkapnya tentang pindah dari Mendeley')}</a></p>
    </fieldset>
    <div class="haul" aria-hidden="true">
      <div class="from"><p>${t('Old library', 'Pustaka lama')}</p><ul>${'<li></li>'.repeat(5)}</ul></div>
      <p class="file">${t('library.bib', 'pustaka.bib')}</p>
      <div class="to"><p><img src="${asset('symbol.svg')}" alt="" width="24" height="24">Sitasia</p><ul>${[['Attention Is All You Need', 'Vaswani 2017'], ['Deep learning', 'LeCun 2015'], ['Random Forests', 'Breiman 2001'], ['The PRISMA 2020 statement', 'Page 2021'], ['Long Short-Term Memory', 'Hochreiter 1997']].map(([a, b]) => `<li><b>${a}</b><span>${b}</span></li>`).join('')}</ul></div>
    </div>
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

<section class="band trust" id="faq">
  <div>
    <h2 data-r>${t('Before you <mark>install it</mark>', 'Sebelum Anda <mark>memasangnya</mark>')}</h2>
    <div class="faq" data-r>${faq.map(([q, a]) => `<details><summary>${q}</summary><div><p>${a}</p></div></details>`).join('\n      ')}</div>
  </div>
  <div>
    <figure class="letter" data-r>
      <blockquote><p>${t('Research references scatter easily: some in PDF folders, some in links, some in documents. Sitasia gathers them in one place. <mark>I made it as an open-source option</mark> alongside Mendeley and Zotero.', 'Referensi penelitian mudah tercecer: sebagian di folder PDF, sebagian di tautan, sebagian di dokumen. Sitasia mengumpulkannya di satu tempat. <mark>Saya membuatnya sebagai pilihan sumber terbuka</mark> selain Mendeley dan Zotero.')}</p></blockquote>
      <figcaption><b>Yudha Islami Sulistya</b><span>${t('Lecturer at Telkom University and software engineer. Designed and wrote Sitasia.', 'Dosen Telkom University dan software engineer. Merancang dan menulis Sitasia.')}</span><a href="${SITE}${t('', '/id')}/proyek/sitasia">${t('From the project page', 'Dari halaman proyeknya')}</a></figcaption>
    </figure>
    <div class="fresh" data-r><h3>${t('New in version 0.5', 'Yang baru di versi 0.5')}</h3><p>${t('Released on 27 December 2026', 'Dirilis 27 Desember 2026')}</p>
      <ul>${fresh.map(([v, text]) => `<li><span>${v}</span>${text}</li>`).join('')}</ul><a href="${REPO}/releases">${t('All releases', 'Semua rilis')}</a></div>
  </div>
</section>

<section class="band download" id="download">
  <div class="split" data-r><h2>${t('Download Sitasia', 'Unduh Sitasia')}</h2><p>${t(`Version ${VERSION}. Free, under the MIT licence.`, `Versi ${VERSION}. Gratis, berlisensi MIT.`)}</p></div>
  <p class="phone" hidden data-send="${t('Send the link to my computer', 'Kirim tautan ke komputer')}" data-short="${t('Send link', 'Kirim tautan')}" data-copied="${t('Link copied', 'Tautan disalin')}"><span>${t('Sitasia runs on computers. Open this page there to install it.', 'Sitasia dipasang di komputer. Buka halaman ini di sana untuk memasangnya.')}</span><button class="button" type="button"></button></p>
  <ul class="systems">${systems.map(([id, name, need, files, anchor], n) => `
    <li data-os="${id}" data-r style="--i:${n}"><h3>${live(id)}<span>${name}</span></h3><p>${need}</p>${files.map(([label, file, count], i) => `<a class="${i ? 'second' : 'button'}" href="${FILES}/${file}" data-count="${count}">${label}</a>`).join('')}<a class="how" href="${guide}#${anchor}">${t(`How to install on ${name}`, `Cara memasang di ${name}`)}</a></li>`).join('')}
  </ul>
  <details class="first" id="first" open data-r><summary>${t('The first time you open it', 'Saat pertama kali dibuka')}</summary>
    <fieldset><legend class="sr">${t('Your system', 'Sistem Anda')}</legend>
      <p class="begun" role="status" data-text="${t('The download has started. When it is done, follow these steps.', 'Unduhan dimulai. Kalau sudah selesai, ikuti langkah ini.')}"></p>
      ${launch.map(([id, name], i) => `<input type="radio" name="first" id="f-${id}"${i ? '' : ' checked'}><label for="f-${id}">${icon(id)}${name}</label>`).join('')}
      ${launch.map(([id, , body]) => `<div class="steps ${id}">${body}</div>`).join('\n      ')}
      <p class="tiny">${t('Drawings, not screenshots. The wording can differ between versions of Windows and macOS.', 'Gambar ilustrasi, bukan tangkapan layar. Tulisannya bisa berbeda di tiap versi Windows dan macOS.')}</p>
    </fieldset>
  </details>
  <p class="counted">${t('This page counts how often each file is clicked per day. It does not store who clicked.', 'Halaman ini menghitung berapa kali tiap berkas diklik per hari. Siapa yang mengeklik tidak disimpan.')}</p>
  <div class="server"><div><h3>${live('server')}${t('For a lab or campus', 'Untuk lab atau kampus')}</h3><p>${t('Run Sitasia as a web app on your own server, with accounts and shared group libraries.', 'Jalankan Sitasia sebagai aplikasi web di server sendiri, lengkap dengan akun dan pustaka grup.')}</p></div><a class="second" href="${dockerGuide}">${t('Set up with Docker', 'Pasang dengan Docker')}</a></div>
</section>

<footer class="band">
  <p class="logo"><img src="${asset('symbol.svg')}" alt="" width="36" height="36">Sitasia</p>
  <p>${t('Made by', 'Dibuat oleh')} <a href="${SITE}">Yudha Islami Sulistya</a>. ${t('The code is open on', 'Kodenya terbuka di')} <a href="${REPO}">GitHub</a>. ${t('Found a problem?', 'Menemukan masalah?')} <a href="${REPO}/issues">${t('Report it', 'Laporkan')}</a>.</p>
  <p>${t('Guides:', 'Panduan:')} <a href="${BASE}/${t('cite-in-word', 'id/sitasi-di-word')}">${t('Cite in Word', 'Sitasi di Word')}</a>, <a href="${BASE}/${t('mendeley-alternative', 'id/alternatif-mendeley')}">${t('Mendeley alternative', 'Alternatif Mendeley')}</a>${lang === 'id' ? `, <a href="${BASE}/id/cara-sitasi-dkk">Cara sitasi dengan dkk.</a>` : ''}</p>
  <p class="small">${t('Screenshots show demo data. They include', 'Tangkapan layar memakai data contoh, termasuk artikel')} <a href="https://doi.org/10.1038/sdata.2016.18">Wilkinson ${t('et al.', 'dkk.')} (2016)</a>, CC BY 4.0. ${t('The citation examples also use', 'Contoh sitasi juga memakai')} <a href="https://doi.org/10.1371/journal.pcbi.1003285">Sandve ${t('et al.', 'dkk.')} (2013)</a> ${t('and', 'dan')} <a href="https://doi.org/10.33096/ilkom.v15i1.1532.124-131">Itsnaini ${t('et al.', 'dkk.')} (2023)</a>. ${t('The citation network comes from', 'Jaringan sitasi berasal dari')} <a href="https://openalex.org">OpenAlex</a>.</p>
</footer>
<dialog class="cinema" aria-label="${t('Demo video', 'Video demo')}"><button type="button">${t('Close', 'Tutup')}</button>
  <video controls muted playsinline preload="none" width="1280" height="800" data-poster="${asset(`demo-${lang}.webp`)}"><source src="${asset(`demo-${lang}.mp4`)}" type="video/mp4"><source src="${asset(`demo-${lang}.webm`)}" type="video/webm"></video>
  <ol>${chapters.map(([at, text]) => `<li><button type="button" data-at="${at}">${text}</button></li>`).join('')}</ol>
  <p>${t(`Recorded in Sitasia ${VERSION}, without sound. Loading times are cut.`, `Direkam di Sitasia ${VERSION}, tanpa suara. Waktu memuat dipotong.`)}</p></dialog>
<dialog class="look" aria-label="${t('Screenshot', 'Tangkapan layar')}"><button type="button">${t('Close', 'Tutup')}</button><img alt="" src="data:,"></dialog>
</body>
</html>
`
  return [html, { t, lang, film, setup, keys, guide, compare, moves, sprite, icon, asset, asked, clip, head, reel, BASE, SITE, REPO, VERSION, manifest, maker, sources }]
}

mkdirSync(new URL('id/', out))
const today = new Date().toISOString().slice(0, 10)
const map = [[{ en: BASE, id: `${BASE}/id` }]]
for (const lang of ['en', 'id']) {
  const [html, parts] = page(lang)
  writeFileSync(new URL(`${lang}.html`, out), html)
  for (const { here, html } of articles(parts)) writeFileSync(new URL(`${here[lang].slice(BASE.length + 1)}.html`, out), html)
}
for (const here of Object.values(addresses(BASE))) map.push([here])
writeFileSync(new URL('sitemap.xml', out), `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
${map.flatMap(([here]) => Object.values(here).map((path) => `<url><loc>${SITE}${path}</loc><lastmod>${today}</lastmod>${here.en && here.id ? Object.entries(here).map(([l, p]) => `<xhtml:link rel="alternate" hreflang="${l}" href="${SITE}${p}"/>`).join('') : ''}</url>`)).join('\n')}
</urlset>
`)
