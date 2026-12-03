import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	attachJdPdf,
	extractJdText,
	jdBlobUrl,
	jdFingerprint,
	jdSourceLabel,
	JD_MAX_TEXT_CHARS,
	setJdContent,
} from './jd'
import { jdChangeNotice } from './useAgentChat'
import { jdBlock } from './context'
import type { Store } from '../data/store/types'
import { blankResume } from '../data/resume'
import { blankJob } from '../data/workspace'

function memoryStore(): Store {
	const docs = new Map<string, unknown>()
	const blobs = new Map<string, ArrayBuffer>()
	return {
		getDoc: async (key) => docs.get(key) ?? null,
		setDoc: async (key, value) => void docs.set(key, value),
		getBlob: async (key) => blobs.get(key) ?? null,
		putBlob: async (key, data) => void blobs.set(key, data),
		deleteBlob: async (key) => void blobs.delete(key),
		listBlobs: async () => [...blobs.keys()],
	}
}

function pdfSource(filename: string, pdfRefId: string, pageCount = 2) {
	return {
		sourceKind: 'pdf' as const,
		filename,
		pageCount,
		extractedAt: '2026-01-01T00:00:00.000Z',
		pdfRefId,
	}
}

afterEach(() => {
	vi.restoreAllMocks()
})

describe('jd store', () => {
	it('builds an object URL for the pdfium iframe', () => {
		const url = jdBlobUrl(new ArrayBuffer(8))
		expect(url.startsWith('blob:')).toBe(true)
		URL.revokeObjectURL(url)
	})

	it('rejects oversized PDFs without touching storage', async () => {
		const job = blankJob('Test job', blankResume())
		const res = await attachJdPdf(job, {
			name: 'huge.pdf',
			size: 20 * 1024 * 1024,
			arrayBuffer: async () => {
				throw new Error('must not be read')
			},
		})
		expect(res.error).toMatch(/10MB/)
		expect(job.jdSource).toBe(null)
	})

	it('surfaces unreadable files as an error instead of throwing', async () => {
		const job = blankJob('Test job', blankResume())
		const res = await attachJdPdf(job, {
			name: 'broken.pdf',
			size: 100,
			arrayBuffer: async () => {
				throw new Error('unreadable')
			},
		})
		expect(res.error).toBe('Could not read that PDF.')
		expect(job.jdSource).toBe(null)
	})

	it('leaves the caller buffer intact for the store step', async () => {
		const { readFileSync } = await import('node:fs')
		const raw = readFileSync('bob-smith.pdf')
		const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength)
		const before = buf.byteLength
		const first = await extractJdText(buf)
		expect(buf.byteLength).toBe(before)
		// Parsing twice from the same bytes (extract, then store) must work.
		const second = await extractJdText(buf)
		expect(second.text).toBe(first.text)
		expect(second.pageCount).toBe(first.pageCount)
	}, 30000)

	it('writes pdf provenance and stores the blob on attach', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		const { readFileSync } = await import('node:fs')
		const raw = readFileSync('bob-smith.pdf')
		const buf = raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength)
		const res = await attachJdPdf(
			job,
			{ name: 'bob-smith.pdf', size: raw.byteLength, arrayBuffer: async () => buf },
			store,
		)
		expect(res.error).toBeUndefined()
		expect(job.jdSource).toEqual({
			sourceKind: 'pdf',
			filename: 'bob-smith.pdf',
			pageCount: expect.any(Number),
			extractedAt: expect.any(String),
			pdfRefId: `${job.id}.pdf`,
		})
		expect(job.jdSource?.pageCount).toBeGreaterThan(0)
		expect(job.jobDescription.length).toBeGreaterThan(0)
		expect(await store.getBlob(`${job.id}.pdf`)).not.toBe(null)
	}, 30000)
})

