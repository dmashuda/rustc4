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
    results.textContent = 'Could not load the search index. Please try again.';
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
const frame = one('iframe[data-viewer]');
if (frame) {
  const select = one('select');
  select.value = new URLSearchParams(location.search).get('example') || 'shop';
  if (!select.value) select.selectedIndex = 0;
  frame.src = frame.dataset.viewer + '?example=' + select.value;
  select.onchange = () => location.search = '?example=' + select.value;
  one('#reset').onclick = () => {
    if (confirm('Discard your edits to this example?')) frame.contentWindow.dispatchEvent(new Event('reset-model'));
  };
  one('#download').onclick = () => frame.contentWindow.dispatchEvent(new Event('download-model'));
}
