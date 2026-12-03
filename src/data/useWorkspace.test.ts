import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { __setStoreForTests } from './store'
import type { Store } from './store/types'
import {
	addItem,
	clearWorkspace,
	createJob,
	createSection,
	duplicateJob,
	findItemList,
	loadSampleWorkspace,
	markWorkspaceLoaded,
	onUndoExpired,
	persistWorkspaceNow,
	removeItem,
	removeJobNow,
	removeSectionNow,
	resetOverrides,
	restoreWorkspace,
	schedulePersist,
	undoRemove,
	useWorkspace,
	workspaceSnapshot,
} from './useWorkspace'
import { blankWorkspace, sampleWorkspace } from './workspace'

function fakeStore(): { store: Store; docs: Map<string, unknown> } {
	const docs = new Map<string, unknown>()
	const store: Store = {
		getDoc: async (key) => (docs.get(key) as unknown) ?? null,
		setDoc: async (key, value) => void docs.set(key, value),
		getBlob: async () => null,
		putBlob: async () => {},
		deleteBlob: async () => {},
		listBlobs: async () => [],
	}
	return { store, docs }
}

const { workspace } = useWorkspace()

const current = () => workspace.jobs.find((j) => j.id === workspace.activeJobId) ?? workspace.jobs[0]

