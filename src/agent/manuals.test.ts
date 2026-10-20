import { describe, expect, it } from 'vitest'
import { MANUALS, MANUAL_INDEX, getManual, parseManual } from './manuals'

describe('manual frontmatter', () => {
	it('parses name, description and body', () => {
		const parsed = parseManual('---\nname: demo\ndescription: Does things.\n---\n\n# Body\n')
		expect(parsed.name).toBe('demo')
		expect(parsed.description).toBe('Does things.')
		expect(parsed.body).toBe('# Body')
	})

	it('joins continued description lines', () => {
		const parsed = parseManual('---\nname: demo\ndescription: Line one.\n  Line two.\n---\nBody\n')
		expect(parsed.description).toBe('Line one. Line two.')
	})
})

describe('manual registry', () => {
	it('registers four manuals with non-empty bodies', () => {
		expect(MANUALS.map((m) => m.name)).toEqual([
			'cover-letter-writer',
			'resume-tailor-system',
			'skill-brainstorm',
			'resume-answer-sheet',
			'humanizer',
		])
		for (const m of MANUALS) {
			expect(m.description.length).toBeGreaterThan(20)
			expect(m.body.length).toBeGreaterThan(100)
		}
	})

	it('preinjects a name+description index with no bodies', () => {
		expect(MANUAL_INDEX).toContain('cover-letter-writer:')
		expect(MANUAL_INDEX).toContain('resume-tailor-system:')
		expect(MANUAL_INDEX).toContain('skill-brainstorm:')
		expect(MANUAL_INDEX).toContain('resume-answer-sheet:')
		expect(MANUAL_INDEX).toContain('humanizer:')
		expect(MANUAL_INDEX.length).toBeLessThan(3000)
	})

	it('looks up by exact trimmed name only', () => {
		expect(getManual('  cover-letter-writer  ')?.name).toBe('cover-letter-writer')
		expect(getManual('nope')).toBeUndefined()
		expect(getManual('')).toBeUndefined()
	})

	it('cross-links every manual to all the others (nav integrity)', () => {
		for (const m of MANUALS) {
			const others = MANUALS.map((o) => o.name).filter((n) => n !== m.name)
			for (const name of others) {
				expect(m.body, `${m.name} should link ${name}`).toContain(name)
			}
		}
	})
})
