const $ = (id) => document.getElementById(id);
const brief = $('brief');
const templates = {
  feature: [
    ['Define the smallest useful version', 'Name the user, the moment, and one outcome worth building.'],
    ['Make the path tangible', 'Sketch the happy path. Include the empty, error, and success states.'],
    ['Check it with someone who needs it', 'Walk through the idea with a teammate or user. Record what remains unclear.'],
  ],
  fix: [
    ['Reproduce the rough edge', 'Record the steps, expected outcome, and what actually happens.'],
    ['Change the smallest thing that fixes it', 'Follow the cause through the shared path, then check nearby behavior.'],
    ['Verify the fix where it failed', 'Repeat the original steps and cover the case with a regression check.'],
  ],
  research: [
    ['Write the question precisely', 'Separate what you have observed from what you are assuming.'],
    ['Choose a small way to learn', 'Use a conversation, a prototype, or a focused look at the available evidence.'],
    ['Record what changed your mind', 'Summarize the evidence, its limits, and the next decision it supports.'],
  ],
};
let plan = null;

function setMode(mode) {
  const notebook = mode === 'notebook';
  $('desk').dataset.mode = mode;
  $('workflow-mode').setAttribute('aria-pressed', String(!notebook));
  $('notebook-mode').setAttribute('aria-pressed', String(notebook));
  $('workflow-panel').hidden = notebook;
  $('notebook-panel').hidden = !notebook;
  $('mode-hint').textContent = notebook ? 'Observe. Question. Explore.' : 'From intent to next step';
}

function updateProgress() {
  const checked = $('plan-steps').querySelectorAll('input:checked').length;
  $('progress').textContent = `${checked} of 3 steps checked`;
  $('copy-status').textContent = '';
}

function buildPlan({ example = false, focus = true } = {}) {
  if (!brief.value.trim()) {
    $('brief-error').hidden = false;
    brief.setAttribute('aria-invalid', 'true');
    brief.focus();
    return;
  }
  $('brief-error').hidden = true;
  brief.removeAttribute('aria-invalid');
  const kind = $('work-type').value;
  plan = { brief: brief.value.trim(), steps: templates[kind], observations: $('observations').value.trim(), questions: $('questions').value.trim() };
  $('plan-title').textContent = plan.brief;
  $('plan-state').textContent = example ? 'Example plan' : 'Your starting plan';
  $('plan-context').textContent = `A starting checklist: ${$('work-type').selectedOptions[0].text.toLowerCase()}. Review it before acting.`;
  $('plan-steps').replaceChildren(...plan.steps.map(([title, description]) => {
    const label = document.createElement('label');
    label.className = 'step';
    const input = document.createElement('input');
    input.type = 'checkbox';
    const text = document.createElement('span');
    const strong = document.createElement('strong');
    strong.textContent = title;
    const small = document.createElement('small');
    small.textContent = description;
    text.append(strong, small);
    label.append(input, text);
    return label;
  }));
  $('plan-notes').hidden = !plan.observations && !plan.questions;
  $('plan-observations').textContent = plan.observations ? `Observations: ${plan.observations}` : '';
  $('plan-questions').textContent = plan.questions ? `Open questions: ${plan.questions}` : '';
  updateProgress();
  setMode('workflow');
  $('workflow-panel').classList.remove('updated');
  requestAnimationFrame(() => $('workflow-panel').classList.add('updated'));
  if (focus) $('plan-heading').focus();
}

$('workflow-mode').addEventListener('click', () => setMode('workflow'));
$('notebook-mode').addEventListener('click', () => {
  setMode('notebook');
  if (window.matchMedia('(max-width: 700px)').matches) {
    $('notebook-heading').focus({ preventScroll: true });
    $('notebook-heading').scrollIntoView({ block: 'start', behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
  }
});
$('brief-form').addEventListener('submit', (event) => { event.preventDefault(); buildPlan(); });
$('use-notes').addEventListener('click', () => buildPlan());
$('plan-steps').addEventListener('change', updateProgress);
brief.addEventListener('input', () => { $('brief-error').hidden = true; brief.removeAttribute('aria-invalid'); });
$('load-example').addEventListener('click', () => {
  brief.value = 'Help new teammates find their first task without asking in Slack.';
  $('work-type').value = 'feature';
  $('brief-error').hidden = true;
  brief.removeAttribute('aria-invalid');
  brief.focus();
});
$('copy-plan').addEventListener('click', async () => {
  const button = $('copy-plan');
  const checks = [...$('plan-steps').querySelectorAll('input')];
  const lines = [plan.brief, '', ...plan.steps.map(([title, description], i) => `- [${checks[i].checked ? 'x' : ' '}] ${title}: ${description}`)];
  if (plan.observations) lines.push('', `Observations: ${plan.observations}`);
  if (plan.questions) lines.push('', `Open questions: ${plan.questions}`);
  button.disabled = true;
  try {
    await navigator.clipboard.writeText(lines.join('\n'));
    $('copy-status').textContent = 'Plan copied, including your checklist and notes.';
  } catch {
    const selection = window.getSelection();
    const range = document.createRange();
    range.selectNodeContents($('workflow-panel'));
    selection.removeAllRanges();
    selection.addRange(range);
    $('copy-status').textContent = 'Clipboard access is unavailable. The plan is selected; copy it with your browser.';
  } finally {
    button.disabled = false;
  }
});
buildPlan({ example: true, focus: false });