describe('setJdContent — pasted ingest', () => {
	it('stores trimmed text with pasted provenance and a fresh extraction stamp', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		const before = new Date().toISOString()
		const res = await setJdContent(
			job,
			{ text: '  Senior Frontend Engineer\nBuild things.  ', source: { kind: 'pasted' } },
			store,
		)
		const after = new Date().toISOString()
		expect(res).toEqual({})
		expect(job.jobDescription).toBe('Senior Frontend Engineer\nBuild things.')
		expect(job.jdSource).toEqual({
			sourceKind: 'pasted',
			filename: '(pasted text)',
			pageCount: 0,
			extractedAt: expect.any(String),
			pdfRefId: '',
		})
		const stamp = job.jdSource?.extractedAt ?? ''
		expect(stamp).toBe(new Date(stamp).toISOString())
		expect(stamp >= before && stamp <= after).toBe(true)
		expect(jdSourceLabel(job)).toBe('pasted text')
	})

	it('records a url argument and leaves an existing url alone when the argument is blank', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		await setJdContent(
			job,
			{ text: 'First posting body.', source: { kind: 'pasted' }, url: '  https://example.com/jobs/1  ' },
			store,
		)
		expect(job.jobUrl).toBe('https://example.com/jobs/1')
		await setJdContent(job, { text: 'Second posting body.', source: { kind: 'pasted' }, url: '   ' }, store)
		expect(job.jobUrl).toBe('https://example.com/jobs/1')
		await setJdContent(job, { text: 'Third posting body.', source: { kind: 'pasted' } }, store)
		expect(job.jobUrl).toBe('https://example.com/jobs/1')
	})

	it('changes the fingerprint and reports the paste, then a replacement', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		const empty = jdFingerprint(job)
		await setJdContent(job, { text: 'First posting body.', source: { kind: 'pasted' } }, store)
		const firstPrint = jdFingerprint(job)
		expect(firstPrint).not.toBe(empty)

		const attached = jdChangeNotice(empty, job)
		expect(attached).toContain('pasted text')
		expect(attached).not.toContain('0 pages')
		expect(attached).not.toMatch(/\d+\s+pages?/)

		await setJdContent(
			job,
			{ text: 'A different, longer posting body with new wording.', source: { kind: 'pasted' } },
			store,
		)
		const secondPrint = jdFingerprint(job)
		expect(secondPrint).not.toBe(firstPrint)
		const replaced = jdChangeNotice(firstPrint, job)
		expect(replaced).toContain('replaced')
		expect(replaced).toContain('pasted text')
		expect(replaced).not.toMatch(/\d+\s+pages?/)
		expect(jdChangeNotice(secondPrint, job)).toBe(null)
	})

	it('refuses whitespace-only pasted text', async () => {
		const job = blankJob('Test job', blankResume())
		const res = await setJdContent(job, { text: '   \n\t ', source: { kind: 'pasted' } }, memoryStore())
		expect(res.error).toBe('Paste the posting text first.')
		expect(job.jdSource).toBe(null)
		expect(job.jobDescription).toBe('')
	})

	it('refuses text over the character cap without mutating the job', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		job.jobDescription = 'old text'
		job.jobUrl = 'https://example.com/old'
		job.jdSource = pdfSource('old.pdf', `${job.id}.pdf`)
		await store.putBlob(`${job.id}.pdf`, new ArrayBuffer(8))
		const res = await setJdContent(
			job,
			{
				text: 'x'.repeat(JD_MAX_TEXT_CHARS + 1),
				source: { kind: 'pasted' },
				url: 'https://example.com/new',
			},
			store,
		)
		expect(res.error).toMatch(/too long/)
		expect(job.jobDescription).toBe('old text')
		expect(job.jobUrl).toBe('https://example.com/old')
		expect(job.jdSource).toEqual(pdfSource('old.pdf', `${job.id}.pdf`))
		expect(await store.getBlob(`${job.id}.pdf`)).not.toBe(null)
	})

	it('refuses the master job without mutating it', async () => {
		const master = blankJob('Master', blankResume(), { isMaster: true })
		master.jobDescription = 'master text'
		master.jobUrl = 'https://example.com/master'
		master.jdSource = pdfSource('master.pdf', `${master.id}.pdf`)
		const before = { ...master.jdSource }
		const res = await setJdContent(
			master,
			{ text: 'new text', source: { kind: 'pasted' }, url: 'https://example.com/new' },
			memoryStore(),
		)
		expect(res.error).toMatch(/Master/)
		expect(master.jobDescription).toBe('master text')
		expect(master.jobUrl).toBe('https://example.com/master')
		expect(master.jdSource).toEqual(before)
	})

	it('deletes the replaced PDF blob and keeps pasted provenance', async () => {
		const job = blankJob('Test job', blankResume())
		const store = memoryStore()
		const oldRef = `${job.id}.pdf`
		await store.putBlob(oldRef, new ArrayBuffer(8))
		job.jdSource = pdfSource('old.pdf', oldRef)
		const res = await setJdContent(job, { text: 'Pasted replacement body.', source: { kind: 'pasted' } }, store)
		expect(res).toEqual({})
		expect(await store.getBlob(oldRef)).toBe(null)
		expect(job.jdSource?.sourceKind).toBe('pasted')
		expect(job.jdSource?.pdfRefId).toBe('')
	})

	it('does not reject when dropping the replaced PDF fails', async () => {
		const job = blankJob('Test job', blankResume())
		const base = memoryStore()
		const oldRef = `${job.id}.pdf`
		await base.putBlob(oldRef, new ArrayBuffer(8))
		const store: Store = {
			...base,
			deleteBlob: async () => {
				throw new Error('disk gone')
			},
		}
		job.jdSource = pdfSource('old.pdf', oldRef, 1)
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
		const res = await setJdContent(job, { text: 'Pasted body.', source: { kind: 'pasted' } }, store)
		expect(res).toEqual({})
		expect(warn).toHaveBeenCalled()
		expect(job.jdSource?.sourceKind).toBe('pasted')
		expect(job.jdSource?.pdfRefId).toBe('')
	})
})