describe('workspace store', () => {
	let docs: Map<string, unknown>

	beforeEach(() => {
		const fake = fakeStore()
		docs = fake.docs
		__setStoreForTests(fake.store)
		clearWorkspace()
	})

	afterEach(() => {
		vi.useRealTimers()
	})

	it('does not persist before the load gate opens', async () => {
		await persistWorkspaceNow()
		expect(docs.has('workspace')).toBe(false)
		markWorkspaceLoaded()
		await persistWorkspaceNow()
		const saved = docs.get('workspace') as { jobs: unknown[] }
		expect(saved.jobs).toHaveLength(1)
	})

	it('coalesces writes through the debounce', async () => {
		vi.useFakeTimers()
		workspace.jobs[0].name = 'Renamed'
		await vi.advanceTimersByTimeAsync(299)
		expect(docs.has('workspace')).toBe(false)
		await vi.advanceTimersByTimeAsync(1)
		await vi.advanceTimersByTimeAsync(0)
		const saved = docs.get('workspace') as { jobs: { name: string }[] }
		expect(saved.jobs[0].name).toBe('Renamed')
	})

	it('restores samples on a first run and stored data otherwise', () => {
		restoreWorkspace(null)
		expect(workspace.master.contact.fullName).toBe(sampleWorkspace().master.contact.fullName)
		const stored = blankWorkspace()
		stored.jobs[0].name = 'Stored master'
		restoreWorkspace(stored)
		expect(workspace.jobs[0].name).toBe('Stored master')
	})

	it('creates a job from the active profile and makes it active', () => {
		workspace.master.contact.fullName = 'Ada Lovelace'
		const job = createJob({ company: 'Acme', role: 'Engineer' })
		expect(job.name).toBe('Engineer')
		expect(job.company).toBe('Acme')
		expect(job.kind).toBe('job')
		expect(workspace.activeJobId).toBe(job.id)
		expect(workspace.profiles.some((p) => p.id === job.id)).toBe(true)
	})

	it('duplicates a job with fresh conversations and reports the source', () => {
		const job = createJob({ company: 'Acme', role: 'Engineer' })
		job.title = 'Tailored title'
		const created = duplicateJob(job.id)
		expect(created).not.toBeNull()
		const { copy, sourceId } = created!
		expect(sourceId).toBe(job.id)
		expect(copy.title).toBe('Tailored title')
		expect(copy.id).not.toBe(job.id)
		expect(copy.conversations[0].id).not.toBe(job.conversations[0].id)
		expect(workspace.activeJobId).toBe(copy.id)
	})

	it('removes a job with an undo window and refuses Master', () => {
		vi.useFakeTimers()
		const masterIndex = workspace.jobs.findIndex((j) => j.kind === 'master')
		expect(removeJobNow(masterIndex, workspace.jobs[masterIndex].id)).toBe(false)

		const job = createJob({ company: 'Acme', role: 'Engineer' })
		const { undoSnapshot } = useWorkspace()
		const index = workspace.jobs.findIndex((j) => j.id === job.id)
		expect(removeJobNow(index, job.id)).toBe(true)
		expect(workspace.jobs.some((j) => j.id === job.id)).toBe(false)
		expect(undoSnapshot.value).not.toBeNull()
		undoRemove()
		expect(workspace.jobs.some((j) => j.id === job.id)).toBe(true)
		expect(undoSnapshot.value).toBeNull()
	})

	it('drops the undo snapshot and notifies after five seconds', async () => {
		vi.useFakeTimers()
		const expired = vi.fn()
		onUndoExpired(expired)
		const job = createJob({ company: 'Acme', role: 'Engineer' })
		const { undoSnapshot } = useWorkspace()
		removeJobNow(
			workspace.jobs.findIndex((j) => j.id === job.id),
			job.id,
		)
		await vi.advanceTimersByTimeAsync(4999)
		expect(undoSnapshot.value).not.toBeNull()
		await vi.advanceTimersByTimeAsync(1)
		expect(undoSnapshot.value).toBeNull()
		expect(expired).toHaveBeenCalledTimes(1)
	})

	it('adds and removes master items on the active job', () => {
		const before = (findItemList('experience') ?? []).length
		addItem({ key: 'experience' })
		const list = findItemList('experience') ?? []
		expect(list.length).toBe(before + 1)
		const added = list[list.length - 1]
		expect(current().view.experience).toContain(added.id)

		current().overrides[added.id] = { role: 'Custom' }
		removeItem({ key: 'experience', id: added.id })
		expect(findItemList('experience')?.some((i) => i.id === added.id)).toBe(false)
		expect(current().overrides[added.id]).toBeUndefined()
		expect(current().view.experience).not.toContain(added.id)
	})

	it('creates and removes a custom section across every job', () => {
		createJob({ company: 'Acme', role: 'Engineer' })
		createSection('Certifications')
		const section = workspace.master.customSections[workspace.master.customSections.length - 1]
		for (const job of workspace.jobs) {
			expect(job.sections.some((s) => s.id === section.id)).toBe(true)
			expect(job.view.custom?.[section.id]).toHaveLength(1)
		}

		const itemIds = new Set(section.items.map((i) => i.id))
		current().overrides[section.items[0].id] = { heading: 'Custom' }
		removeSectionNow(workspace.master.customSections.indexOf(section), section.id, itemIds)
		for (const job of workspace.jobs) {
			expect(job.sections.some((s) => s.id === section.id)).toBe(false)
			expect(job.view.custom?.[section.id]).toBeUndefined()
			expect(job.overrides[section.items[0].id]).toBeUndefined()
		}
	})

	it('resets only the active job overrides', () => {
		const job = createJob({ company: 'Acme', role: 'Engineer' })
		job.overrides['item-1'] = { role: 'Mine' }
		resetOverrides()
		expect(job.overrides).toEqual({})
	})

	it('snapshots plain JSON that does not alias the store', () => {
		loadSampleWorkspace()
		const snap = workspaceSnapshot()
		expect(JSON.parse(JSON.stringify(snap))).toEqual(snap)
		snap.jobs[0].name = 'mutated'
		expect(workspace.jobs[0].name).not.toBe('mutated')
	})

	it('persists the profiles mirror alongside jobs', async () => {
		markWorkspaceLoaded()
		await persistWorkspaceNow()
		const saved = docs.get('workspace') as {
			jobs: unknown[]
			profiles: unknown[]
			activeJobId: string
			activeProfileId: string
		}
		expect(saved.profiles).toHaveLength(saved.jobs.length)
		expect(saved.activeProfileId).toBe(saved.activeJobId)
	})

	it('writes through schedulePersist after the gate opens', async () => {
		markWorkspaceLoaded()
		vi.useFakeTimers()
		schedulePersist()
		await vi.advanceTimersByTimeAsync(300)
		expect(docs.has('workspace')).toBe(true)
	})
})
