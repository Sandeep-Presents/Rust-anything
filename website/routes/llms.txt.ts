import { defineHandler } from 'void'
import { securityChecks } from '../lib/proSecurity'
import { proSkills, skillGroups } from '../lib/proSkills'

const BODY = `# Rust Anything

> Rewrite an app in Rust one piece at a time, checked against the original at every step. Rust Anything records what the original code does (returns, errors, side effects, HTTP responses), then replays every recorded case against the Rust port. A passing gate means the configured checks passed. Read its last lines too: they name what it did not check, such as error paths and conditions no recorded input reached, or a file write it cannot compare. Review accepted differences, known failures, skipped cases and fallback separately. The CLI is free and open source (MIT). Verified on real code in TypeScript/JavaScript, Python, Go, Ruby, Java, C, C# and PHP; tested on fixtures in Kotlin, PowerShell and Swift.

## Install

- npm: \`npm install -g rust-anything\`
- cargo: \`cargo install rust-anything\`
- Then: \`rust-anything setup\` registers the MCP server and the workflow skill with Claude Code, Codex, Cursor, Gemini CLI and OpenCode.

## Prompt for a coding agent

Install Rust Anything (npm i -g rust-anything, or cargo install rust-anything) and run rust-anything setup. Then run rust-anything go -- <the slow command of this app>, and port the function it picks by following TASK.md. Run diff and gate, report exceptions and review any fallback before rollout. Work on a copy with a test database, since recording runs the real code.

## How to migrate an existing codebase to Rust step by step

[Start with one module](https://rustanything.ai/docs/introduction/quick-start). Analyze dependencies, create a bridge and record the original before writing Rust. Build the port and replay the same inputs. Test business boundaries, run the gate and review confidence, then compare both versions in shadow mode where supported. Measure fallback and test rollback before switching callers.

## Main commands

- \`rust-anything go\`: profile a real run and port the slow part end to end
- \`rust-anything record <crate>\`: record what the original returns, throws and does
- \`rust-anything diff <crate>\`: replay every recorded case against the port
- \`rust-anything gate <crate>\`: fail ports with copied answers, unsafe code or missing tests
- \`rust-anything equiv <crate> --base <ref>\`: compare a changed port with an earlier one on recorded and new inputs
- \`rust-anything app lift\`: turn a whole server into one Rust binary

## Docs

- [Full documentation in one file](https://rustanything.ai/llms-full.txt)
- [Quick start](https://rustanything.ai/docs/introduction/quick-start)
- [Install](https://rustanything.ai/docs/introduction/install)
- [Set up your agent](https://rustanything.ai/docs/introduction/agents)
- [The loop](https://rustanything.ai/docs/concepts/the-loop)
- [Languages](https://rustanything.ai/docs/languages/overview)
- [CLI reference](https://rustanything.ai/docs/reference/cli)
- [Port a whole app](https://rustanything.ai/docs/whole-apps/overview)
- [Porting guide](https://rustanything.ai/docs/guides/porting)
- [Rollout](https://rustanything.ai/docs/guides/rollout)

## Optional Pro service

[Pro](https://rustanything.ai/pro) adds a hosted crate index, recipes and [${proSkills.length} migration skills](https://rustanything.ai/pro#skills). The migration-review skill checks for missing inputs around business thresholds and produces a local report. In the [checkout example](https://rustanything.ai/pro#case-study), testing exactly the free shipping threshold caught a delivery charge that two recorded orders and 20 extra comparisons missed. Local verification works without a subscription. To ask whether Rust is worth it for a project, run \`rust-anything worth-it . -- <workload>\` for the free measured answer; Pro's worth_it_score tool and the worth-it skill add a realistic speedup range and the token cost of each plan from recorded ports ([how it works](https://rustanything.ai/docs/concepts/worth-it)). Rustify's Assess page does the same with a saved Pro key.

Before reporting a speedup, check the backend calls and their effects, then compare the raw samples against the baseline.

[Pro Security](https://rustanything.ai/pro#security) provides ${securityChecks.length} separate local checks covering access, sessions, browser policy, private data, event handling and release files. Each example includes a suggested fix and the expected outcome after you apply it. Use security_list to choose a check and security_get for its manifest and files. [Run Security locally](https://rustanything.ai/pro/setup#security-checks) with synthetic fixtures. Keep captures and credentials out of prompts.

${securityChecks.map(c => '- ' + c.id + ' · ' + c.name).join('\n')}

[Configure the MCP client](https://rustanything.ai/pro/setup) locally and keep the license key out of chat.

${skillGroups.map(group => '### ' + group.title + '\n\n' +
  group.skills.map(skill => '- [' + skill.id + '](https://rustanything.ai/pro#' + skill.id + ') · ' + skill.description).join('\n')
).join('\n\n')}

## Measured results

- Prettier took 128.6 s and the port took 6.9 s for 2,360 covered files with byte-identical output. Across the full 17,224-case CLI recording, 7.9% fell back to Prettier.
- json-server lifted to one Rust binary: 74 MB to 3.5 MB idle memory, 514/514 HTTP cases matching at 0% fallback

[Read the evidence and limits](https://rustanything.ai/verify)

## Founder

[Erkam Yaman](https://rustanything.ai/about) is the founder of Rust Anything (17k+ ⭐), an OSS maintainer and an Angular contributor. He builds [Rustify](https://github.com/erkamyaman/rustify), the desktop app for Rust Anything. See his [profile](https://erkamyaman.dev/llms.txt) for his other projects and open-source programs.

## Links

- Source: https://github.com/erkamyaman/rust-anything
- npm: https://www.npmjs.com/package/rust-anything
- crates.io: https://crates.io/crates/rust-anything
- Contact: hello@rustanything.ai
`

export const GET = defineHandler((c) => c.text(BODY))
