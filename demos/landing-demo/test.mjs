import assert from 'node:assert/strict';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const origin = process.env.LUMINA_TEST_URL || 'http://127.0.0.1:5183';
const output = fileURLToPath(new URL('.impeccable/review/', import.meta.url));
mkdirSync(output, { recursive: true });
const browser = await chromium.launch();
const errors = [];
const forbidden = [];
try {
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, reducedMotion: 'reduce' });
  await context.route('**/*', (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.includes('/roll')) forbidden.push(url.pathname);
    return url.origin === origin && !url.pathname.includes('/roll') ? route.continue() : route.abort();
  });
  const page = await context.newPage();
  page.on('pageerror', error => errors.push(error.message));
  await page.goto(origin, { waitUntil: 'networkidle' });
  await page.evaluate(() => document.fonts.ready);
  assert.equal(await page.locator('#workflow-mode').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.locator('a[href="#"]').count(), 0);
  await page.screenshot({ path: `${output}desktop.png`, fullPage: true });

  await page.locator('#brief').fill('Make keyboard navigation work in the task chooser.');
  await page.locator('#work-type').selectOption('fix');
  await page.locator('#notebook-mode').click();
  await page.locator('#observations').fill('The current chooser traps focus.');
  await page.locator('#questions').fill('Can Escape return focus to the trigger?');
  await page.locator('#workflow-mode').click();
  await page.locator('#notebook-mode').click();
  assert.equal(await page.locator('#questions').inputValue(), 'Can Escape return focus to the trigger?');
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.screenshot({ path: `${output}desktop-notebook.png`, fullPage: true });
  await page.locator('#use-notes').click();
  assert.equal(await page.locator('#plan-title').innerText(), 'Make keyboard navigation work in the task chooser.');
  assert.match(await page.locator('#plan-steps').innerText(), /Reproduce the rough edge/);
  assert.match(await page.locator('#plan-notes').innerText(), /Escape return focus/);
  assert.equal(await page.evaluate(() => document.activeElement.id), 'plan-heading');
  await page.locator('.step input').first().check();
  assert.equal(await page.locator('#progress').innerText(), '1 of 3 steps checked');
  await page.evaluate(() => { navigator.clipboard.writeText = async text => { window.copiedPlan = text; }; });
  await page.locator('#copy-plan').click();
  assert.match(await page.evaluate(() => window.copiedPlan), /\[x\] Reproduce the rough edge/);
  assert.match(await page.evaluate(() => window.copiedPlan), /The current chooser traps focus/);
  await page.evaluate(() => { navigator.clipboard.writeText = async () => { throw new Error('denied'); }; });
  await page.locator('#copy-plan').click();
  assert.match(await page.locator('#copy-status').innerText(), /Clipboard access is unavailable/);
  await page.locator('#brief').fill('   ');
  await page.locator('button[type="submit"]').click();
  assert.equal(await page.locator('#brief').getAttribute('aria-invalid'), 'true');
  await page.locator('#brief').fill('<img src=x onerror=alert(1)>');
  await page.locator('button[type="submit"]').click();
  assert.equal(await page.locator('#plan-title img').count(), 0);
  assert.equal(await page.locator('#plan-title').innerText(), '<img src=x onerror=alert(1)>');

  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    await page.reload({ waitUntil: 'networkidle' });
    await page.evaluate(() => document.fonts.ready);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), `Overflow at ${width}px`);
    if (width === 390) await page.screenshot({ path: `${output}mobile.png`, fullPage: true });
    await page.locator('#notebook-mode').click();
    assert.ok(await page.locator('#notebook-panel').isVisible());
    assert.equal(await page.evaluate(() => document.activeElement.id), 'notebook-heading');
    assert.ok(await page.locator('#notebook-heading').evaluate(el => el.getBoundingClientRect().top >= 0 && el.getBoundingClientRect().bottom <= innerHeight));
    for (let i = 0; i < 8 && await page.evaluate(() => document.activeElement.id) !== 'notebook-mode'; i++) await page.keyboard.press('Shift+Tab');
    assert.equal(await page.evaluate(() => document.activeElement.id), 'notebook-mode');
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), `Notebook overflow at ${width}px`);
    if (width === 390) {
      await page.evaluate(() => window.scrollTo(0, 0));
      await page.screenshot({ path: `${output}mobile-notebook.png`, fullPage: true });
    }
    await page.locator('#brief').fill('x'.repeat(600));
    await page.locator('#use-notes').click();
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), `Long text overflow at ${width}px`);
  }
  await page.reload({ waitUntil: 'networkidle' });
  await page.keyboard.press('Tab');
  assert.equal(await page.evaluate(() => document.activeElement.className), 'skip-link');
  assert.deepEqual(errors, []);
  assert.deepEqual(forbidden, []);
  console.log('Passed: both modes, notebook retention, three-step plan, checklist, copy success/failure, validation, safe text rendering, keyboard entry, 1440/390/320px layouts; no /roll requests.');
} finally {
  await browser.close();
}
