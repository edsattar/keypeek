// Fork maintenance only. Never run the candidate's code in the publishing job.
import { execFileSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const upstream = 'https://github.com/srwi/keypeek.git';
const branches = ['master', 'feat/auto-connect'];
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim();
const submit = (args) => execFileSync('git', args, { stdio: 'inherit' });

export function plan(source = upstream) {
  git('fetch', '--quiet', '--no-tags', source, 'refs/heads/master');
  const tip = git('rev-parse', 'FETCH_HEAD');
  return branches.map(branch => {
    const base = git('rev-parse', 'refs/remotes/origin/' + branch);
    const common = git('merge-base', base, tip);
    const changed = common !== tip;
    if (changed) {
      const protectedFiles = git('log', '--full-history', '--format=%H', base + '..' + tip,
        '--', '.github/workflows', '.github/actions', '.github/sync.mjs', '.github/sync.test.mjs');
      if (protectedFiles) throw Error('Upstream changed automation. Review manually before syncing.');
    }
    // merge-tree returns nonzero on a conflict, before any branch has been touched.
    const tree = changed ? git('merge-tree', '--write-tree', base, tip)
                         : git('rev-parse', base + '^{tree}');
    console.log(branch, changed ? 'candidate' : 'current', base, 'upstream', tip);
    return { branch, base, tip, tree, changed };
  });
}

function candidate({ base, tip, tree }) {
  if (git('merge-tree', '--write-tree', base, tip) !== tree) throw Error('Merge tree changed');
  if (git('rev-parse', tip + '^{tree}') === tree && git('merge-base', base, tip) === base) return tip;
  return git('-c', 'user.name=github-actions[bot]', '-c',
    'user.email=41898282+github-actions[bot]@users.noreply.github.com',
    'commit-tree', tree, '-p', base, '-p', tip, '-m', 'Merge tested KeyPeek upstream ' + tip.slice(0, 12));
}

export function publish(expected, source = upstream) {
  const current = plan(source);
  if (JSON.stringify(current) !== JSON.stringify(expected)) {
    throw Error('A branch changed during testing. Run again against its new tip.');
  }
  const refs = current.filter(c => c.changed).map(c => candidate(c) + ':refs/heads/' + c.branch);
  if (refs.length) submit(['push', '--atomic', 'origin', ...refs]);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const command = process.argv[2];
  if (command === 'plan') {
    const all = plan();
    const checks = all.filter(c => c.changed || process.env.GITHUB_EVENT_NAME === 'workflow_dispatch');
    appendFileSync(process.env.GITHUB_OUTPUT, [
      'plan=' + JSON.stringify(all), 'matrix=' + JSON.stringify(checks),
      'changes=' + all.some(c => c.changed), ''
    ].join('\n'));
  } else if (command === 'prepare') {
    const requested = JSON.parse(process.env.REQUESTED);
    const actual = plan().find(c => c.branch === requested.branch);
    if (!actual || ['base', 'tip', 'tree'].some(k => actual[k] !== requested[k])) {
      throw Error('Candidate changed during testing. Run again.');
    }
    submit(['checkout', '--detach', actual.changed ? candidate(actual) : actual.base]);
    if (git('rev-parse', 'HEAD^{tree}') !== actual.tree) throw Error('Unexpected checkout');
  } else if (command === 'publish') {
    publish(JSON.parse(process.env.TESTED));
  } else {
    throw Error('Expected plan, prepare, or publish');
  }
}
