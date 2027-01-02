// The guides next to the landing page. Each one answers a question people search for.
export const addresses = (base) => ({
  word: { en: `${base}/cite-in-word`, id: `${base}/id/sitasi-di-word` },
  mendeley: { en: `${base}/mendeley-alternative`, id: `${base}/id/alternatif-mendeley` },
  dkk: { id: `${base}/id/cara-sitasi-dkk` },
})

export function articles(parts) {
  const { t, lang, film, setup, keys, guide, compare, moves, sprite, icon, asset, asked, clip, head, reel, BASE, SITE, REPO, VERSION, manifest, maker, sources } = parts
  const at = addresses(BASE), home = `${BASE}${t('', '/id')}`
  const names = { word: t('Cite in Word', 'Sitasi di Word'), mendeley: t('Mendeley alternative', 'Alternatif Mendeley'), dkk: 'Cara sitasi dengan dkk.' }
  const figure = (name, alt, w, h, note) => `<figure><img src="${asset(name)}" alt="${alt}" width="${w}" height="${h}" loading="lazy" decoding="async"><figcaption>${note}</figcaption></figure>`
  const questions = (list) => `<div class="faq">${list.map(([q, a]) => `<details><summary>${q}</summary><div><p>${a}</p></div></details>`).join('')}</div>`

  const wordFilm = film('word', t('The Sitasia panel beside a document, from the first search to a new citation style', 'Panel Sitasia di samping dokumen, dari pencarian pertama sampai ganti gaya sitasi'), [
    [t('Search', 'Cari'), t('Title, author or DOI', 'Judul, penulis, atau DOI')],
    [t('Insert', 'Sisipkan'), t('One paper or several', 'Satu paper atau beberapa')],
    [t('Reference list', 'Daftar pustaka'), t('From the papers you cited', 'Dari paper yang Anda kutip')],
    [t('New style', 'Ganti gaya'), t('The whole document follows', 'Seluruh dokumen ikut')],
  ], t(`The real add-in panel of Sitasia ${VERSION}, filmed beside a sample document instead of inside Word. Loading times are cut.`, `Panel add-in asli Sitasia ${VERSION}, direkam di samping contoh dokumen, bukan di dalam jendela Word. Waktu memuat dipotong.`))

  const wordFaq = [
    [t('Sitasia Cite does not show up in Word', 'Sitasia Cite tidak muncul di Word'), t('Quit Word completely and open it again. On Windows, check that the folder address in Trusted Add-in Catalogs starts with two backslashes and that Show in Menu is ticked.', 'Tutup Word sepenuhnya, lalu buka lagi. Di Windows, pastikan alamat folder di Trusted Add-in Catalogs diawali dua garis miring terbalik dan Show in Menu sudah dicentang.')],
    [t('The panel opens but finds no papers', 'Panelnya terbuka, tapi papernya tidak ketemu'), t('Open the Sitasia app and leave it running, then click Reconnect. Under Connection, the mode should be Sitasia Desktop (Local Bridge).', 'Buka aplikasi Sitasia dan biarkan menyala, lalu klik Reconnect. Di bagian Connection, modenya harus Sitasia Desktop (Local Bridge).')],
    [t('Do I need to be online?', 'Apakah harus tersambung internet?'), t('Your library and the citations stay on your computer. Word itself loads a small Microsoft script for add-ins, so the panel needs a connection when it opens.', 'Pustaka dan sitasinya tetap di komputer Anda. Word sendiri memuat skrip kecil dari Microsoft untuk add-in, jadi panelnya butuh koneksi saat dibuka.')],
    [t('What happens to my old Mendeley or Zotero citations?', 'Bagaimana sitasi lama dari Mendeley atau Zotero?'), t('They stay in the document, but Sitasia cannot update them. Finish that document with the old app, or insert the citations again.', 'Sitasinya tetap ada di dokumen, tapi tidak bisa diperbarui oleh Sitasia. Selesaikan dokumen itu dengan aplikasi lama, atau sisipkan ulang sitasinya.')],
  ]
  const word = {
    key: 'word',
    title: t('How to cite in Microsoft Word with Sitasia', 'Cara sitasi di Microsoft Word dengan Sitasia'),
    about: t('Connect the free Sitasia add-in to Word on Windows or Mac, insert citations from your own library and build the reference list. With video and screenshots.', 'Hubungkan add-in gratis Sitasia ke Word di Windows atau Mac, sisipkan sitasi dari pustaka sendiri, dan susun daftar pustaka otomatis. Ada video dan tangkapan layar.'),
    lead: t('Connect it once. After that you search, cite and build the reference list in a panel next to your text.', 'Cukup hubungkan sekali. Setelah itu, mencari, menyitasi, dan menyusun daftar pustaka dilakukan di panel sebelah tulisan Anda.'),
    faq: wordFaq,
    ld: [clip(lang, 'word', t('Cite in Word with Sitasia', 'Sitasi di Word dengan Sitasia'), t('Search, insert citations, build the reference list and change the style.', 'Cari, sisipkan sitasi, susun daftar pustaka, dan ganti gayanya.'), reel.word.len)],
    body: `
  <div class="full">${wordFilm}</div>
  <h2>${t('Connect Word', 'Hubungkan Word')}</h2>
  <p>${t(`Install <a href="${home}#download">Sitasia</a> first and add a few papers. Then follow the steps for your system.`, `Pasang <a href="${home}#download">Sitasia</a> dulu dan isi beberapa paper. Setelah itu ikuti langkah untuk sistem Anda.`)}</p>
  ${figure('setup-plugins.webp', t('The Plugins settings in Sitasia', 'Pengaturan Plugins di Sitasia'), 1336, 680, t('Settings, then Plugins, in Sitasia', 'Settings, lalu Plugins, di Sitasia'))}
  ${setup.map(([id, name, steps]) => `<h3>${id === 'web' ? '' : icon(id)}${name}</h3><ol>${steps.map((x) => `<li>${x}</li>`).join('')}</ol>`).join('\n  ')}
  <p class="links">${manifest}<a href="${guide}#microsoft-word">${t('The same steps on GitHub', 'Langkah yang sama di GitHub')}</a></p>
  ${figure('panel-start.webp', t('The Sitasia panel, connected to the desktop app', 'Panel Sitasia yang tersambung ke aplikasi desktop'), 900, 549, t('A green dot and “Desktop” mean you are connected', 'Titik hijau dan tulisan “Desktop” berarti sudah tersambung'))}
  <h2>${t('Insert a citation', 'Sisipkan sitasi')}</h2>
  <ol><li>${t('Put the cursor where the citation belongs.', 'Taruh kursor di tempat sitasinya.')}</li><li>${t('In the panel, search by title, author or DOI.', 'Di panel, cari berdasarkan judul, penulis, atau DOI.')}</li><li>${t('Tick the paper. Tick more than one to put them in the same citation.', 'Centang papernya. Centang lebih dari satu kalau ingin digabung dalam satu sitasi.')}</li><li>${t('Add a page number if you quote, then click <b>Insert Citation</b>.', 'Isi nomor halaman kalau mengutip langsung, lalu klik <b>Insert Citation</b>.')}</li></ol>
  ${figure('panel-many.webp', t('Two papers selected, one with page number 943', 'Dua paper terpilih, salah satunya dengan nomor halaman 943'), 900, 611, t('This selection becomes (Open Science Collaboration, 2015, p. 943; Piwowar et al., 2018)', 'Pilihan ini menjadi (Open Science Collaboration, 2015, p. 943; Piwowar et al., 2018)'))}
  <h2>${t('Build the reference list', 'Susun daftar pustaka')}</h2>
  <p>${t('Put the cursor at the end of the document and click <b>Insert / Update Bibliography</b>. The list holds the papers you cited. Click the same button again after adding more.', 'Taruh kursor di akhir dokumen, lalu klik <b>Insert / Update Bibliography</b>. Isinya paper yang Anda kutip. Setelah menambah sitasi, klik tombol yang sama sekali lagi.')}</p>
  ${figure('panel-cited.webp', t('The papers cited in this document', 'Paper yang dikutip di dokumen ini'), 900, 611, t('The papers cited in this document', 'Paper yang dikutip di dokumen ini'))}
  <h2>${t('Change the style later', 'Ganti gayanya kapan saja')}</h2>
  <p>${t('Open <b>Citation Settings</b>, search for a style and click <b>Apply &amp; Update Document Citations</b>. Every citation and the reference list are written again. The title above the list can be changed in the same place.', `Buka <b>Citation Settings</b>, cari gayanya, lalu klik <b>Apply &amp; Update Document Citations</b>. Semua sitasi dan daftar pustaka ditulis ulang. Judul daftarnya, misalnya “Daftar Pustaka”, diatur di tempat yang sama. Untuk skripsi berbahasa Indonesia, pilih gaya <a href="${at.dkk.id}">dengan dkk.</a>`)}</p>
  ${figure('panel-styles.webp', t('The list of citation styles', 'Daftar gaya sitasi'), 900, 611, t('87 styles are built in', 'Ada 87 gaya bawaan'))}
  <h2>${t('If something does not work', 'Kalau ada yang tidak jalan')}</h2>
  ${questions(wordFaq)}`,
  }

  const rows = compare.map(([name, ours, , theirs]) => [name, ours, theirs])
  const mine = sources.find(([name]) => name === 'Mendeley')[1]
  const mendeleyFaq = [
    [t('Is Sitasia free?', 'Apakah Sitasia gratis?'), t('Yes. There is no paid version, and the code is open under the MIT licence.', 'Ya. Tidak ada versi berbayar, dan kodenya terbuka dengan lisensi MIT.')],
    [t('Can I use both at the same time?', 'Bisa memakai keduanya sekaligus?'), t('Yes. Exporting leaves your Mendeley library as it is, so you can try Sitasia first. Use one of them per document.', 'Bisa. Ekspor tidak mengubah pustaka Mendeley, jadi Anda bisa mencoba Sitasia dulu. Pakai salah satu saja untuk tiap dokumen.')],
    [t('Will my highlights come along?', 'Apakah sorotan saya ikut?'), t('Not for certain. Highlights saved inside the PDF file stay in that file. Notes kept only in Mendeley may not be part of the export.', 'Belum tentu. Sorotan yang tersimpan di berkas PDF tetap ada di berkas itu. Catatan yang hanya ada di Mendeley bisa saja tidak ikut terekspor.')],
  ]
  const mendeley = {
    key: 'mendeley',
    title: t('A free, open-source alternative to Mendeley', 'Alternatif Mendeley yang gratis dan sumber terbuka'),
    about: t('How Sitasia compares with Mendeley on price, storage, Word and sync, who should switch, and how to move your library with a BibTeX file.', 'Perbandingan Sitasia dan Mendeley soal harga, penyimpanan, Word, dan sinkronisasi, siapa yang cocok pindah, dan cara memindahkan pustaka lewat BibTeX.'),
    lead: t('Sitasia keeps your library on your own computer. Mendeley keeps it in the cloud. That one difference decides most of the rest.', 'Sitasia menyimpan pustaka di komputer Anda sendiri. Mendeley menyimpannya di cloud. Dari satu perbedaan itu, sebagian besar perbedaan lain mengikuti.'),
    faq: mendeleyFaq,
    ld: [],
    body: `
  <h2>${t('Side by side', 'Perbandingan')}</h2>
  <div class="roll"><table><thead><tr><td></td><th scope="col">Sitasia</th><th scope="col">Mendeley</th></tr></thead><tbody>${rows.map(([a, b, c]) => `<tr><th scope="row">${a}</th><td>${b}</td><td>${c}</td></tr>`).join('')}</tbody></table></div>
  <p class="note">${t('Checked on 2 January 2027 with Mendeley’s own pages:', 'Diperiksa 2 Januari 2027 dari halaman Mendeley:')} ${mine.map(([href, label]) => `<a href="${href}">${label}</a>`).join(', ')}. ${t('This page is written by the maker of Sitasia. Mendeley belongs to Elsevier.', 'Halaman ini ditulis oleh pembuat Sitasia. Mendeley adalah milik Elsevier.')}</p>
  <h2>${t('Sitasia fits if you', 'Sitasia cocok kalau Anda')}</h2>
  <ul><li>${t('want your papers and PDFs on your own disk, also without internet', 'ingin paper dan PDF tersimpan di komputer sendiri, termasuk saat tanpa internet')}</li><li>${t('have more PDFs than free cloud storage allows', 'punya PDF lebih banyak daripada jatah penyimpanan gratis di cloud')}</li><li>${t('write in LibreOffice, or in Google Docs with a server of your own', 'menulis di LibreOffice, atau di Google Docs dengan server sendiri')}</li><li>${t('need screening and a PRISMA diagram for a systematic review', 'butuh seleksi paper dan diagram PRISMA untuk tinjauan sistematis')}</li>${lang === 'id' ? `<li>menulis skripsi atau tesis dengan gaya <a href="${at.dkk.id}">dkk.</a></li>` : ''}</ul>
  <h2>${t('Stay with Mendeley if you', 'Tetap di Mendeley kalau Anda')}</h2>
  <ul><li>${t(`need the same library on several computers without setting anything up. Sitasia syncs through your own server, and that can still fail in version ${VERSION}`, `butuh pustaka yang sama di beberapa komputer tanpa mengatur apa pun. Sinkronisasi Sitasia lewat server sendiri, dan di versi ${VERSION} masih bisa gagal`)}</li><li>${t('are halfway through a document that already has Mendeley citations. Sitasia cannot update those', 'sedang di tengah dokumen yang sudah berisi sitasi Mendeley. Sitasia tidak bisa memperbaruinya')}</li><li>${t('want an app from a large company with a support desk', 'ingin aplikasi dari perusahaan besar dengan layanan bantuan')}</li></ul>
  <h2>${t('Move your library', 'Pindahkan pustaka Anda')}</h2>
  <ol>${moves.Mendeley.map(([a, b]) => `<li><b>${a}.</b> ${b}</li>`).join('')}<li><b>${t('Check before you delete', 'Periksa sebelum menghapus')}.</b> ${t('Compare the number of papers and open a few PDFs. Keep the Mendeley library until you are sure.', 'Cocokkan jumlah papernya dan buka beberapa PDF. Simpan pustaka Mendeley sampai Anda yakin.')}</li></ol>
  <p class="links"><a href="${REPO}/blob/main/docs/MIGRATION.md">${t('The migration guide on GitHub', 'Panduan migrasi di GitHub (bahasa Inggris)')}</a></p>
  <h2>${t('Then cite in Word', 'Lalu sitasi di Word')}</h2>
  <p>${t('The panel sits beside your document, much like Mendeley Cite.', 'Panelnya berada di samping dokumen, mirip Mendeley Cite.')} <a href="${at.word[lang]}">${t('See how to connect it', 'Lihat cara menghubungkannya')}</a>.</p>
  ${figure(`word-${lang}.webp`, t('The Sitasia panel beside a sample document', 'Panel Sitasia di samping contoh dokumen'), 1280, 800, t('The Sitasia panel beside a sample document', 'Panel Sitasia di samping contoh dokumen'))}
  <h2>${t('Questions', 'Pertanyaan')}</h2>
  ${questions(mendeleyFaq)}`,
  }

  // The examples were written by Sitasia's own citation engine.
  const dkkFaq = [
    ['Pakai dkk. atau et al.?', 'Ikuti pedoman kampus atau jurnal Anda. Kalau pedomannya tidak menyebutkan, dkk. lazim untuk naskah berbahasa Indonesia dan et al. untuk naskah berbahasa Inggris. Pilih satu dan pakai di seluruh naskah.'],
    ['Apakah dkk. ditulis miring?', 'Dkk. adalah singkatan bahasa Indonesia, jadi tidak perlu dimiringkan. Et al. berasal dari bahasa Latin: sebagian gaya memiringkannya, tetapi APA tidak.'],
    ['Apakah dkk. dipakai untuk dua penulis?', 'Tidak. Untuk dua penulis, tulis kedua namanya: (Hochreiter dan Schmidhuber, 1997).'],
    ['Apakah di daftar pustaka juga memakai dkk.?', 'Tergantung gayanya. Gaya Indonesia di Sitasia menulis semua nama sampai sepuluh penulis. Kalau lebih, ditulis sepuluh nama pertama lalu dkk.'],
  ]
  const dkk = {
    key: 'dkk',
    title: 'Cara menulis sitasi dengan dkk. yang benar',
    about: 'Kapan memakai dkk., contoh sitasi untuk satu, dua, dan tiga penulis atau lebih, bedanya dengan et al., dan cara membuatnya otomatis di Word.',
    lead: 'Untuk tiga penulis atau lebih, tulis nama belakang penulis pertama, lalu dkk. dan tahunnya: <mark>(Wilkinson dkk., 2016)</mark>.',
    faq: dkkFaq,
    ld: [],
    body: `
  <h2>Contoh menurut jumlah penulis</h2>
  <div class="roll"><table><thead><tr><td></td><th scope="col">Gaya Indonesia</th><th scope="col">APA</th></tr></thead><tbody>
    <tr><th scope="row">Satu penulis</th><td>(Breiman, 2001)</td><td>(Breiman, 2001)</td></tr>
    <tr><th scope="row">Dua penulis</th><td>(Hochreiter <mark>dan</mark> Schmidhuber, 1997)</td><td>(Hochreiter &amp; Schmidhuber, 1997)</td></tr>
    <tr><th scope="row">Tiga penulis atau lebih</th><td>(Wilkinson <mark>dkk.</mark>, 2016)</td><td>(Wilkinson et al., 2016)</td></tr>
    <tr><th scope="row">Dua sumber sekaligus</th><td>(Wilkinson <mark>dkk.</mark>, 2016; Piwowar <mark>dkk.</mark>, 2018)</td><td>(Piwowar et al., 2018; Wilkinson et al., 2016)</td></tr></tbody></table></div>
  <p class="note">Pedoman tiap kampus bisa berbeda, misalnya soal jumlah penulis atau tanda bacanya. Kalau berbeda dengan halaman ini, ikuti pedoman kampus Anda.</p>
  <h2>Titik dan komanya</h2>
  <ul><li>Dkk. adalah singkatan dari <b>dan kawan-kawan</b>. Titiknya satu, di akhir: <b>dkk.</b>, bukan “dkk” atau “d.k.k.”. Kaidah untuk singkatan tiga huruf atau lebih ini ada di <a href="https://id.wikisource.org/wiki/Pedoman_Umum_Ejaan_Bahasa_Indonesia_(2015)">PUEBI</a>, dan dkk. termasuk contohnya.</li><li>Sebelum tahun tetap ada koma: (Wilkinson dkk., 2016).</li><li>Kalau nama penulis menjadi bagian kalimat, cukup tahunnya yang di dalam kurung: Wilkinson dkk. (2016) menyebutkan bahwa …</li></ul>
  <h2>Di daftar pustaka</h2>
  <p>Ini hasil gaya “Indonesia Author-Date” di Sitasia untuk artikel dengan dua penulis, lalu untuk artikel dengan lebih dari sepuluh penulis:</p>
  <div class="sheet-of"><p class="entry">Hochreiter, S., <mark>dan</mark> J. Schmidhuber. (1997). Long Short-Term Memory. <i>Neural Computation</i>, 9(8), <mark>hal.</mark> 1735–1780. https://doi.org/10.1162/neco.1997.9.8.1735.</p><p class="entry">Wilkinson, M. D., M. Dumontier, I. J. Aalbersberg, G. Appleton, M. Axton, A. Baak, N. Blomberg, J.-W. Boiten, L. B. da Silva Santos, P. E. Bourne, <mark>dkk.</mark> (2016). The FAIR Guiding Principles for scientific data management and stewardship. <i>Scientific Data</i>, 3(1). https://doi.org/10.1038/sdata.2016.18.</p></div>
  <p>Gaya ini menyingkat halaman menjadi <b>hal.</b>, sedangkan contoh di PUEBI memakai <b>hlm.</b> Kalau kampus Anda meminta hlm., unggah berkas CSL yang sesuai di Sitasia.</p>
  <h2>Buat otomatis di Word</h2>
  <ol><li>Pasang <a href="${home}#download">Sitasia</a> dan <a href="${at.word.id}">hubungkan ke Word</a>.</li><li>Di panel Sitasia Cite, buka <b>Citation Settings</b>.</li><li>Ketik <b>dkk</b>, lalu pilih <b>Indonesia Author-Date (Skripsi/Tesis — dkk.)</b>.</li><li>Klik <b>Apply &amp; Update Document Citations</b>. Sitasi yang sudah ada ikut berubah.</li></ol>
  <div class="full">${wordFilm}</div>
  <h2>Yang sering keliru</h2>
  <div class="roll"><table><thead><tr><th scope="col">Keliru</th><th scope="col">Seharusnya</th></tr></thead><tbody><tr><td>(Wilkinson dkk, 2016)</td><td>(Wilkinson dkk., 2016)</td></tr><tr><td>(Wilkinson, dkk., 2016)</td><td>(Wilkinson dkk., 2016)</td></tr><tr><td>(Hochreiter dkk., 1997)</td><td>(Hochreiter dan Schmidhuber, 1997)</td></tr><tr><td>Bab 1 memakai et al., bab 2 memakai dkk.</td><td>Satu bentuk di seluruh naskah</td></tr></tbody></table></div>
  <h2>Pertanyaan</h2>
  ${questions(dkkFaq)}`,
  }

  return [word, mendeley, lang === 'id' && dkk].filter(Boolean).map(({ key, title, about, lead, faq, ld, body }) => {
    const here = at[key], url = SITE + here[lang], other = lang === 'id' ? 'en' : 'id'
    const more = Object.keys(at).filter((k) => k !== key && at[k][lang])
    return {
      here,
      html: `${head({ lang, title: `${title} | Sitasia`, about, here, script: 'article.js', type: 'article', ld: [
        { '@type': 'Article', headline: title, description: about, inLanguage: lang, url, mainEntityOfPage: url, datePublished: '2027-01-02', dateModified: '2027-01-02', author: maker, image: `${SITE}${asset(`share-${lang}.jpg`)}`, about: { '@id': `${SITE}${BASE}#app` } },
        { '@type': 'BreadcrumbList', itemListElement: [['Sitasia', SITE + home], [names[key], url]].map(([name, item], i) => ({ '@type': 'ListItem', position: i + 1, name, item })) },
        ...ld,
        asked(faq),
      ] })}<body class="guide">
