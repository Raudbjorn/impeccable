import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { encodePng } from '../skill/scripts/lib/png.mjs';
import { createImage, fillRect } from '../skill/scripts/lib/raster.mjs';
import { measureRegions } from '../skill/scripts/comp-spec.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SCRIPT = path.join(ROOT, 'skill', 'scripts', 'generate-image.mjs');

// A plate region big and simple enough that measureRegions accepts it
// without a real illustration on disk.
function makeFixture() {
  const dir = mkdtempSync(path.join(tmpdir(), 'generate-image-score-'));
  const w = 400, h = 300;
  const comp = createImage(w, h, [240, 237, 226, 255]);
  fillRect(comp, 40, 40, 200, 150, [80, 60, 40, 255]);
  const compPath = path.join(dir, 'comp.png');
  writeFileSync(compPath, encodePng(comp));
  const spec = measureRegions(comp, {
    allowUncovered: true,
    regions: [{ id: 'art', kind: 'plate', box: { x: 0.1, y: 0.13, w: 0.5, h: 0.5 }, note: 'a painted object on flat ground' }],
  }, compPath);
  const specPath = path.join(dir, 'spec.json');
  writeFileSync(specPath, JSON.stringify(spec, null, 2));
  return { dir, specPath, plate: spec.regions[0].plate };
}

function run(args, cwd, env = {}) {
  return spawnSync(process.execPath, [SCRIPT, ...args], { cwd, encoding: 'utf8', env: { ...process.env, ...env } });
}

describe('generate-image --score-only', () => {
  it('scores an already-produced plate without generating one', () => {
    const { dir, specPath, plate } = makeFixture();
    // Stand in for a harness-native image tool having already produced the
    // plate: FAKE mode is the cheapest way to get a real file at the plate
    // path without a network call, matching the shape --score-only expects
    // (a file that exists, was not written by this invocation).
    const produced = run(['--plate', 'art', '--spec', specPath], dir, { IMPECCABLE_IMAGE_GEN_FAKE: '1' });
    assert.equal(produced.status, 0, produced.stdout + produced.stderr);
    // region.plate is relative (assets/plates/<id>.png); generate-image.mjs
    // resolves it against its own cwd, which spawnSync set to dir.
    const plateAbs = path.join(dir, plate);
    assert.ok(existsSync(plateAbs), 'fake mode should have written the plate');

    const scored = run(['--plate', 'art', '--spec', specPath, '--score-only', plateAbs], dir);
    assert.equal(scored.status, 0, scored.stdout + scored.stderr);
    assert.match(scored.stdout, /PLATE-SCORE art \d+% against the comp region/);
  });

  it('exits with a clear error when the file to score does not exist', () => {
    const { dir, specPath } = makeFixture();
    const res = run(['--plate', 'art', '--spec', specPath, '--score-only', path.join(dir, 'nope.png')], dir);
    assert.equal(res.status, 1);
    assert.match(res.stderr, /--score-only file not found/);
  });
});
