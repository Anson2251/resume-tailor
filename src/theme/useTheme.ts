import { computed, ref } from 'vue'
import { scheduleSettingsPersist, setCurrentTheme } from '../data/store/settings'
import type { ThemeName } from '../data/types'

/**
 * Process-wide light/dark state. The provider and App both call useTheme() and
 * must see the same refs: App owns the toggle/restore calls, while
 * AppThemeProvider feeds NConfigProvider. Initial value mirrors the pre-paint
 * class set by index.html so Naive and the shell agree before first paint.
 */
function initialTheme(): ThemeName {
	if (typeof document === 'undefined') return 'light'
	return document.documentElement.classList.contains('dark') ? 'dark' : 'light'
}

const theme = ref<ThemeName>(initialTheme())
const isDark = computed(() => theme.value === 'dark')

function applyTheme(value: ThemeName, persist = true): void {
	theme.value = value
	document.documentElement.classList.toggle('dark', value === 'dark')
	document.documentElement.style.colorScheme = value
	setCurrentTheme(value)
	if (persist) scheduleSettingsPersist()
}

function toggleTheme(): void {
	applyTheme(isDark.value ? 'light' : 'dark')
}

function initTheme(stored: unknown): void {
	const next: ThemeName =
		stored === 'light' || stored === 'dark'
			? stored
			: document.documentElement.classList.contains('dark')
				? 'dark'
				: 'light'
	applyTheme(next, false)
}

export function useTheme(): {
	theme: typeof theme
	isDark: typeof isDark
	applyTheme: typeof applyTheme
	toggleTheme: typeof toggleTheme
	initTheme: typeof initTheme
} {
	return { theme, isDark, applyTheme, toggleTheme, initTheme }
}
