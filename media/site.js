'use strict';
document.documentElement.classList.add('js');

const menu = document.querySelector('.menu');
const nav = document.getElementById('primary');
function setMenu(open) {
  nav.classList.toggle('open', open);
  menu.setAttribute('aria-expanded', String(open));
  menu.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
}
menu.addEventListener('click', () => setMenu(!nav.classList.contains('open')));
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) setMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && nav.classList.contains('open')) {
    setMenu(false);
    menu.focus();
  }
});

const carousel = document.querySelector('.carousel');
if (carousel) {
  const count = document.querySelector('.count');
  const buttons = document.querySelectorAll('[data-scroll]');
  const pad = n => String(n).padStart(2, '0');
  function stride() {
    return carousel.children[1].offsetLeft - carousel.children[0].offsetLeft;
  }
  function measure() {
    const start = Math.round(carousel.scrollLeft / stride());
    const end = Math.min(carousel.childElementCount, start + Math.max(1, Math.round(carousel.clientWidth / stride())));
    const range = end === start + 1 ? pad(end) : pad(start + 1) + '–' + pad(end);
    count.textContent = range + ' / ' + pad(carousel.childElementCount);
    buttons[0].disabled = carousel.scrollLeft < 2;
    buttons[1].disabled = carousel.scrollLeft + carousel.clientWidth >= carousel.scrollWidth - 2;
  }
  buttons.forEach(button => button.addEventListener('click', () => {
    const page = Math.max(1, Math.round(carousel.clientWidth / stride()));
    carousel.scrollBy({
      left: stride() * page * Number(button.dataset.scroll),
      behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth'
    });
  }));
  carousel.addEventListener('scroll', measure, { passive: true });
  new ResizeObserver(measure).observe(carousel);
  measure();
}

const filters = document.querySelectorAll('[data-filter]');
for (const button of filters) {
  button.addEventListener('click', () => {
    const value = button.dataset.filter;
    for (const item of document.querySelectorAll('[data-group]')) {
      item.hidden = value !== 'all' && value !== item.dataset.group;
    }
    filters.forEach(b => b.setAttribute('aria-pressed', String(b === button)));
    document.querySelector('#result-count').textContent =
      document.querySelectorAll('[data-group]:not([hidden])').length + ' designs';
  });
}

// Every tile links to the real file so it still works without scripting.
const dialog = document.getElementById('viewer');
const stage = dialog.querySelector('.stage');
const items = [...document.querySelectorAll('a[data-media]')];
const mediaHash = item => '#' + item.dataset.media + '/' + item.dataset.key;
let current;

function clearStage() {
  const film = stage.querySelector('video');
  if (film) {
    film.pause();
    film.removeAttribute('src');
    film.load();
  }
  stage.replaceChildren();
}

function showMedia(item, play) {
  const { media, title, caption } = item.dataset;
  const movie = media === 'clip';
  const label = { clip: 'Gameplay  /  v0.1.38  /  Silent', shot: 'Screenshot  /  v0.1.38', art: 'Concept art  /  Archive' };
  clearStage();
  current = item;
  document.querySelector('#media-title').textContent = title;
  document.querySelector('#media-type').textContent = label[media];
  document.querySelector('#media-description').textContent = caption;
  const element = document.createElement(movie ? 'video' : 'img');
  if (movie) {
    element.controls = true;
    element.playsInline = true;
    element.muted = true;
    element.poster = item.querySelector('img')?.src || 'media/screenshots/vector.webp';
    element.setAttribute('aria-label', title);
  } else {
    element.alt = item.querySelector('img').alt;
  }
  element.addEventListener('error', () => {
    if (!stage.contains(element)) return;
    const link = document.createElement('a');
    link.href = item.href;
    link.textContent = 'Open the original file';
    stage.replaceChildren(link);
  }, { once: true });
  element.src = item.href;
  stage.append(element);
  if (!dialog.open) dialog.showModal();
  dialog.scrollTop = 0;
  if (movie && play) element.play().catch(() => { /* Native controls remain available. */ });
}

function fromLocation() {
  const item = items.find(entry => mediaHash(entry) === location.hash);
  if (item && item !== current) showMedia(item, false);
  if (!item && dialog.open) dialog.close();
}

function step(direction) {
  const group = items.filter(item => item.dataset.media === current.dataset.media && !item.hidden);
  const item = group[(group.indexOf(current) + group.length + direction) % group.length];
  history.replaceState(history.state, '', mediaHash(item));
  showMedia(item, true);
}

if (typeof dialog.showModal === 'function') {
  items.forEach(item => item.addEventListener('click', event => {
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.button !== 0) return;
    event.preventDefault();
    history.pushState({ viewer: true }, '', mediaHash(item));
    showMedia(item, true);
  }));
  dialog.querySelector('[data-close]').addEventListener('click', () => dialog.close());
  dialog.querySelectorAll('[data-step]').forEach(button => {
    button.addEventListener('click', () => step(Number(button.dataset.step)));
  });
  dialog.addEventListener('keydown', event => {
    if (event.target.tagName === 'VIDEO') return;
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      step(event.key === 'ArrowLeft' ? -1 : 1);
    }
  });
  dialog.addEventListener('click', event => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener('close', () => {
    clearStage();
    if (current && mediaHash(current) === location.hash) {
      if (history.state?.viewer) history.back();
      else history.replaceState(null, '', location.pathname + location.search);
    }
    current = undefined;
  });
  window.addEventListener('hashchange', fromLocation);
  fromLocation();
}
