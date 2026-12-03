import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { blankResume } from '../data/resume'
import { blankJob } from '../data/workspace'
import type { Job } from '../data/types'
import {
	__resetInitialTailoringForTests,
	initialTailoringState,
	startInitialTailoring,
	type InitialTailoringDeps,
} from './initialTailoring'
import type { AgentRunHandle } from './useAgentChat'

const master = blankResume()

function jobWithPosting(): Job {
	const job = blankJob('Acme — Engineer', master)
	job.jobDescription = 'We need Vue and TypeScript.'
	return job
}

function fakeRun(overrides: Partial<AgentRunHandle> = {}): AgentRunHandle {
	return {
		conversationId: 'conversation',
		sending: ref(false),
		error: ref<string | null>(null),
		assistantStreaming: ref(false),
		send: vi.fn(async () => {}),
		stop: vi.fn(),
		...overrides,
	}
}

function depsWith(run: AgentRunHandle): InitialTailoringDeps {
	return { getRun: () => run, master }
}

beforeEach(() => {
	__resetInitialTailoringForTests()
})

describe('initial tailoring run', () => {
	it('starts one run with the first-pass prompt and records done', async () => {
		const job = jobWithPosting()
		let release!: () => void
		const run = fakeRun({ send: vi.fn(() => new Promise<void>((resolve) => (release = resolve))) })
		const started = startInitialTailoring(job, depsWith(run))
		expect(initialTailoringState(job.id).status).toBe('running')
		expect(await started).toBe(true)
		expect(initialTailoringState(job.id).status).toBe('running')

		const prompt = vi.mocked(run.send).mock.calls[0]?.[0] ?? ''
		expect(prompt).toContain('first tailoring pass')
		expect(prompt).toContain('mark_analyzed')
		expect(prompt).toContain('never invent')
		release()
		await vi.waitFor(() => expect(initialTailoringState(job.id)).toEqual({ status: 'done', error: null }))
	})

	it('needs a posting', async () => {
		const job = blankJob('No posting', master)
		const run = fakeRun()
		expect(await startInitialTailoring(job, depsWith(run))).toBe(false)
		expect(run.send).not.toHaveBeenCalled()
		expect(initialTailoringState(job.id).status).toBe('idle')
	})

	it('never runs on Master', async () => {
		const masterJob = blankJob('Master', master, { isMaster: true })
		masterJob.jobDescription = 'ignored'
		const run = fakeRun()
		expect(await startInitialTailoring(masterJob, depsWith(run))).toBe(false)
		expect(run.send).not.toHaveBeenCalled()
	})

	it('does not start twice', async () => {
		const job = jobWithPosting()
		let release!: () => void
		const run = fakeRun({ send: vi.fn(() => new Promise<void>((resolve) => (release = resolve))) })
		expect(await startInitialTailoring(job, depsWith(run))).toBe(true)
		expect(await startInitialTailoring(job, depsWith(run))).toBe(false)
		expect(run.send).toHaveBeenCalledTimes(1)
		release()
	})

	it('surfaces a failed run as error', async () => {
		const job = jobWithPosting()
		const run = fakeRun({ error: ref<string | null>('Request failed: offline') })
		expect(await startInitialTailoring(job, depsWith(run))).toBe(true)
		await vi.waitFor(() =>
			expect(initialTailoringState(job.id)).toEqual({ status: 'error', error: 'Request failed: offline' }),
		)
	})

	it('does nothing without a configured provider or key', async () => {
		const job = jobWithPosting()
		expect(await startInitialTailoring(job)).toBe(false)
		expect(initialTailoringState(job.id).status).toBe('idle')
	})
})