describe('jdBlock for a pasted job', () => {
	it('shows ATTACHED with the pasted label and no page count', () => {
		const job = blankJob('Test job', blankResume())
		job.jobDescription = 'Pasted posting body.'
		job.jdSource = {
			sourceKind: 'pasted',
			filename: '(pasted text)',
			pageCount: 0,
			extractedAt: '2026-01-01T00:00:00.000Z',
			pdfRefId: '',
		}
		const block = jdBlock(job)
		expect(block).toContain('ATTACHED')
		expect(block).toContain('pasted text')
		expect(block).not.toMatch(/\d+\s+pages?/)
		expect(block).not.toContain('0 pages')
	})
})

describe('workflow declarations on a JD change', () => {
	function makeStore() {
		const blobs = new Map<string, ArrayBuffer>()
		return {
			getDoc: async () => null,
			setDoc: async () => {},
			getBlob: async (key: string) => blobs.get(key) ?? null,
			putBlob: async (key: string, data: ArrayBuffer) => void blobs.set(key, data),
			deleteBlob: async (key: string) => void blobs.delete(key),
			listBlobs: async () => [...blobs.keys()],
		}
	}

	it('resets analyzed/ready and keeps the user work when the posting changes', async () => {
		const job = blankJob('Acme', blankResume())
		job.jobDescription = 'Old posting.'
		job.jdSource = {
			sourceKind: 'pdf',
			filename: 'old.pdf',
			pageCount: 1,
			extractedAt: '2026-01-01T00:00:00.000Z',
			pdfRefId: 'j.pdf',
		}
		job.workflow = { analyzed: true, analyzedBy: 'user', ready: true }
		job.overrides = { item: { role: 'Tailored' } }
		job.letter.body = 'Dear team,'

		const res = await setJdContent(
			job,
			{ text: 'New posting.', source: { kind: 'pasted', filename: '(pasted text)', pageCount: 0, pdfRefId: '' } },
			makeStore(),
		)

		expect(job.workflow).toEqual({ analyzed: false, analyzedBy: null, ready: false })
		expect(job.overrides).toEqual({ item: { role: 'Tailored' } })
		expect(job.letter.body).toBe('Dear team,')
		expect(res.notice).toMatch(/Posting changed/)
	})

	it('says nothing when there were no declarations to reset', async () => {
		const job = blankJob('Acme', blankResume())
		const res = await setJdContent(
			job,
			{ text: 'First posting.', source: { kind: 'pasted', filename: '(pasted text)', pageCount: 0, pdfRefId: '' } },
			makeStore(),
		)
		expect(res.notice).toBeUndefined()
		expect(job.workflow).toEqual({ analyzed: false, analyzedBy: null, ready: false })
	})
})
