const assert = require('node:assert/strict');
const { mkdtemp, readFile, rm } = require('node:fs/promises');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { after, before, test } = require('node:test');
const prepare = require('./prepare.cjs');

const repo = { owner: 'example', repo: 'benchup' };
const user = { id: 11, login: 'maintainer', type: 'User' };
const issue = { number: 42, title: 'Example', body: '@dude An untrusted description.', comments: 1 };
const pull = { ...issue, changed_files: 1, head: { repo: { fork: true } } };
const comment = { id: 18, user, body: '@dude Check the error path.', html_url: 'https://github.com/example/benchup/issues/42#issuecomment-18' };
const inline = {
  ...comment,
  in_reply_to_id: 17,
  pull_request_url: 'https://api.github.com/repos/example/benchup/pulls/42',
  created_at: '2026-12-24T12:00:00Z',
  updated_at: '2026-12-24T12:00:00Z',
  pull_request_review_id: 3,
};
const run = { actor: user, display_title: 'Codex review comment 18', created_at: '2026-12-24T12:00:10Z', pull_requests: [] };

before(async () => { process.env.RUNNER_TEMP = await mkdtemp(join(tmpdir(), 'benchup-codex-test-')); });
after(async () => { await rm(process.env.RUNNER_TEMP, { recursive: true, force: true }); });

async function execute(eventName, payload, { role = 'maintain', reviewComment = inline, submittedAt } = {}) {
  const outputs = {};
  const github = { rest: {
    issues: { listComments: async () => ({ data: [] }) },
    pulls: {
      get: async () => ({ data: pull }),
      getReviewComment: async ({ comment_id }) => ({ data: comment_id === 17 ? { body: 'Original thread' } : reviewComment }),
      getReview: async () => ({ data: { submitted_at: submittedAt } }),
      listFiles: async () => ({ data: [{ filename: 'src/example.rs', status: 'modified', patch: '+example' }] }),
    },
    repos: { getCollaboratorPermissionLevel: async () => ({ data: { role_name: role } }) },
  } };
  await prepare({ github, context: { eventName, payload, repo }, core: { setOutput: (key, value) => { outputs[key] = value; } } });
  if (!outputs.destination) return;
  const request = JSON.parse(await readFile(outputs['request-file'], 'utf8'));
  return {
    destination: JSON.parse(outputs.destination),
    instructions: request.instructions,
    evidence: JSON.parse(request.input),
  };
}

test('opened issues and fork PRs use their respective automatic prompts', async () => {
  const triage = await execute('issues', { issue }, { role: 'none' });
  assert.deepEqual(triage.destination, { number: 42 });
  assert.match(triage.instructions, /Authorized request:\nTriage/);
  assert.doesNotMatch(triage.instructions, /An untrusted description/);
  assert.equal(triage.evidence.description, issue.body);
  assert.match(triage.evidence.repository.workspaceManifest, /crates\/benchup-core/);

  const review = await execute('pull_request_target', { pull_request: pull }, { role: 'none' });
  assert.deepEqual(review.destination, { number: 42 });
  assert.match(review.instructions, /Authorized request:\nReview/);
  assert.equal(review.evidence.pullRequest.changes[0].patch, '+example');
});

test('conversation commands require a human with the Maintain or Admin role', async () => {
  for (const role of ['maintain', 'admin']) {
    const result = await execute('issue_comment', { issue, comment }, { role });
    assert.deepEqual(result.destination, { number: 42, commentUrl: comment.html_url });
    assert.match(result.instructions, /Authorized request:\nCheck the error path\./);
  }
  for (const role of ['write', 'triage', 'read', 'none']) {
    assert.equal(await execute('issue_comment', { issue, comment }, { role }), undefined);
  }
  assert.equal(await execute('issue_comment', { issue, comment: { ...comment, user: { ...user, type: 'Bot' } } }), undefined);
  for (const body of ['@dude', '@dude-bot check this', '> @dude check this', '@codex check this']) {
    assert.equal(await execute('issue_comment', { issue, comment: { ...comment, body } }), undefined);
  }
  const result = await execute('issue_comment', { issue: { ...issue, pull_request: {} }, comment });
  assert.equal(result.evidence.pullRequest.changes[0].path, 'src/example.rs');
});

test('inline relays authenticate the comment and keep replies in the root thread', async () => {
  const request = { workflow_run: run };
  const result = await execute('workflow_run', request);
  assert.deepEqual(result.destination, { number: 42, commentUrl: comment.html_url, reviewThread: 17 });
  assert.equal(result.evidence.reviewComment.parentBody, 'Original thread');

  assert.equal(await execute('workflow_run', request, { role: 'write' }), undefined);
  assert.equal(await execute('workflow_run', request, { reviewComment: { ...inline, user: { ...user, id: 22 } } }), undefined);
  assert.equal(await execute('workflow_run', { workflow_run: { ...run, pull_requests: [{ number: 43 }] } }), undefined);
  assert.equal(await execute('workflow_run', { workflow_run: { ...run, display_title: 'Codex review comment 18 extra' } }), undefined);
  assert.equal(await execute('workflow_run', request, { reviewComment: { ...inline, updated_at: '2026-12-24T12:01:00Z' } }), undefined);

  const draft = { ...inline, created_at: '2026-12-24T10:00:00Z' };
  assert.equal(await execute('workflow_run', request, { reviewComment: draft }), undefined);
  assert.ok(await execute('workflow_run', request, { reviewComment: draft, submittedAt: inline.updated_at }));
});
