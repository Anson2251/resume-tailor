---
name: cover-letter-writer
description: Write a tailored, evidence-driven cover letter for a specific job posting. Use this skill whenever the user asks for help writing, drafting, rewriting, or improving a cover letter, applying for a job, tailoring application materials to a posting, articulating their skills to an employer, or preparing application documents. Also trigger when the user shares a job description alongside their resume or background and wants to "apply" or "go for" the role, even if they don't say the words "cover letter." Err on the side of using this skill.
---

# Cover Letter Writer

A cover letter is a one-page argument that says: _you [specific candidate] are a good fit for this [specific role] because [specific evidence]._ It is not a resume in prose. It is not a formality. It is the bridge between a resume and an interview, and it is the only document in an application where the candidate gets to narrate _why_ and _how_ — not just _what_.

Your job is to produce a cover letter that a busy hiring manager will actually finish, that connects the candidate's real experience to the employer's stated needs, and that sounds like a human wrote it on purpose.

## Related manuals

- `resume-tailor-system` — workspace model, letter fields, and MCP tools (`set_letter`, `render_preview`, `export_pdf`).
- `resume-answer-sheet` §6 — cover letters answer "why us, why now", not "what have you done"; use it for material selection.
- `skill-brainstorm` — when the personal angle ("why this role?") is thin, excavate it with probes.
- `humanizer` — run the finished draft through it before saving; structure stays here, wording polish there.

## Core principles

These principles drive every decision below. When in doubt, return to them.

1. **The letter is a bridge, not a replica.** A resume lists. A cover letter argues. The resume carries the _what_ — scope, stack, measured results. The letter carries the _why and how_ — the thinking a bullet can't hold: why this stack or pattern over the alternatives, what trade-off was accepted, what value drove the call. If a sentence could appear verbatim on the resume, it doesn't belong in the letter unless it's doing new work.
2. **Specificity beats enthusiasm.** "I am very passionate about your company" tells the reader nothing. "Your team's work on X is why I built Y" tells them you did your homework.
3. **Show, don't tell.** Anyone can claim to be a team player. The letter earns the claim by narrating a specific situation, the action taken, and the result.
4. **Mirror the employer's language.** If the posting says "attention to detail," the letter should use that phrase — not "meticulous" or "thorough." ATS systems and human skimmers both scan for the posting's vocabulary.
5. **Every sentence must earn its place.** Hiring managers read dozens of letters. Nothing survives that doesn't either demonstrate fit, show research, or advance the narrative.

## Workflow

### Step 1: Gather the raw materials

Before writing a word, collect:

- **The job posting** — full text, not just the title. If the user only gave a title, ask for the posting.
- **The candidate's background** — resume, LinkedIn, or a description of relevant experience. Ask about experiences the resume might not capture (projects, volunteering, coursework, side work).
- **Any personal angle** — why this role? Why this company? Is there a connection (alum, mutual contact, prior interaction, a product they use)? This becomes the opening hook.

If the user is applying to several roles, ask which to prioritize. Effort should scale with priority: a dream job gets a fully tailored letter; a long-shot gets a light tailoring from a reusable template (see "Smart tailoring" below).

### Step 2: Deconstruct the posting

Read the posting twice. First for the gist, second for the specifics.

Build an employer wish list — a table works well:

| What they're asking for | Where it appears in the posting               |
| ----------------------- | --------------------------------------------- |
| Attention to detail     | "highly detail-oriented individuals"          |
| Customer-facing warmth  | "friendly faces," "keep the customer in mind" |
| Independent work        | "minimal supervision"                         |

Pay attention to:

- **Explicit requirements** — "you'll do," "we're looking for"
- **Implied skills** — a role that says "works with cross-functional teams" implies communication and stakeholder management
- **Tone and register** — a startup posting might say "move fast"; a university posting might say "collegial." Match it.
- **Values and mission language** — these are the phrases to echo back

### Step 3: Match experiences to requirements

For each item on the wish list, find the strongest piece of evidence from the candidate's background. Not the most impressive experience — the most _relevant_ one.

| Job requirement     | Evidence that I meet it                          |
| ------------------- | ------------------------------------------------ |
| Attention to detail | Citation management across 40+ sources in thesis |
| Warm and friendly   | TA for 25 students per term; strong evals        |
| Minimal supervision | Independent research project                     |
| Neat and tidy       | Organized departmental journal archive           |

