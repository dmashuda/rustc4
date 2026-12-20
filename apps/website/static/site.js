const one = selector => document.querySelector(selector);
const root = document.documentElement;
one('#theme').onclick = () => {
  root.dataset.theme = getComputedStyle(root).colorScheme === 'dark' ? 'light' : 'dark';
  try { localStorage.theme = root.dataset.theme; } catch {}
};

const dialog = one('dialog');
const query = one('dialog input');
const results = one('dialog div');
let pages;
function search() {
  results.replaceChildren();
  const term = query.value.trim().toLowerCase();
  for (const page of pages) {
    const pos = page.text.toLowerCase().indexOf(term);
    if (pos < 0 && !page.title.toLowerCase().includes(term)) continue;
    const link = document.createElement('a');
    link.href = page.url;
    link.textContent = page.title;
    const excerpt = document.createElement('p');
    excerpt.textContent = page.text.slice(Math.max(0, pos - 55), pos + 100);
    link.append(excerpt);
    results.append(link);
  }
  if (!results.children.length) results.textContent = 'No matching guides.';
}
one('#search').onclick = async () => {
  dialog.showModal();
  try {
    pages ??= await fetch(dialog.dataset.index).then(response => response.json());
    query.oninput = search;
    search();
  } catch {
    results.textContent = 'Could not load search. Reload the page to try again.';
  }
};
document.addEventListener('keydown', event => {
  if (event.key === '/' && !dialog.open && !one('select:focus')) {
    event.preventDefault();
    one('#search').click();
  }
});
for (const tab of document.querySelectorAll('[data-svg]')) {
  tab.onclick = () => {
    one('[aria-pressed=true]').ariaPressed = 'false';
    tab.ariaPressed = 'true';
    one('#full').href = one('#diagram').src = tab.dataset.svg;
    one('#diagram').alt = 'Shop · ' + tab.textContent;
  };
}
const review = one('.review video');
if (review && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
  const observer = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    observer.disconnect();
    review.play().catch(() => {}); // Native controls are available if autoplay is blocked.
  }, { threshold: 0.5 });
  observer.observe(review);
}
for (const block of document.querySelectorAll('article pre, .split pre')) {
  const copy = document.createElement('button');
  copy.textContent = 'Copy';
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(block.querySelector('code').textContent);
      copy.textContent = 'Copied';
    } catch {
      copy.textContent = 'Select text to copy';
    }
    setTimeout(() => copy.textContent = 'Copy', 1800);
  };
  block.append(copy);
}

function readDraft(key) {
  try {
    const saved = JSON.parse(localStorage.getItem(key));
    if (Array.isArray(saved) && saved.every(s => typeof s?.name === 'string' && typeof s?.text === 'string')) {
      return saved;
    }
  } catch {
    // Storage may be disabled or contain a damaged draft.
  }
}

async function playground(frame) {
  const select = one('select');
  select.value = new URLSearchParams(location.search).get('example') || 'shop';
  if (!select.value) select.selectedIndex = 0;
  const example = select.value;
  select.onchange = () => location.search = '?example=' + select.value;
  const channel = frame.dataset.channel === 'dev' ? '.dev.' : '.';
  const key = 'rustc4.playground.v1' + channel + example;
  const response = await fetch(select.selectedOptions[0].dataset.bundle);
  if (!response.ok) throw new Error(response.statusText);
  const bundle = await response.json();
  bundle.sources = readDraft(key) ?? bundle.sources;

  let resetting = false;
  frame.editorHost = {
    get sources() { return bundle.sources; },
    save(sources) {
      if (resetting) return;
      bundle.sources = sources;
      try { localStorage.setItem(key, JSON.stringify(sources)); } catch {}
    },
    ready(flush) {
      const reset = one('#reset');
      const download = one('#download');
      reset.disabled = download.disabled = false;
      reset.onclick = () => {
        if (!confirm('Discard your edits to this example?')) return;
        resetting = true;
        try { localStorage.removeItem(key); } catch {}
        location.reload();
      };
      download.onclick = () => {
        flush();
        const link = document.createElement('a');
        link.download = example + '.json';
        link.href = URL.createObjectURL(new Blob([JSON.stringify(bundle)], { type: 'application/json' }));
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
      };
    },
  };
  frame.src = frame.dataset.viewer;
}

const frame = one('iframe[data-viewer]');
if (frame) playground(frame).catch(() => {
  one('[role="alert"]').hidden = false;
  frame.hidden = true;
});
