import { describe, expect, it } from 'vitest'
import { migrate } from './workspace'

describe('v2 profiles -> v3 jobs', () => {
	it('maps profiles to jobs with empty chat and readonly JD', () => {
		const v2 = {
			version: 2,
			master: { contact: {}, experience: [], projects: [], education: [], skills: [], customSections: [] },
			profiles: [
				{
					id: 'p1',
					name: 'Master',
					master: true,
					title: 'Eng',
					summary: 's',
					sections: [],
					view: { experience: [], projects: [], education: [], skills: [], custom: {} },
					overrides: {},
				},
			],
			activeProfileId: 'p1',
		}
		const ws = migrate(v2) as unknown as {
			version: number
			jobs: { kind: string; conversations: { thread: { entryId: null } }[]; activeConversationId: null }[]
			activeJobId: string
		}
		expect(ws.version).toBe(3)
		expect(ws.jobs[0].kind).toBe('master')
		expect(ws.jobs[0].conversations).toHaveLength(1)
		expect(ws.jobs[0].conversations[0].thread.entryId).toBe(null)
		expect(ws.activeJobId).toBe('p1')
	})

	it('migrates a legacy coverLetter string into letter.body', () => {
		const v3 = {
			version: 3,
			master: { contact: {}, experience: [], projects: [], education: [], skills: [], customSections: [] },
			jobs: [
				{
					id: 'j1',
					name: 'Acme',
					master: false,
					kind: 'job',
					title: '',
					summary: '',
					template: 'modern',
					accent: '#4f46e5',
					columns: 1,
					density: 1,
					font: null,
					jobTitleTarget: 'Frontend Engineer',
					jobDescription: '',
					jobUrl: '',
					coverLetter: 'Legacy draft body.',
					sections: [],
					view: { experience: [], projects: [], education: [], skills: [], custom: {} },
					overrides: {},
					conversations: [],
					activeConversationId: null,
				},
			],
			activeJobId: 'j1',
		}
		const ws = migrate(v3) as unknown as {
			jobs: { letter: { body: string; jobTitle: string }; letterTemplate: string }[]
		}
		expect(ws.jobs[0].letter.body).toBe('Legacy draft body.')
		expect(ws.jobs[0].letter.jobTitle).toBe('Frontend Engineer')
		expect(ws.jobs[0].letterTemplate).toBe('modern')
	})

	it('strips JD, title and summary from the master profile', () => {
		const raw = {
			version: 3,
			master: { contact: {}, experience: [], projects: [], education: [], skills: [], customSections: [] },
			jobs: [
				{
					id: 'm1',
					name: 'Master',
					master: true,
					kind: 'master',
					title: 'Should go',
					summary: 'Should go',
					template: 'modern',
					accent: '#4f46e5',
					columns: 1,
					density: 1,
					font: null,
					jobTitleTarget: '',
					jobDescription: 'Should go',
					jobUrl: '',
					sections: [],
					view: { experience: [], projects: [], education: [], skills: [], custom: {} },
					overrides: {},
					jdSource: { sourceKind: 'pdf', filename: 'jd.pdf', pageCount: 1, extractedAt: '', pdfRefId: 'x.pdf' },
					conversations: [],
					activeConversationId: null,
				},
			],
			activeJobId: 'm1',
		}
		const ws = migrate(raw) as unknown as {
			jobs: { title: string; summary: string; jobDescription: string; jdSource: null }[]
		}
		expect(ws.jobs[0].title).toBe('')
		expect(ws.jobs[0].summary).toBe('')
		expect(ws.jobs[0].jobDescription).toBe('')
		expect(ws.jobs[0].jdSource).toBe(null)
	})
})

function rawJob(overrides: Record<string, unknown> = {}) {
	return {
		id: 'j1',
		name: 'Acme',
		master: false,
		kind: 'job',
		title: '',
		summary: '',
		template: 'modern',
		accent: '#4f46e5',
		columns: 1,
		density: 1,
		font: null,
		jobTitleTarget: '',
		jobDescription: 'Pasted posting body.',
		jobUrl: '',
		sections: [],
		view: { experience: [], projects: [], education: [], skills: [], custom: {} },
		overrides: {},
		conversations: [],
		activeConversationId: null,
		...overrides,
	}
}

