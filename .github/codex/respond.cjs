module.exports = async function respond({ instructions, input }, model, apiKey) {
  if (!apiKey?.trim()) throw new Error('Set the OPENAI_API_KEY repository secret before running the assistant.');

  const response = await fetch('https://api.openai.com/v1/responses', {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${apiKey.trim()}`,
      'Content-Type': 'application/json',
    },
    redirect: 'error',
    signal: AbortSignal.timeout(120_000),
    body: JSON.stringify({ model, instructions, input, store: false, max_output_tokens: 6_000 }),
  });
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    const code = data?.error?.code;
    const details = typeof code === 'string' && /^[a-z0-9_]{1,100}$/i.test(code) ? ` (${code})` : '';
    throw new Error(`OpenAI Responses API returned HTTP ${response.status}${details}.`);
  }
  if (data?.status !== 'completed') throw new Error('OpenAI Responses API did not complete the reply.');

  const reply = (data.output ?? [])
    .filter(item => item.type === 'message' && item.role === 'assistant')
    .flatMap(item => item.content)
    .filter(part => part.type === 'refusal' || part.type === 'output_text')
    .map(part => part.type === 'refusal' ? part.refusal : part.text)
    .filter(Boolean)
    .join('\n\n')
    .trim();
  if (!reply) throw new Error('OpenAI Responses API returned an empty reply.');
  return reply;
};
