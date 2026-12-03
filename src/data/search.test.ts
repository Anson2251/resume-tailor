import { describe, expect, it } from 'vitest'
import { blankJob, blankWorkspace } from './workspace'
import { excerptFor, findRanges, jobToDocument, normalizeQuery, searchDocuments, searchWorkspace } from './search'

describe('normalizeQuery', () => {
	it('ignores case and whitespace', () => {
		expect(normalizeQuery('  FrontEnd  Engineer ')).toBe('frontendengineer')
		expect(normalizeQuery('VUE\n\t3')).toBe('vue3')
		expect(normalizeQuery('   ')).toBe('')
	})
})

describe('findRanges', () => {
	it('matches across whitespace differences', () => {
		const ranges = findRanges('Senior Frontend Engineer', normalizeQuery('frontendengineer'))
		expect(ranges).toHaveLength(1)
		expect('Senior Frontend Engineer'.slice(ranges[0].start, ranges[0].end)).toBe('Frontend Engineer')
	})

	it('is case-insensitive', () => {
		expect(findRanges('Vue 3 and VUE', normalizeQuery('vue'))).toHaveLength(2)
	})

	it('ignores whitespace inside the haystack', () => {
		const ranges = findRanges('a  b\tc\nd', normalizeQuery('abcd'))
		expect(ranges).toHaveLength(1)
		expect(ranges[0]).toMatchObject({ start: 0, end: 8 })
	})

	it('returns no ranges for empty queries', () => {
		expect(findRanges('hello', '')).toEqual([])
		expect(findRanges('hello', normalizeQuery('   '))).toEqual([])
	})
})

describe('excerptFor', () => {
	it('highlights every hit in short text', () => {
		const hit = excerptFor('Vue and React, Vue again', normalizeQuery('vue'))
		expect(hit?.matchCount).toBe(2)
		expect(hit?.segments.filter((s) => s.hit).map((s) => s.text)).toEqual(['Vue', 'Vue'])
		expect(hit?.text).toBe('Vue and React, Vue again')
		expect(hit?.patterns).toEqual(['Vue'])
		expect(hit?.truncatedBefore).toBe(false)
		expect(hit?.truncatedAfter).toBe(false)
	})

	it('trims long text to a window around the first hit', () => {
		const text = `${'x '.repeat(200)}needle${' y'.repeat(200)}`
		const hit = excerptFor(text, normalizeQuery('needle'))
		expect(hit?.matchCount).toBe(1)
		expect(hit?.truncatedBefore).toBe(true)
		expect(hit?.truncatedAfter).toBe(true)
		expect(hit?.segments.filter((s) => s.hit).map((s) => s.text)).toEqual(['needle'])
		expect(hit?.text).toContain('needle')
		expect(hit?.patterns).toEqual(['needle'])
	})
})

describe('searchDocuments', () => {
	it('returns empty for blank queries', () => {
		expect(searchDocuments([{ kind: 'note', id: '1', title: 't', subtitle: 's', fields: [] }], '   ')).toEqual([])
	})

	it('sorts by total matches', () => {
		const docs = [
			{
				kind: 'note' as const,
				id: 'once',
				title: 'b',
				subtitle: '',
				fields: [{ key: 'body', label: 'Body', value: 'vue here' }],
			},
			{
				kind: 'note' as const,
				id: 'twice',
				title: 'a',
				subtitle: '',
				fields: [{ key: 'body', label: 'Body', value: 'vue and vue' }],
			},
		]
		const hits = searchDocuments(docs, 'vue')
		expect(hits.map((h) => h.id)).toEqual(['twice', 'once'])
		expect(hits[0].fields[0].text).toBe('vue and vue')
		expect(hits[0].fields[0].patterns).toEqual(['vue'])
	})

	it('keeps structured meta separate from content excerpts', () => {
		const docs = [
			{
				kind: 'profile' as const,
				id: 'p1',
				title: 'Acme Corp — Frontend Engineer',
				subtitle: 'Job profile',
				metaFields: [
					{ key: 'company', label: 'Company', value: 'Acme Corp' },
					{ key: 'role', label: 'Target role', value: 'Frontend Engineer' },
				],
				fields: [{ key: 'summary', label: 'Summary', value: 'Built dashboards with Vue 3' }],
			},
		]
		const hits = searchDocuments(docs, 'acme')
		expect(hits).toHaveLength(1)
		expect(hits[0].fields).toEqual([])
		expect(hits[0].meta).toHaveLength(2)
		expect(hits[0].meta[0].segments?.filter((s) => s.hit).map((s) => s.text)).toEqual(['Acme'])
		expect(hits[0].meta[1].segments).toBeNull()
	})
})

describe('jobToDocument', () => {
	it('puts identifying values in meta and long-form text in fields', () => {
		const ws = blankWorkspace()
		const job = blankJob('Frontend Engineer', ws.master, {
			company: 'Acme Corp',
			jobTitleTarget: 'Frontend Engineer',
			summary: 'Built dashboards with Vue 3',
		})
		const doc = jobToDocument(job, ws.master)
		expect(doc.metaFields?.map((f) => f.key)).toEqual(['name', 'company', 'role'])
		expect(doc.fields.some((f) => f.key === 'company')).toBe(false)
		expect(doc.fields.some((f) => f.key === 'role')).toBe(false)
		expect(doc.fields.some((f) => f.key === 'summary')).toBe(true)
	})
})

describe('searchWorkspace', () => {
	it('finds profiles and notes while ignoring case and whitespace', () => {
		const ws = blankWorkspace()
		const job = blankJob('Frontend Engineer', ws.master, {
			company: 'Acme Corp',
			jobTitleTarget: 'Frontend Engineer',
			summary: 'Built dashboards with Vue 3',
		})
		ws.jobs.push(job)
		ws.master.notes = [
			{ id: 'n1', title: 'Why I built X', body: 'Learnt a lot about VUE performance', updatedAt: 0 },
			{ id: 'n2', title: 'Unrelated', body: 'Nothing to see here', updatedAt: 0 },
		]
		const res = searchWorkspace(ws.jobs, ws.master, 'vue  3')
		// "vue3" (whitespace-stripped) matches "Vue 3" in the profile summary…
		expect(res.profiles.length).toBeGreaterThan(0)
		// …and "VUE performance" contains "vue" but the stripped query "vue3"
		// only matches text containing both tokens adjacently.
		expect(res.all.length).toBeGreaterThan(0)
		const relaxed = searchWorkspace(ws.jobs, ws.master, 'VUE')
		expect(relaxed.notes.map((n) => n.id)).toContain('n1')
		expect(relaxed.notes.map((n) => n.id)).not.toContain('n2')
		expect(relaxed.profiles.map((p) => p.id)).toContain(job.id)
	})
})