function rawWorkspace(job: Record<string, unknown>) {
	return {
		version: 3,
		master: { contact: {}, experience: [], projects: [], education: [], skills: [], customSections: [] },
		jobs: [job],
		activeJobId: 'j1',
	}
}

type JdSourceShape = {
	sourceKind: string
	filename: string
	pageCount: number
	extractedAt: string
	pdfRefId: string
}

describe('v3 jdSource normalization', () => {
	it('reads a legacy jdSource without sourceKind as pdf', () => {
		const ws = migrate(
			rawWorkspace(
				rawJob({
					jdSource: {
						filename: 'legacy.pdf',
						pageCount: 2,
						extractedAt: '2026-01-01T00:00:00.000Z',
						pdfRefId: 'j1.pdf',
					},
				}),
			),
		) as unknown as { jobs: { jdSource: JdSourceShape | null }[] }
		expect(ws.jobs[0].jdSource).toEqual({
			sourceKind: 'pdf',
			filename: 'legacy.pdf',
			pageCount: 2,
			extractedAt: '2026-01-01T00:00:00.000Z',
			pdfRefId: 'j1.pdf',
		})
	})

	it('keeps a pasted entry although its pdfRefId is empty', () => {
		const ws = migrate(
			rawWorkspace(
				rawJob({
					jdSource: {
						sourceKind: 'pasted',
						filename: '(pasted text)',
						pageCount: 0,
						extractedAt: '2026-02-02T00:00:00.000Z',
						pdfRefId: '',
					},
				}),
			),
		) as unknown as { jobs: { jdSource: JdSourceShape | null }[] }
		expect(ws.jobs[0].jdSource).toEqual({
			sourceKind: 'pasted',
			filename: '(pasted text)',
			pageCount: 0,
			extractedAt: '2026-02-02T00:00:00.000Z',
			pdfRefId: '',
		})
	})

	it('keeps master jdSource null even when the save carries one', () => {
		const ws = migrate(
			rawWorkspace(
				rawJob({
					kind: 'master',
					master: true,
					jdSource: {
						sourceKind: 'pasted',
						filename: '(pasted text)',
						pageCount: 0,
						extractedAt: '2026-02-02T00:00:00.000Z',
						pdfRefId: '',
					},
				}),
			),
		) as unknown as { jobs: { jdSource: JdSourceShape | null }[] }
		expect(ws.jobs[0].jdSource).toBe(null)
	})

	it('drops a junk jdSource with no pdfRefId and no filename', () => {
		const ws = migrate(
			rawWorkspace(
				rawJob({
					jdSource: { pageCount: 4, extractedAt: '2026-03-03T00:00:00.000Z' },
				}),
			),
		) as unknown as { jobs: { jdSource: JdSourceShape | null }[] }
		expect(ws.jobs[0].jdSource).toBe(null)
	})
})

type WorkflowShape = { analyzed: boolean; analyzedBy: string | null; ready: boolean }

describe('v3 workflow normalization', () => {
	const read = (raw: unknown) => (migrate(raw) as unknown as { jobs: { workflow: WorkflowShape }[] }).jobs[0].workflow

	it('defaults a legacy save without workflow', () => {
		expect(read(rawWorkspace(rawJob()))).toEqual({ analyzed: false, analyzedBy: null, ready: false })
	})

	it('keeps an explicit analysis and its provenance', () => {
		expect(read(rawWorkspace(rawJob({ workflow: { analyzed: true, analyzedBy: 'user', ready: true } })))).toEqual({
			analyzed: true,
			analyzedBy: 'user',
			ready: true,
		})
	})

	it('drops a stale provenence when analyzed is false', () => {
		expect(read(rawWorkspace(rawJob({ workflow: { analyzed: false, analyzedBy: 'user', ready: false } })))).toEqual({
			analyzed: false,
			analyzedBy: null,
			ready: false,
		})
	})

	it('ignores junk provenance values', () => {
		expect(read(rawWorkspace(rawJob({ workflow: { analyzed: true, analyzedBy: 'somebody', ready: 'yes' } })))).toEqual({
			analyzed: true,
			analyzedBy: null,
			ready: false,
		})
	})

	it('never gives Master a workflow', () => {
		const raw = rawWorkspace(
			rawJob({ kind: 'master', master: true, workflow: { analyzed: true, analyzedBy: 'mira', ready: true } }),
		)
		expect(read(raw)).toEqual({ analyzed: false, analyzedBy: null, ready: false })
	})
})
