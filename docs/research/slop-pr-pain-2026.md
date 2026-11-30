# Where the slop-PR pain actually is (November 2026)

Sources (read 2026-11-29; raw scrapes in `.firecrawl/`):

1. [GitHub community discussion #185387](https://github.com/orgs/community/discussions/185387) — "Addressing the increasing volume of low-quality contributions" (opened by GitHub PM Camilla Moraes, Jan/Feb 2026) — primary source, with maintainer replies
2. [The Register: GitHub ponders kill switch for pull requests to stop AI slop](https://www.theregister.com/software/2026/02/03/github-ponders-kill-switch-for-pull-requests-to-stop-ai-slop/4334869) (Feb 2026)
3. [CodeRabbit: GitHub gives maintainers a throttle for the AI pull request surge](https://www.coderabbit.ai/blog/github-gives-maintainers-a-throttle-for-the-ai-pull-request) (June 2026) — GitHub shipped PR caps for outside contributors, June 17 2026
4. Community reporting: Godot's co-founder on AI slop PRs being "overwhelming"; curl shut its bug bounty to remove the slop incentive; FOSDEM 2026 "The Synthetic Senior" on mentorship breakdown

## The numbers maintainers are saying out loud

- **"1 out of 10 PRs created with AI is legitimate"** — Xavier Portilla Edo,
  Genkit core team, in GitHub's own discussion.
- GitHub's PM, opening the discussion: a **"critical issue affecting the
  open source community"** — maintainers "dedicating substantial time to
  reviewing contributions that do not meet project quality standards…
  frequently abandoned shortly after submission, and often AI-generated."
- GoCD's primary maintainer reviewed a documentation PR that turned out to
  be **"plausible nonsense"** — detectable only after significant review
  time. That is the reverse-centaur trap in one sentence: confidence that
  costs human attention to falsify.
- The maintainer bind (Microsoft's Jiaxiao Zhou, Containerd RunWasi):
  caught between **"required review rigor (line-by-line understanding for
  anything shipped)"** and agentic volume making that model
  **"increasingly unsustainable."**

## The pain map, ranked

| Where | Pain | What they're reaching for |
|---|---|---|
| **OSS maintainers** | the acute case: zero budget, high volume, they *are* the trust layer | GitHub's new caps/permissions (blunt: block-everyone), and — per the discussion — rule-based gating: "criteria that PRs must meet before they can be opened" |
| **Enterprise software factories** | internal agent-generated PR floods; review is the bottleneck the factory bought agents to remove, now doubled | verification layers bolted onto CI — mostly LLM-as-judge bots that over-block and can't explain themselves (the arm our benchmark beats by 15+ accuracy points at zero over-block) |
| **Report channels** (bug bounty, issue trackers) | curl shut its bounty program rather than keep triaging slop | nothing structural exists; adjacent to facty's incident/attribution verticals |

## The strategic fact: GitHub described our architecture as its "long-term direction"

From the discussion, verbatim:

> "One idea is to leverage a repository's **CONTRIBUTING.md file as a
> source of truth for project guidelines** and then **validate PRs
> against any defined rules**."
> "Improved triage tools — potentially leveraging AI to evaluate
> contributions against **project guidelines and standards** to identify
> which contributions maintainers should focus on reviewing."

That is the facty pipeline, stated as a platform roadmap: research reads
the repo's own guidelines into an ontology; rules validate every PR
against them; the verdict names the rule. We have it shipped, measured
on four repos' worth of languages, and wired as a GitHub Action.

And the community's most-upvoted counterpoint (31 reactions) rejects the
obvious wrong answer in favor of ours:

> "AI-detection is a backwards approach… The only actual test that ends
> up mattering is **whether the code works**… The goal is less AI noise,
> not more insisting on itself."

Judge the contribution's mechanical properties — does it parse, is the
behavior covered, does the description match the diff — not the author's
identity. That is precisely the gate's design: no AI-detection, no
finger-pointing, just named rules with traces.

## Positioning implications

1. **The wedge is OSS maintainers** — the pain is loudest, the ask is
   explicit (rule-based triage), and the advisory mode fits: a gate
   comment that says *unparseable-changeset* or *uncovered-source-change*
   with a plain-language trace turns review from "is this slop?" into
   "this fails three named checks" — triage before a human spends
   attention. Free-for-OSS is the classic wedge; GitHub's caps make the
   need official.
2. **The paid tier is the software factory**: unsupervised merges to UAT
   where the volume is internal. The benchmark result is the sales
   collateral: 100% catch, zero over-block, against the LLM-judge bots
   the factories are currently bolting on.
3. **Differentiation from everything shipping now**: CodeRabbit-class
   tools are LLM-as-judge (over-block 21-27%, no explainability — the
   stock arm of our benchmark); GitHub's throttles are pre-PR bluntness
   (block everyone, including the 1-in-10 legitimate); the marketplace's
   "PR Slop Gate" actions are presence-regexes (the funnel's baseline
   arm — what our corpus already shows a shell script can and cannot
   decide). Nobody ships the deterministic, ontology-scoped,
   replayable gate. The measured gap is the moat.
4. **The attribution question is coming**: GitHub is exploring
   "transparency in AI-assisted contributions." Facty's answer is
   stronger than labels: a verdict is attributable when it is
   **replayable** — the same committed inputs produce the same verdict,
   with the Turn trace as the audit artifact. Attribution by
   construction, not by disclosure.
