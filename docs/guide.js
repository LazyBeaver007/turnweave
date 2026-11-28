const searchButton = document.querySelector('#search-open');
const dialog = document.querySelector('#search-dialog');
const query = document.querySelector('#search-query');
const results = document.querySelector('#search-results');
const count = document.querySelector('#search-count');
const anchors = [...document.querySelectorAll('main section[id]')].map(section => {
  const heading = section.querySelector('h2');
  return {
    id: section.id,
    title: heading.textContent,
    description: section.querySelector('p')?.textContent.trim() ?? '',
    terms: (section.dataset.search ?? '') + ' ' + section.textContent.toLowerCase(),
  };
});

function showResults() {
  const terms = query.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
  const matches = anchors.filter(item => terms.every(term => item.terms.includes(term)));
  const links = matches.map(item => {
    const li = document.createElement('li');
    const link = document.createElement('a');
    link.href = '#' + item.id;
    const title = document.createElement('strong');
    title.textContent = item.title;
    const description = document.createElement('small');
    description.textContent = item.description;
    link.append(title, description);
    li.append(link);
    return li;
  });
  results.replaceChildren(...links);
  count.textContent = matches.length ? matches.length + ' sections' : 'No matching sections. Try “audio”, “tools”, or “install”.';
}

function openSearch() {
  if (dialog.open) return;
  query.value = '';
  showResults();
  dialog.showModal();
  query.focus();
}

if (typeof dialog.showModal === 'function') {
  searchButton.hidden = false;
  searchButton.addEventListener('click', openSearch);
  document.addEventListener('keydown', event => {
    if (event.key === '/' && !dialog.open && !event.ctrlKey && !event.altKey && !event.metaKey
      && !event.target.closest('input, textarea, [contenteditable], select')) {
      event.preventDefault();
      openSearch();
    }
  });
  query.addEventListener('input', showResults);
  query.addEventListener('keydown', event => {
    const first = results.querySelector('a');
    if (event.key === 'Enter' && first) {
      event.preventDefault();
      first.click();
    }
  });
  results.addEventListener('click', event => {
    const link = event.target.closest('a');
    if (!link) return;
    event.preventDefault();
    dialog.close();
    const section = document.querySelector(link.hash);
    const heading = section.querySelector('h2');
    if (location.hash !== link.hash) history.pushState(null, '', link.hash);
    heading.setAttribute('tabindex', '-1');
    section.scrollIntoView();
    heading.focus({ preventScroll: true });
  });
}

const demo = document.querySelector('#demo');
const events = demo.querySelector('.demo-events');
const runButton = demo.querySelector('#demo-run');
const status = demo.querySelector('#demo-status');
const scenes = {
  delegate: [
    ['VOICE', 'Speech session opens and starts replying.', 0],
    ['TOOL', 'Gemini Live calls reason with ID r-12.', 300],
    ['REASON', 'A separate model works on the question.', 420],
    ['VOICE', 'Speech continues while the tool is running.', 400],
    ['TOOL', 'Result r-12 returns to the speech session.', 500],
    ['VOICE', 'The answer is spoken when the session is idle.', 350],
  ],
  interrupt: [
    ['VOICE', 'Speech session begins playing a reply.', 0],
    ['TOOL', 'A reasoning call is still running.', 350],
    ['INPUT', 'The speaker interrupts the reply.', 420],
    ['VOICE', 'The app receives Interrupted and clears queued audio.', 350],
    ['TOOL', 'A cancellation request stops the matched task.', 420],
    ['VOICE', 'The live session remains open for the next turn.', 350],
  ],
};
let replay = 0;

async function play() {
  const current = ++replay;
  const scene = scenes[demo.querySelector('input:checked').value];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  events.replaceChildren();
  runButton.textContent = 'Replay';
  status.textContent = 'Simulation running';
  for (const [actor, message, delay] of scene) {
    if (!reduced && delay) await new Promise(resolve => setTimeout(resolve, delay));
    if (current !== replay) return;
    const li = document.createElement('li');
    const label = document.createElement('strong');
    label.textContent = '[' + actor + ']';
    const detail = document.createElement('span');
    detail.textContent = message;
    li.append(label, detail);
    events.append(li);
  }
  status.textContent = 'Simulation complete';
}

demo.querySelector('.demo-controls').hidden = false;
runButton.addEventListener('click', play);
demo.querySelectorAll('input').forEach(input => input.addEventListener('change', () => {
  replay++;
  events.replaceChildren();
  status.textContent = 'Ready to simulate';
  runButton.textContent = 'Run simulation';
}));

if (navigator.clipboard?.writeText) {
  document.querySelectorAll('main section pre:not(.ascii-diagram)').forEach(pre => {
    const code = pre.querySelector('code');
    if (!code) return;
    const wrapper = document.createElement('div');
    wrapper.className = 'copy-wrap';
    pre.before(wrapper);
    wrapper.append(pre);
    const button = document.createElement('button');
    button.className = 'copy';
    button.type = 'button';
    button.textContent = 'Copy';
    button.setAttribute('aria-label', 'Copy code');
    let reset;
    button.addEventListener('click', async () => {
      clearTimeout(reset);
      try {
        await navigator.clipboard.writeText(code.textContent);
        button.textContent = 'Copied';
      } catch {
        button.textContent = 'Copy failed';
      }
      reset = setTimeout(() => { button.textContent = 'Copy'; }, 1700);
    });
    wrapper.append(button);
  });
}
