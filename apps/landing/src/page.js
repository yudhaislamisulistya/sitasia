// The page works without this file: it adds motion, the parts to try, and the bar at the top,
// and it points the main button at the visitor's system.
import { start } from './story.js'
import { work } from './job.js'
import { demos } from './demos.js'
import { films } from './film.js'

const agent = navigator.userAgent
const phone = /Android|iPhone|iPad/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1)
const system = phone ? '' : /Windows/.test(agent) ? 'windows' : /Mac/.test(agent) ? 'mac' : /Linux|X11/.test(agent) ? 'linux' : ''
const card = system && document.querySelector(`[data-os="${system}"]`)
const get = document.getElementById('get')
const bar = document.querySelector('.bar')
if (card) {
  card.parentElement.prepend(card)
  get.textContent = `${get.dataset.for} ${card.querySelector('h3').textContent}`
  get.prepend(card.querySelector('.icon').cloneNode(true))
}

// Sitasia has no phone app, so phones get a way to pass the page on to a computer.
if (phone) {
  const note = document.querySelector('.phone')
  note.hidden = false
  for (const button of [get, bar.querySelector('.button'), note.querySelector('button')]) {
    const text = button === bar.querySelector('.button') ? note.dataset.short : note.dataset.send
    button.textContent = text
    button.addEventListener('click', async (e) => {
      e.preventDefault()
      const url = document.querySelector('link[rel=canonical]').href
      try {
        if (navigator.share) await navigator.share({ title: document.title, url })
        else {
          await navigator.clipboard.writeText(url)
          button.textContent = note.dataset.copied
          setTimeout(() => { button.textContent = text }, 2500)
        }
      } catch (error) {
        if (error.name !== 'AbortError') location.href = `mailto:?subject=${encodeURIComponent(document.title)}&body=${encodeURIComponent(url)}`
      }
    })
  }
}

// The bar arrives when the first buttons have left, and shows how far down the page you are.
new IntersectionObserver(([entry]) => bar.classList.toggle('show', !entry.isIntersecting && entry.boundingClientRect.top < 0)).observe(get.parentElement)
let due = false
const progress = () => {
  due = false
  bar.style.setProperty('--p', Math.min(1, scrollY / (document.documentElement.scrollHeight - innerHeight)).toFixed(4))
}
addEventListener('scroll', () => { if (!due) { due = true; requestAnimationFrame(progress) } }, { passive: true })

// A link that would glide through a whole story goes straight to its target.
document.addEventListener('click', (e) => {
  const link = e.target.closest('a[href^="#"]'), target = link && document.querySelector(link.hash)
  if (!target || e.defaultPrevented || e.ctrlKey || e.metaKey || e.shiftKey) return
  if (Math.abs(target.getBoundingClientRect().top) < innerHeight * 2) return
  e.preventDefault()
  history.pushState(null, '', link.hash)
  target.scrollIntoView({ behavior: 'instant' })
  target.tabIndex = -1
  target.focus({ preventScroll: true })
})

// The steps for the first launch follow the visitor's system, and then the file they download.
const first = document.getElementById('first')
if (system) document.getElementById(`f-${system}`).checked = true
if (phone) first.open = false
if (system === 'mac') document.getElementById('w-mac').checked = true
for (const link of document.querySelectorAll('.systems [data-os] a:not(.how)')) {
  link.addEventListener('click', () => {
    document.getElementById(`f-${link.closest('li').dataset.os}`).checked = true
    first.open = true
    const note = first.querySelector('.begun')
    note.textContent = note.dataset.text
    first.scrollIntoView({ block: 'nearest' })
  })
}
for (const link of document.querySelectorAll('[href="#first"]')) link.addEventListener('click', () => { first.open = true })
for (const button of first.querySelectorAll('.cmd button')) {
  const text = button.textContent
  button.hidden = false
  button.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(button.previousElementSibling.textContent) } catch { return getSelection().selectAllChildren(button.previousElementSibling) }
    button.textContent = button.dataset.done
    setTimeout(() => { button.textContent = text }, 2000)
  })
}

// The first highlight waits for the page to arrive; the next ones follow the click.
const sheet = document.querySelector('.sheet')
sheet.addEventListener('change', () => sheet.style.setProperty('--wait', '.05s'), { once: true })

demos()
films()
if (!matchMedia('(prefers-reduced-motion: reduce)').matches && 'roundRect' in CanvasRenderingContext2D.prototype) {
  start()
  work()
  document.documentElement.classList.add('motion')
  const seen = new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.isIntersecting) { entry.target.classList.add('in'); seen.unobserve(entry.target) }
  }, { rootMargin: '100000px 0px -12% 0px' })
  for (const el of document.querySelectorAll('[data-r], .systems')) seen.observe(el)
}
