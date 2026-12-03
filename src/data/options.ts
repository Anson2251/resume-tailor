export interface TemplateOption {
	id: string
	name: string
	hint: string
	font: string
}

export const TEMPLATES: TemplateOption[] = [
	{ id: 'modern', name: 'Modern', hint: 'Accent header', font: 'sans' },
	{ id: 'classic', name: 'Classic', hint: 'Centered serif', font: 'serif' },
	{ id: 'minimal', name: 'Minimal', hint: 'Airy + hairlines', font: 'sans' },
	{ id: 'compact', name: 'Compact', hint: 'Dense single-page', font: 'serif' },
]

/** The body can flow in 1 or 2 columns (per profile). */
export const COLUMNS: number[] = [1, 2]

/** Paper size for the exported page (per profile; the letter has its own). */
export type PaperSize = 'a4' | 'letter'

export const DEFAULT_PAPER_SIZE: PaperSize = 'a4'

export const PAPER_SIZE_IDS: PaperSize[] = ['a4', 'letter']

export interface PaperSizeOption {
	id: PaperSize
	name: string
	hint: string
}

export const PAPER_SIZES: PaperSizeOption[] = [
	{ id: 'a4', name: 'A4', hint: '210 × 297 mm' },
	{ id: 'letter', name: 'Letter', hint: '8.5 × 11 in (216 × 279 mm)' },
]

/** Clamp a raw value to a known paper size, falling back to the default. */
export function normalizePaperSize(value: unknown): PaperSize {
	return value === 'letter' ? 'letter' : DEFAULT_PAPER_SIZE
}

/** Short label for the Style popover trigger (e.g. "A4" or "Letter"). */
export function paperSizeLabel(value: unknown): string {
	return (PAPER_SIZES.find((p) => p.id === normalizePaperSize(value)) ?? PAPER_SIZES[0]).name
}

/** Resume spacing scale (per profile). 1 = normal; <1 compacts, >1 loosens. */
export const DEFAULT_DENSITY = 1
export const MIN_DENSITY = 0.7
export const MAX_DENSITY = 1.3

/** Clamp a raw value to the density range, falling back to the default. */
export function normalizeDensity(value: unknown): number {
	const n = typeof value === 'string' ? parseFloat(value) : value
	if (typeof n !== 'number' || Number.isNaN(n)) return DEFAULT_DENSITY
	return Math.min(MAX_DENSITY, Math.max(MIN_DENSITY, Math.round(n * 100) / 100))
}

export const ACCENTS: string[] = ['#4f46e5', '#0f766e', '#1e3a5f', '#b45309', '#be123c', '#334155']

/** Body font choices for the resume. `family` is the CSS font-family stack. */
export interface FontOption {
	id: string
	name: string
	hint: string
	family: string
}

export const FONTS: FontOption[] = [
	{
		id: 'sans',
		name: 'Sans',
		hint: 'Clean and modern',
		family: 'ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif',
	},
	{
		id: 'serif',
		name: 'Serif',
		hint: 'Classic and formal',
		family: 'ui-serif, Georgia, Cambria, "Times New Roman", Times, serif',
	},
	{
		id: 'mono',
		name: 'Mono',
		hint: 'Technical and precise',
		family: 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace',
	},
]

export const DEFAULT_FONT: string = FONTS[0].id

export const FONT_IDS: string[] = FONTS.map((font) => font.id)

/** Profile/letter font values for user-typed families carry this prefix. */
export const CUSTOM_FONT_PREFIX = 'custom:'

const GENERIC_FAMILY = /^(serif|sans-serif|monospace|cursive|fantasy|system-ui|ui-[a-z0-9-]+)$/i

/**
 * Normalize a user-typed CSS font-family list: strip anything that could break
 * out of the declaration, collapse whitespace, quote multi-word families, and
 * cap the length. Returns '' when nothing usable remains.
 */
export function sanitizeFontFamily(input: string): string {
	const cleaned = input
		.replace(/[\u0000-\u001f;{}<>@\\]/g, ' ')
		.replace(/\s+/g, ' ')
		.trim()
		.slice(0, 160)
	if (!cleaned) return ''
	return cleaned
		.split(',')
		.map((part) => {
			const family = part.trim()
			if (!family) return ''
			if (/^(['"]).*\1$/.test(family) || GENERIC_FAMILY.test(family)) return family
			return /\s/.test(family) ? `"${family.replace(/"/g, '')}"` : family
		})
		.filter(Boolean)
		.join(', ')
}

/** A stored font value is either a preset id or `custom:<family list>`. */
export function isCustomFont(value: string | null | undefined): value is `custom:${string}` {
	return typeof value === 'string' && value.startsWith(CUSTOM_FONT_PREFIX)
}

/** The raw family list behind a custom font value ('' for presets/null). */
export function customFontFamily(value: string | null | undefined): string {
	return isCustomFont(value) ? value.slice(CUSTOM_FONT_PREFIX.length) : ''
}

/** Normalize a persisted font value, accepting presets and custom families. */
export function normalizeFont(value: unknown): string | null {
	if (typeof value !== 'string') return null
	if (value.startsWith(CUSTOM_FONT_PREFIX)) {
		const family = sanitizeFontFamily(value.slice(CUSTOM_FONT_PREFIX.length))
		return family ? `${CUSTOM_FONT_PREFIX}${family}` : null
	}
	return FONT_IDS.includes(value) ? value : null
}

/** Human label for the toolbar summary and the custom-selected state. */
export function fontLabel(value: string | null | undefined): string {
	if (isCustomFont(value)) {
		const first = customFontFamily(value).split(',')[0]?.trim() ?? ''
		return first.replace(/^['"]|['"]$/g, '') || 'Custom'
	}
	return (FONTS.find((font) => font.id === value) ?? FONTS[0]).name
}

/** Resolve a preset id or custom family list to a CSS font-family stack. */
export function fontStack(fontId: string | null | undefined): string {
	if (isCustomFont(fontId)) {
		const family = sanitizeFontFamily(customFontFamily(fontId))
		return family ? `${family}, sans-serif` : FONTS[0].family
	}
	return (FONTS.find((font) => font.id === fontId) ?? FONTS[0]).family
}

/** The font a template uses unless the profile overrides it. */
export function templateFont(templateId: string): string {
	return TEMPLATES.find((template) => template.id === templateId)?.font ?? DEFAULT_FONT
}
