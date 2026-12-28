const assert = require('node:assert/strict');
const { test } = require('node:test');
const respond = require('./respond.cjs');

const request = { instructions: 'Review the change.', input: '{"type":"pull request"}' };
const model = 'gpt-6.2-sol';

test('uses the standard Responses endpoint and reads assistant text after reasoning items', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', async (url, options) => {
    assert.equal(url, 'https://api.openai.com/v1/responses');
    assert.equal(options.method, 'POST');
    assert.equal(options.headers.Authorization, 'Bearer test-key');
    assert.deepEqual(JSON.parse(options.body), { ...request, model, store: false, max_output_tokens: 6_000 });
    return Response.json({ status: 'completed', output: [
      { type: 'reasoning', summary: [] },
      { type: 'message', role: 'assistant', content: [
        { type: 'output_text', text: 'First paragraph.' },
        { type: 'output_text', text: 'Second paragraph.' },
      ] },
    ] });
  });

  assert.equal(await respond(request, model, 'test-key'), 'First paragraph.\n\nSecond paragraph.');
  assert.equal(fetch.mock.callCount(), 1);
});

test('missing credentials and failed or incomplete requests produce no reply', async t => {
  const fetch = t.mock.method(globalThis, 'fetch', async () => Response.json({
    error: { code: 'credit_balance_exhausted', message: 'response data to keep out of logs' },
  }, { status: 429 }));
  await assert.rejects(respond(request, model, ''), /Set the OPENAI_API_KEY/);
  assert.equal(fetch.mock.callCount(), 0);
  await assert.rejects(respond(request, model, 'test-key'), {
    message: 'OpenAI Responses API returned HTTP 429 (credit_balance_exhausted).',
  });

  fetch.mock.mockImplementation(async () => Response.json({ status: 'incomplete', output: [] }));
  await assert.rejects(respond(request, model, 'test-key'), /did not complete the reply/);
});
