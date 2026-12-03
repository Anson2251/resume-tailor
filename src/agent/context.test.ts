import { describe, expect, it } from 'vitest'
import { blankResume } from '../data/resume'
import type { MasterResume } from '../data/types'
import { serializeResumeSnapshot, walkPreview } from '../data/serialize'
import { blankJob, buildPreview } from '../data/workspace'
import { RESUME_FIELD_CHARS, buildJobContext, composeSystemPrompt, resumeSnapshot, truncate } from './context'

describe('job context grounding', () => {
	it('warns when no JD is attached', () => {
		const master = blankResume()
		const job = blankJob('Test job', master)
		job.jobDescription = ''
		const ctx = buildJobContext(job, master)
		expect(ctx).toContain('NOT ATTACHED')
	})

	it('embeds the JD excerpt and resume snapshot when attached', () => {
		const master = blankResume()
		const job = blankJob('Acme job', master)
		job.company = 'Acme'
		job.jobTitleTarget = 'Frontend Engineer'
		job.jobDescription = 'We need Vue and TypeScript experience.'
		job.summary = 'Frontend engineer.'
		const ctx = buildJobContext(job, master)
		expect(ctx).toContain('ATTACHED')
		expect(ctx).toContain('Vue and TypeScript')
		expect(ctx).toContain('Frontend engineer.')
	})

	it('appends the tailoring progress line for jobs only', () => {
		const master = blankResume()
		const job = blankJob('Acme job', master)
		job.jobDescription = 'We need Vue.'
		job.workflow = { analyzed: true, analyzedBy: 'user', ready: false }
		job.overrides = { item: { role: 'Tailored' } }
		job.letter.body = 'Dear team,'
		expect(buildJobContext(job, master)).toContain(
			'Tailoring: JD attached · analyzed by you · 1 override · letter drafted · not ready',
		)

		const masterJob = blankJob('Master', master, { isMaster: true })
		const masterCtx = buildJobContext(masterJob, master)
		expect(masterCtx).not.toContain('Tailoring:')
	})

	it('appends live context after the editable base prompt', () => {
		const master = blankResume()
		const job = blankJob('Test job', master)
		const composed = composeSystemPrompt('Be concise.', job, master)
		expect(composed.startsWith('Be concise.')).toBe(true)
		expect(composed).toContain('Active job:')
	})
})

describe('resumeSnapshot delegation (F4)', () => {
	function tailoredFixture() {
		const master = blankResume()
		master.contact.fullName = 'Jordan Lee'
		master.experience = [
			{
				id: 'exp-1',
				role: 'Senior Frontend Engineer',
				company: 'Acme Corp',
				location: 'Toronto, ON',
				startDate: 'Jan 2022',
				endDate: '',
				current: true,
				bullets: '- Led the Vue 3 migration',
			},
		]
		master.customSections = [
			{
				id: 'custom-1',
				title: 'Volunteering',
				items: [
					{
						id: 'vol-1',
						heading: 'Community Mentor',
						sub: 'Tech Pathways',
						dates: '2021',
						body: 'Mentored 8 students',
					},
				],
			},
		]
		const job = blankJob('Acme job', master, {
			company: 'Acme Corp',
			jobTitleTarget: 'Frontend Engineer',
			title: 'Frontend Engineer',
			summary: 'Frontend engineer.',
		})
		job.overrides = { 'exp-1': { role: 'Staff Frontend Engineer' } }
		return { master, job }
	}

	it('delegates to serializeResumeSnapshot over the built preview', () => {
		const { master, job } = tailoredFixture()
		const expected = serializeResumeSnapshot(job, buildPreview(master, job))
		expect(resumeSnapshot(job, master)).toBe(expected)
		// The shared walk is the source of the section set.
		expect(walkPreview(buildPreview(master, job)).map((section) => section.title)).toEqual([
			'Experience',
			'Projects',
			'Education',
			'Skills',
			'Volunteering',
		])
	})

	it('keeps the structured snapshot inside buildJobContext', () => {
		const { master, job } = tailoredFixture()
		const snapshot = resumeSnapshot(job, master)
		expect(buildJobContext(job, master)).toContain(snapshot)
		expect(snapshot).toContain('Overrides: 1 customized item(s)')
		expect(snapshot).toContain('Custom/Volunteering (1 shown):')
	})

	it('falls back when the preview cannot be built', () => {
		const { job } = tailoredFixture()
		const output = resumeSnapshot(job, null as unknown as MasterResume)
		expect(output).toContain('(resume snapshot unavailable)')
		expect(output).toContain('Overrides: 1 customized item(s)')
		expect(output.startsWith('Target title: Frontend Engineer\n')).toBe(true)
	})

	it('re-exports the shared truncation helpers unchanged', () => {
		expect(RESUME_FIELD_CHARS).toBe(1200)
		expect(truncate('  keep me  ', 100)).toBe('keep me')
		expect(truncate('x'.repeat(10), 5)).toBe('xxxxx…')
	})
})