If evidence is missing for a key requirement, flag it to the user rather than inventing it. Options: draw a partial analogy from another experience, or note the gap and let the user decide how to address it.

### Step 4: Draft the letter

Use this structure. Length: one page. Three to four paragraphs. Anything longer is a sign you're replicating the resume.

#### Opening (one short paragraph)

- **Name the role** and how the candidate found it ("I am writing to apply for the Library Shelver position, which I saw posted on...")
- **Hook** — a specific reason for applying that shows research or genuine connection. Not "I am passionate about libraries." Yes: "As a weekly patron of the WPL's main branch, I've seen firsthand how the shelving team shapes the browsing experience."
- **Thesis** — one sentence stating the fit. "My background in X and Y makes me a strong candidate to contribute to Z."

If you think of the letter like a research paper, the opening is the hypothesis: _candidate X is right for job Y because Z._

#### Body (one to two paragraphs)

This is where evidence lives. Two or three specific examples, each tied to a requirement from the posting.

Use the **S.T.A.R.** structure to keep examples concrete:

- **Situation** — what, when, who, why, where
- **Task** — what needed to be done
- **Action** — what the candidate did, and what skills they used
- **Result** — what changed, ideally with a number or concrete outcome

Example:

> In my mechanical engineering class this year, I was required to collaborate with my peers on building a functional robot. As team lead, I leveraged project management skills to delegate tasks and communication skills to resolve interpersonal conflicts. We received top marks, and our prototype will be used as an example for future classes.

Notice the difference from the "telling" version:

> Telling: "I am able to work effectively as part of a team."
> Showing: the paragraph above.

"Showing" is longer but it's doing work. "Telling" is short and worthless.

#### What belongs here (and what stays on the resume)

Assume the hiring manager has the resume open next to the letter. Metrics, titles, and scope already live there — repeating them wastes the letter's only advantage: it can explain _judgment_. For each example, keep the result on the resume and put the reasoning here: why this stack or tool over the alternatives, why this pattern or design, what constraint forced the trade-off, what you'd choose differently next time. That material is rarely written down — ask the user for it directly ("why did you pick X over Y?", "what broke that made you choose Z?"), and call `list_notes` to check saved workspace notes before asking. A body paragraph that only restates resume bullets is answering the wrong exam (see `resume-answer-sheet` §6).

#### Closing (two to three sentences)

- Reiterate the reason for applying — brief, no re-listing of skills
- Reference the attached resume
- Provide contact info and a clear next step ("I would welcome the chance to discuss...")
- Sign off respectfully

### Step 5: Review against the posting

Read the draft with the posting open next to it. For each line, ask:

- Does this echo the posting's language or values?
- Does this demonstrate a skill they asked for?
- Would a skim-reader (first and last sentence of each paragraph) get the gist?

If the answer to any is no, revise.

## Writing craft

### The two recipes

Both work. Pick whichever fits the candidate's voice and the role.

**Research paper approach:**

- Hypothesis: candidate X is right for job Y because Z
- Show the correlation between X and Y
- The "variables" are the candidate's interests, values, skills, experiences
- Best for analytical roles, academic-adjacent roles, or candidates who think in structured terms

**Creative writing approach:**

- Set the context; create a scene
- Who are the actors? What actions did the candidate take? What skills did they use? What was the result?
- Best for storytelling-heavy fields, or when the candidate has a compelling narrative (career change, personal connection to the mission, unusual path)

### Tone

Match the posting. A law firm and a game studio do not want the same voice. But keep these constant across all letters:

- Active voice
- First person ("I," not "the candidate")
- No jargon that isn't in the posting
- No clichés ("team player," "passionate," "think outside the box")
- Contractions are fine and usually sound more human

### Smart tailoring — the Lego approach

Users applying to multiple jobs shouldn't write from scratch each time. Instead:

1. **Build a bank of body paragraphs** — one for each major skill cluster, written in S.T.A.R. form, ready to adapt.
2. **Swap the opening and closing** to fit each posting.
3. **Pick and modify middle paragraphs** to match the posting's top requirements.
4. **Mirror the posting's vocabulary** in the opening and closing at minimum.

