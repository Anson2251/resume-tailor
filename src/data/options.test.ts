import { expect, it } from 'vitest'
import {
	CUSTOM_FONT_PREFIX,
	customFontFamily,
	fontLabel,
	fontStack,
	isCustomFont,
	normalizeFont,
	sanitizeFontFamily,
} from './options'

it('sanitizes custom font families', () => {
	expect(sanitizeFontFamily('Source Serif Pro, Georgia, serif')).toBe('"Source Serif Pro", Georgia, serif')
	expect(sanitizeFontFamily('"Source Serif 4", Georgia, serif')).toBe('"Source Serif 4", Georgia, serif')
	expect(sanitizeFontFamily('Georgia; color:red')).not.toContain(';')
	expect(sanitizeFontFamily('   ')).toBe('')
})

it('normalizes preset and custom font values', () => {
	expect(normalizeFont('serif')).toBe('serif')
	expect(normalizeFont('not-a-font')).toBe(null)
	expect(normalizeFont('custom:Georgia, serif')).toBe('custom:Georgia, serif')
	expect(normalizeFont('custom:   ')).toBe(null)
})

it('resolves custom stacks and labels', () => {
	expect(isCustomFont('custom:Georgia, serif')).toBe(true)
	expect(isCustomFont('serif')).toBe(false)
	expect(customFontFamily('custom:Georgia, serif')).toBe('Georgia, serif')
	expect(fontStack('custom:Georgia, serif')).toBe('Georgia, serif, sans-serif')
	expect(fontLabel('custom:"Source Serif 4", Georgia, serif')).toBe('Source Serif 4')
	expect(fontLabel('serif')).toBe('Serif')
	expect(CUSTOM_FONT_PREFIX).toBe('custom:')
})
