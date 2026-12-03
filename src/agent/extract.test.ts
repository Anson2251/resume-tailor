import { describe, expect, it, vi } from 'vitest'
import { POSTING_META_CHARS, extractPostingMeta, parsePostingMeta } from './extract'

describe('parsePostingMeta', () => {
	it('reads plain JSON', () => {
		expect(parsePostingMeta('{"company":"Acme","role":"Engineer","postingId":"12345"}')).toEqual({
			company: 'Acme',
			role: 'Engineer',
			postingId: '12345',
		})
	})

	it('tolerates code fences and surrounding prose', () => {
		const reply = 'Here you go:\n```json\n{"company":"Acme","role":"Intern","postingId":""}\n```\nDone'
		expect(parsePostingMeta(reply)).toEqual({ company: 'Acme', role: 'Intern', postingId: '' })
	})

	it('accepts alias keys', () => {
		expect(parsePostingMeta('{"employer":"Acme","position":"Engineer","postingNumber":"P-9"}')).toEqual({
			company: 'Acme',
			role: 'Engineer',
			postingId: 'P-9',
		})
	})

	it('trims, caps lengths and ignores non-strings', () => {
		const long = 'x'.repeat(400)
		const meta = parsePostingMeta(JSON.stringify({ company: `  ${long}  `, role: 42, postingId: null }))
		expect(meta?.company).toHaveLength(120)
		expect(meta?.role).toBe('')
		expect(meta?.postingId).toBe('')
	})

	it('returns null for unusable replies', () => {
		expect(parsePostingMeta('')).toBe(null)
		expect(parsePostingMeta('no json here')).toBe(null)
		expect(parsePostingMeta('{"company":""}')).toBe(null)
		expect(parsePostingMeta('{"unexpected":"value"}')).toBe(null)
		expect(parsePostingMeta('["Acme"]')).toBe(null)
		expect(parsePostingMeta('{not json}')).toBe(null)
	})
})

describe('extractPostingMeta', () => {
	it('sends only the head of the posting and parses the reply', async () => {
		const complete = vi.fn(
			async (_system: string, _body: string) => '{"company":"Acme","role":"Engineer","postingId":"42"}',
		)
		const text = `  ${'a'.repeat(POSTING_META_CHARS + 500)}  `
		const meta = await extractPostingMeta(text, { complete })
		expect(complete).toHaveBeenCalledTimes(1)
		const [, body] = complete.mock.calls[0]!
		expect(body).toHaveLength(POSTING_META_CHARS)
		expect(meta).toEqual({ company: 'Acme', role: 'Engineer', postingId: '42' })
	})

	it('returns null instead of throwing when the model fails', async () => {
		const failing = vi.fn(async () => {
			throw new Error('offline')
		})
		expect(await extractPostingMeta('posting', { complete: failing })).toBe(null)
		expect(await extractPostingMeta('posting', { complete: async () => null })).toBe(null)
		expect(await extractPostingMeta('posting', { complete: async () => 'not json' })).toBe(null)
	})

	it('does not call the model for empty text', async () => {
		const complete = vi.fn(async (_system: string, _body: string) => '{}')
		expect(await extractPostingMeta('   ', { complete })).toBe(null)
		expect(complete).not.toHaveBeenCalled()
	})
})
