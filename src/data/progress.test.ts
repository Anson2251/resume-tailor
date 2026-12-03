import { describe, expect, it } from 'vitest'
import { blankResume } from './resume'
import { blankJob, blankWorkspace } from './workspace'
import { tailoringProgress } from './progress'
import type { Job } from './types'

function newJob(): Job {
	return blankJob('Acme — Engineer', blankResume())
}

describe('tailoring progress', () => {
	it('starts a fresh job with nothing done', () => {
		const progress = tailoringProgress(newJob())
		expect(progress.applies).toBe(true)
		expect(progress.total).toBe(5)
		expect(progress.done).toBe(0)
		expect(progress.canSettle).toBe(false)
		expect(progress.stages.map((s) => s.done)).toEqual([false, false, false, false, false])
		expect(progress.summary).toBe('Tailoring: no JD · not analyzed · no edits · no letter · not ready')
	})

	it('does not read prefilled title and summary as progress', () => {
		const prefilled = blankJob('Job', blankResume(), { title: 'Tailored headline', summary: 'Summary from master' })
		const progress = tailoringProgress(prefilled)
		expect(progress.stages.find((s) => s.id === 'tailored')?.done).toBe(false)
		expect(progress.summary).toContain('no edits')
	})

	it('derives every stage from the job state', () => {
		const job = blankJob('Job', blankResume())
		job.jobDescription = 'We need Vue.'
		job.workflow = { analyzed: true, analyzedBy: 'user', ready: false }
		job.overrides = { item: { role: 'Tailored' } }
		job.letter.body = 'Dear team,'
		const progress = tailoringProgress(job)
		expect(progress.stages.map((s) => s.done)).toEqual([true, true, true, true, false])
		expect(progress.done).toBe(4)
		expect(progress.canSettle).toBe(true)
		expect(progress.stages.find((s) => s.id === 'analyzed')?.detail).toBe('marked by you')
		expect(progress.summary).toBe('Tailoring: JD attached · analyzed by you · 1 override · letter drafted · not ready')
	})

	it('labels provenance and never guesses who analyzed', () => {
		const mira = newJob()
		mira.jobDescription = 'JD'
		mira.workflow = { analyzed: true, analyzedBy: 'mira', ready: false }
		expect(tailoringProgress(mira).stages.find((s) => s.id === 'analyzed')?.detail).toBe('marked by Mira')

		const stale = newJob()
		stale.jobDescription = 'JD'
		stale.workflow = { analyzed: false, analyzedBy: 'user', ready: false }
		expect(tailoringProgress(stale).stages.find((s) => s.id === 'analyzed')?.done).toBe(false)
		expect(tailoringProgress(stale).summary).toContain('not analyzed')
	})

	it('counts overrides and reports ready', () => {
		const job = newJob()
		job.jobDescription = 'JD'
		job.overrides = { a: { role: 'x' }, b: { role: 'y' }, c: { role: 'z' } }
		job.workflow = { analyzed: true, analyzedBy: 'mira', ready: true }
		expect(tailoringProgress(job).summary).toBe(
			'Tailoring: JD attached · analyzed by Mira · 3 overrides · no letter · ready',
		)
	})

	it('does not apply to Master', () => {
		const master = blankWorkspace().jobs[0]
		expect(master.kind).toBe('master')
		expect(tailoringProgress(master).applies).toBe(false)
	})
})
