import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { plan, publish } from './sync.mjs';

const git = (...args) => execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
function commit(path, text) {
  writeFileSync(path, text);
  git('add', '--', path);
  git('commit', '-qm', 'Test ' + path);
}
const tip = ref => git('rev-parse', ref);
const topic = 'feat/auto-connect';

// All pushes below go to disposable filesystem repositories.
test('sync is atomic and stops on unsafe changes', () => {
  const original = process.cwd();
  const dir = mkdtempSync(join(tmpdir(), 'keypeek-sync-'));
  const source = join(dir, 'source');
  const dest = join(dir, 'dest');
  try {
    process.chdir(dir);
    git('init', '-q', '--bare', source);
    git('init', '-q', '--bare', dest);
    git('init', '-q', '-b', 'master', 'scratch');
    process.chdir('scratch');
    git('config', 'user.name', 'Test');
    git('config', 'user.email', 'test@example.invalid');
    git('remote', 'add', 'origin', dest);
    commit('common', 'common');
    git('branch', 'official');
    git('branch', topic);
    commit('maintenance', 'keep');
    git('switch', '-q', topic);
    commit('local', 'feature');
    git('push', '-q', 'origin', 'master', topic);
    git('switch', '-q', 'official');
    const update = () => git('push', '-q', source, 'official:master');
    const remote = branch => git('--git-dir=' + dest, 'rev-parse', branch);
    update();
    assert.ok(plan(source).every(c => !c.changed));
    commit('common', 'upstream');
    update();
    const first = plan(source);
    assert.ok(first.every(c => c.changed));
    publish(first, source);
    for (const c of first) {
      assert.equal(git('--git-dir=' + dest, 'rev-parse', c.branch + '^{tree}'), c.tree);
      assert.equal(git('merge-base', remote(c.branch), 'official'), tip('official'));
    }
    assert.equal(git('show', 'origin/' + topic + ':local'), 'feature');
    assert.ok(plan(source).every(c => !c.changed));
    const saved = remote('master');
    commit('second', 'change');
    update();
    const stale = plan(source);
    commit('third', 'change');
    update();
    assert.throws(() => publish(stale, source), /changed during testing/);
    const current = plan(source);
    git('switch', '-q', topic);
    git('merge', '--ff-only', 'origin/' + topic);
    commit('more', 'concurrent work');
    git('push', '-q', dest, topic);
    assert.throws(() => publish(current, source));
    assert.equal(remote('master'), saved);
    git('fetch', '-q', 'origin');
    git('switch', '-q', 'official');
    commit('local', 'conflict');
    update();
    assert.throws(() => plan(source), /merge-tree/);
    mkdirSync('.github/workflows', { recursive: true });
    commit('.github/workflows/release.yml', 'review me');
    update();
    assert.throws(() => plan(source), /changed automation/);
    assert.equal(remote('master'), saved);
    assert.equal(remote(topic), tip(topic));
  } finally {
    process.chdir(original);
  }
});