${sprite}
<a class="skip" href="#main">${t('Skip to content', 'Langsung ke isi')}</a>
<div class="hero band">
  <header><a class="logo" href="${home}"><img src="${asset('symbol.svg')}" alt="" width="36" height="36">Sitasia</a>
    <nav aria-label="${t('Main', 'Utama')}"><a class="button" href="${home}#download">${t('Download', 'Unduh')}</a>${here[other] ? `<a href="${here[other]}" lang="${other}" hreflang="${other}">${t('Bahasa Indonesia', 'English')}</a>` : ''}</nav></header>
  <div class="top"><h1>${title}</h1><p>${lead}</p></div>
</div>
<main class="prose" id="main">${body}
</main>
<section class="band next"><div><h2>${t('Try it with your own papers', 'Coba dengan paper Anda sendiri')}</h2><p>${t('Free for Windows, macOS and Linux. No account needed.', 'Gratis untuk Windows, macOS, dan Linux. Tanpa akun.')}</p><p class="links"><a class="button" href="${home}#download">${t('Download Sitasia', 'Unduh Sitasia')}</a><a href="${home}">${t('See everything it does', 'Lihat semua fiturnya')}</a></p></div>
  <nav aria-label="${t('More guides', 'Panduan lain')}"><h3>${t('More guides', 'Panduan lain')}</h3>${more.map((k) => `<a href="${at[k][lang]}">${names[k]}</a>`).join('')}</nav></section>
<footer class="band"><p>${t('Made by', 'Dibuat oleh')} <a href="${SITE}">Yudha Islami Sulistya</a>. ${t('The code is open on', 'Kodenya terbuka di')} <a href="${REPO}">GitHub</a>. ${t('Found a mistake on this page?', 'Ada yang keliru di halaman ini?')} <a href="${REPO}/issues">${t('Report it', 'Laporkan')}</a>.</p></footer>
</body>
</html>
`,
    }
  })
}
