// The page works without this file: it adds motion and points the main button at the visitor's system.
import { start } from './story.js'
import { work } from './job.js'

const agent = navigator.userAgent
const system = /Android|iPhone|iPad/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1) ? ''
  : /Windows/.test(agent) ? 'windows' : /Mac/.test(agent) ? 'mac' : /Linux|X11/.test(agent) ? 'linux' : ''
const card = system && document.querySelector(`[data-os="${system}"]`)
if (card) {
  card.parentElement.prepend(card)
  const get = document.getElementById('get')
  get.textContent = `${get.dataset.for} ${card.querySelector('h3').textContent}`
  get.prepend(card.querySelector('.icon').cloneNode(true))
}

// The first highlight waits for the page to arrive; the next ones follow the click.
const sheet = document.querySelector('.sheet')
sheet.addEventListener('change', () => sheet.style.setProperty('--wait', '.05s'), { once: true })

if (!matchMedia('(prefers-reduced-motion: reduce)').matches && 'IntersectionObserver' in window && 'roundRect' in CanvasRenderingContext2D.prototype) {
  start()
  work()
  document.documentElement.classList.add('motion')
  const seen = new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.isIntersecting) { entry.target.classList.add('in'); seen.unobserve(entry.target) }
  }, { rootMargin: '100000px 0px -12% 0px' })
  for (const el of document.querySelectorAll('[data-r]')) seen.observe(el)
}
