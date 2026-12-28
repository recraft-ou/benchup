# BenchUp GitHub assistant

Add an OpenAI API key as the `OPENAI_API_KEY` repository secret under **Settings → Secrets and variables → Actions**. A key from an organization with the ChatGPT API credits benefit can spend those credits on eligible Responses API calls. The workflows take effect once they are on the default branch. [OpenAI API credits](https://developers.openai.com/api/docs/guides/chatgpt-api-credits)

The default model is `gpt-6.2-sol`. To select another text model supported by the Responses API, set the `OPENAI_MODEL` repository variable under **Settings → Secrets and variables → Actions → Variables**. [OpenAI models](https://developers.openai.com/api/docs/models)

## Ask in a comment

Start a new issue comment, PR conversation comment, or inline PR review comment with `@dude` followed by a question or request. For example, write `@dude What would be a focused regression test for this change?` GitHub’s **Maintain** and **Admin** repository roles can invoke the command. The assistant answers in the issue or PR conversation with a link to the triggering comment, or replies in the same inline review thread. GitHub’s fork workflow approval rules may apply to inline review comments.

## Run automatically on open

- Edit [new-issue.md](new-issue.md) to change the request sent when an issue opens.
- Edit [new-pull-request.md](new-pull-request.md) to change the request sent when a PR opens, including PRs from forks.

Changes apply to future events. Empty a prompt file to turn off its automatic task. The defaults triage new issues and review new PRs. The model sees the request, relevant GitHub conversation, excerpts from the repository README and workspace manifest, and available PR patches. It returns a Markdown reply for the workflow to post.