This keeps quality high while respecting the user's time. Tailoring depth should scale with job priority:

- **High priority** (strong alignment with goals): full rewrite, deep research, custom body
- **Mid priority** (appealing, partial alignment): Lego approach with 1–2 fresh paragraphs
- **Low priority** (minimal alignment): reuse template, tweak opening and keywords

### Hook patterns that work

- A specific encounter with the company's product or mission
- A shared value with the organization stated in the posting
- A concrete moment in the candidate's experience that made them pursue this path
- A connection to someone in the organization (if real)

Hooks that don't: "I've always been passionate about..." "Your company is a leader in..." "I am excited to apply for..."

## Safety, disclosure, and difficult cases

Cover letters surface things that are private. Handle them with care.

- **Disclosure is a choice, not a requirement.** Candidates never have to explain gaps, disabilities, or personal history in a cover letter. If the user brings up disclosure, note that accommodations are requested through HR, not in the letter, and point to protected grounds under human rights codes when relevant.
- **Gaps and career changes.** Treat them as narrative, not apology. A career change letter should explain the _pull_ toward the new field, not apologize for leaving the old one. A gap can be addressed briefly if the user wants, but doesn't have to be.
- **Overqualification.** If a candidate is "too senior," the letter should name the intent directly — "I am looking to move from X into Y because..." — rather than pretending the experience isn't there.
- **Cultural fit vs. groupthink.** "Cultural fit" can be a coded way of excluding people. When matching tone, match the _work style_ the posting describes (fast-paced, collaborative, autonomous), not demographic vibe.

If the user shares something vulnerable — a layoff, a health issue, a reentry — acknowledge it briefly, then help them decide whether and how to include it. They own that decision.

## Review checklist

Before returning a draft, verify:

- [ ] The letter is one page
- [ ] The role and company are named correctly (no template artifacts)
- [ ] The opening contains a specific hook, not generic enthusiasm
- [ ] Every body paragraph contains at least one S.T.A.R. example
- [ ] Each example adds the reasoning behind a choice, not just its result (no paragraph the resume already states)
- [ ] The posting's key vocabulary appears in the letter
- [ ] No sentence is a copy of a resume line
- [ ] The closing has a clear next step and contact info
- [ ] The tone matches the posting's register
- [ ] Nothing claims a skill the candidate can't back up in an interview

## Output format & MCP workflow

When working inside Resume Tailor:

1. Read context first with `get_jd`, `get_effective_resume`, and `list_notes`.
2. Save the Markdown letter body (and optional `signoff` / `show_re_line`) with `set_letter(pulse, handle, body, ...)`. Sender contact renders live from Master (edit it with `set_contact`), and recipient/Re-line metadata comes from the job — do not duplicate the header or signature block inside `body`.
3. Visually check layout and 1-page fit with `render_preview(kind: "letter", pulse, handle)` and verify with `export_pdf(pulse, handle, kind: "letter")`.

When outputting a standalone plain-text letter outside the app, format it for sending:

```
[Candidate Name]
[Candidate Contact — email, phone, LinkedIn if relevant]

[Date]

[Hiring Manager Name, if known; otherwise "Hiring Committee" or the role title]
[Company]
[Company Address, if known]

Dear [Name or "Hiring Committee"],

[Opening paragraph]

[Body paragraph 1]

[Body paragraph 2 — optional]

[Closing paragraph]

Respectfully,
[Candidate Name]
```

Alongside the letter, provide a short note to the user (outside the letter itself) covering:

- Which requirements from the posting the letter addresses, and which it doesn't
- Any gaps where the candidate lacked evidence — so they can decide how to handle them
- One or two suggestions for tailoring further if they apply to similar roles

## What not to do

- Don't pad with adjectives. "Highly motivated self-starter" is noise.
- Don't use the cover letter to re-list the resume. If the reader wants the list, they have it.
- Don't write a generic letter and pretend it's tailored. Hiring managers can tell.
- Don't invent experience. If the evidence isn't there, say so and help the user find an honest alternative.
- Don't ignore the posting's language. Mirroring it is not cheating; it's how you prove you read it.

## Source

Based on the cover letter strategy from University of Waterloo Co-operative and Experiential Education (CEE) workshop slides, adapted here for Resume Tailor's MCP workflow.
